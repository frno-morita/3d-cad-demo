//! The six arenas, the builders that fill them, and the traversals everything
//! downstream needs. Task `0.4`.
//!
//! [`Topology`] owns every entity; a [`SolidId`] is a *handle into* it, not a
//! self-contained object. That is forced by invariant 7 — entities reference
//! each other by generational id, so something has to own the arenas — and it is
//! what lets a whole document's topology clone in six allocations for `1.2`'s
//! undo ring.
//!
//! **The builders check references and nothing else.** `add_edge` refuses a
//! vertex handle that does not resolve, because that is a caller bug detectable
//! in O(1) and returning a handle to a broken edge only moves the failure
//! somewhere less informative. Everything that needs geometry, adjacency or a
//! traversal — closure, manifoldness, orientation, names — is
//! [`validate`](super::validate)'s, because a half-built solid violates all of
//! them by construction and the builders must not reject it.

use super::carrier::{Heightfield, Surface};
use super::entity::{Edge, EdgeUse, Face, Loop, Orientation, Shell, Solid, Vertex};
use super::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use super::id::PersistentName;
use super::store::Arena;
use crate::kernel::geotrait::ParametricCurve;
use crate::kernel::tol::Tolerance;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// One face's use of an edge, with the direction that face's loop actually
/// walks it in space — the use's own sense composed with the face's.
///
/// Composed rather than raw because every caller wants the composed answer: a
/// reversed face flips the traversal of every loop it bounds, so the raw sense
/// says nothing about direction on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceUse {
    face: FaceId,
    orientation: Orientation,
}

impl FaceUse {
    /// The face using the edge.
    pub const fn face(self) -> FaceId {
        self.face
    }

    /// The direction that face walks the edge in space.
    pub const fn orientation(self) -> Orientation {
        self.orientation
    }
}

/// Which faces use each edge of a shell. Built by
/// [`Topology::edge_adjacency`].
///
/// A `BTreeMap` rather than a `HashMap`: validation reports defects in the order
/// it finds them, and a hash order would make the same broken solid produce
/// diagnostics in a different order on every run.
pub type EdgeAdjacency = BTreeMap<EdgeId, Vec<FaceUse>>;

/// The source [`Topology::instance_stamp`]s are drawn from. Process-global and
/// monotonic, so two stamps are equal only by wraparound — at one allocation
/// per nanosecond a `u64` takes 584 years to wrap, and a wrap costs one
/// needless rebuild rather than a wrong cache hit (a collision between a live
/// value and the re-issued stamp *its own* clone held is what would be wrong;
/// the odds of wrapping through exactly it back into service are the same
/// 584-year number squared).
static NEXT_INSTANCE_STAMP: AtomicU64 = AtomicU64::new(1);

/// Every topological entity in a document, in six generational arenas.
///
/// `Clone` is hand-written: a clone is a **new instance** holding the same
/// content, so it draws a fresh [`Topology::instance_stamp`] rather than its
/// source's — that is what lets a cache keyed on the stamp tell an
/// undo-restored value apart from the one that occupied its slot before
/// (`TOOL-125`). `Default` is hand-written for the same reason.
#[derive(Debug)]
pub struct Topology {
    vertices: Arena<VertexId, Vertex>,
    edges: Arena<EdgeId, Edge>,
    loops: Arena<LoopId, Loop>,
    faces: Arena<FaceId, Face>,
    shells: Arena<ShellId, Shell>,
    solids: Arena<SolidId, Solid>,
    /// Bumped by every mutation that lands (`PERF-1`). See
    /// [`Topology::topology_revision`].
    topology_revision: u64,
    /// Issued once at construction; see [`Topology::instance_stamp`].
    instance_stamp: u64,
}

impl Clone for Topology {
    fn clone(&self) -> Self {
        Self {
            vertices: self.vertices.clone(),
            edges: self.edges.clone(),
            loops: self.loops.clone(),
            faces: self.faces.clone(),
            shells: self.shells.clone(),
            solids: self.solids.clone(),
            // The revision *is* cloned: it is this instance's own mutation
            // count from here on, and PERF-1's frame key compares it against
            // the stamp beside it. The stamp is not: a new instance gets a
            // new one, or two live values would share a cache identity.
            topology_revision: self.topology_revision,
            instance_stamp: NEXT_INSTANCE_STAMP.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl Default for Topology {
    fn default() -> Self {
        Self::new()
    }
}

/// **Content, not provenance**: two topologies holding the same six arenas are
/// equal whatever their [`revision`](Topology::topology_revision) says.
///
/// Hand-written rather than derived for exactly that reason. A decoded document
/// (`from_arenas`, revision 0) must compare equal to the one it was saved from
/// (revision *n*), and `F3b`'s "is this modified?" is a
/// [`Snapshot`](crate::command::history::Snapshot) comparison that would
/// otherwise report every loaded file dirty. The stamp answers "did this change
/// since I last looked at *this* value", which is a question about one instance
/// over time, not about two values.
impl PartialEq for Topology {
    fn eq(&self, other: &Self) -> bool {
        self.vertices == other.vertices
            && self.edges == other.edges
            && self.loops == other.loops
            && self.faces == other.faces
            && self.shells == other.shells
            && self.solids == other.solids
    }
}

impl Topology {
    /// An empty topology.
    pub fn new() -> Self {
        Self {
            vertices: Arena::new(),
            edges: Arena::new(),
            loops: Arena::new(),
            faces: Arena::new(),
            shells: Arena::new(),
            solids: Arena::new(),
            topology_revision: 0,
            instance_stamp: NEXT_INSTANCE_STAMP.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// How many mutations this topology has accepted (`PERF-1`).
    ///
    /// **A change detector for one instance over time, and nothing else.** Every
    /// builder that inserts, and every deletion that removes, bumps it; a
    /// *refused* call does not, because nothing downstream of it changed. So a
    /// consumer that remembers the number it last saw learns "the geometry I
    /// derived from is still the geometry you hold" in O(1), which is what lets
    /// an idle frame skip work proportional to the model — the whole of
    /// `PERF-1`.
    ///
    /// **Three things it deliberately is not.**
    ///
    /// - **Not a comparison between two topologies.** Numbers from different
    ///   instances mean nothing to each other: [`Topology::new`] starts every
    ///   one at 0, and a restored undo snapshot carries the number its clone was
    ///   taken at. That is why [`PartialEq`] ignores it — and why a cache key
    ///   that must tell two instances apart pairs it with
    ///   [`Topology::instance_stamp`] (`TOOL-125`).
    /// - **Not a per-solid signal.** It says *something* changed, never what, so
    ///   it cannot drive [`TessCache::invalidate`](crate::kernel::tess::TessCache::invalidate),
    ///   whose caller must still name the solid it edited.
    /// - **Not persisted.** It describes this session's edits, not the document;
    ///   `F1` stores geometry, and a decoder's `from_arenas` starts at 0.
    ///
    /// Named `topology_revision` rather than `revision` because a `Document`
    /// revision — the same shape one level up, for `adopt_document_solids`'s own
    /// per-command scan — is the extension this leaves room for (**D12**), and
    /// the two will be read side by side in one key.
    ///
    /// Wrapping: at one mutation per nanosecond a `u64` takes 584 years to wrap,
    /// and a wrap costs one needless rebuild rather than a panic.
    pub const fn topology_revision(&self) -> u64 {
        self.topology_revision
    }

    /// Which instance this value is, for cache keys (`TOOL-125`).
    ///
    /// **Two `Topology` values alive at different times — or at the same time —
    /// never share one.** Issued once at construction from a process-global
    /// monotonic source, so a restored undo snapshot, a decoded document and a
    /// freshly drawn box each carry their own; [`Clone`] draws a new one for
    /// the copy. A key on `(instance_stamp, topology_revision)` is therefore
    /// sound where a key on `topology_revision` alone is not: the revision is
    /// *this instance's* mutation count, and two instances legitimately carry
    /// the same one while disagreeing about geometry — draw / undo /
    /// draw-something-else is how a session reaches that state, which is
    /// `snap.rs`'s `ShellBoundsCache` (`PERF-7`) known blind spot.
    ///
    /// **Provenance, not content**, exactly as the revision is: [`PartialEq`]
    /// ignores it (a decoded document must still compare equal to the one it
    /// was saved from, or `F3b` would report every loaded file dirty), and
    /// nothing persists it. It is cache identity, not document content —
    /// `PERF-1`'s frame key and `pick.rs`'s `PickBoundsCache` are the other
    /// two consumers named at introduction.
    pub fn instance_stamp(&self) -> u64 {
        self.instance_stamp
    }

    /// Record that something changed. Called by every mutation that lands, and
    /// by nothing else — see [`Topology::topology_revision`].
    fn bump(&mut self) {
        self.topology_revision = self.topology_revision.wrapping_add(1);
    }

    /// Add a vertex at `point`.
    pub fn add_vertex(&mut self, point: DVec3, name: PersistentName) -> VertexId {
        self.bump();
        self.vertices.insert(Vertex::new(point, name))
    }

    /// Add an edge along `curve` from `start` to `end`.
    ///
    /// `None` if either vertex handle is dead. Whether the curve's endpoints
    /// actually *are* those vertices is a geometric question, and
    /// `validate` asks it.
    pub fn add_edge(
        &mut self,
        start: VertexId,
        end: VertexId,
        curve: super::carrier::Curve,
        name: PersistentName,
    ) -> Option<EdgeId> {
        if !self.vertices.contains(start) || !self.vertices.contains(end) {
            return None;
        }
        self.bump();
        Some(self.edges.insert(Edge::new(start, end, curve, name)))
    }

    /// Add a loop walking `uses` in order.
    ///
    /// `None` if `uses` is empty or any edge handle is dead. That the walk
    /// *closes* is `validate`'s question: a loop under construction does not.
    pub fn add_loop(&mut self, uses: Vec<EdgeUse>) -> Option<LoopId> {
        if uses.is_empty() || !uses.iter().all(|u| self.edges.contains(u.edge())) {
            return None;
        }
        self.bump();
        Some(self.loops.insert(Loop::new(uses)))
    }

    /// Add a face on `surface`, bounded by `outer` with `inners` as holes.
    ///
    /// `None` if any loop handle is dead, or if a loop is listed twice — a
    /// boundary cannot also be one of its own holes, and the duplicate would
    /// silently double that loop's contribution to the face's area and to the
    /// solid's volume.
    pub fn add_face(
        &mut self,
        surface: Surface,
        orientation: Orientation,
        outer: LoopId,
        inners: Vec<LoopId>,
        name: PersistentName,
    ) -> Option<FaceId> {
        let mut seen = BTreeSet::new();
        seen.insert(outer);
        for id in &inners {
            if !seen.insert(*id) {
                return None;
            }
        }
        if !seen.iter().all(|id| self.loops.contains(*id)) {
            return None;
        }
        self.bump();
        Some(
            self.faces
                .insert(Face::new(surface, orientation, outer, inners, name)),
        )
    }

    /// Add a shell bounded by `faces`.
    ///
    /// `None` if `faces` is empty, contains a dead handle, or lists a face
    /// twice.
    pub fn add_shell(&mut self, faces: Vec<FaceId>) -> Option<ShellId> {
        let distinct: BTreeSet<FaceId> = faces.iter().copied().collect();
        if faces.is_empty()
            || distinct.len() != faces.len()
            || !distinct.iter().all(|id| self.faces.contains(*id))
        {
            return None;
        }
        self.bump();
        Some(self.shells.insert(Shell::new(faces)))
    }

    /// Add an **open** shell bounded by `faces`, named `name` — a sheet body
    /// standing as its own root (`TOOL-421`).
    ///
    /// The sibling [`add_shell`](Topology::add_shell) reserved: same reference
    /// checks, same refusals, and the result is a [`Root`] in its own right —
    /// reachable, and so it survives every mark-and-sweep no solid vouches
    /// for it through. Whether the shell *validates* under the open rules is
    /// [`validate_shell_root`](super::validate::validate_shell_root)'s
    /// question, exactly as closure is `validate`'s for `add_shell`.
    ///
    /// `None` if `faces` is empty, contains a dead handle, or lists a face
    /// twice.
    pub fn add_open_shell(&mut self, faces: Vec<FaceId>, name: PersistentName) -> Option<ShellId> {
        let distinct: BTreeSet<FaceId> = faces.iter().copied().collect();
        if faces.is_empty()
            || distinct.len() != faces.len()
            || !distinct.iter().all(|id| self.faces.contains(*id))
        {
            return None;
        }
        self.bump();
        Some(self.shells.insert(Shell::open(faces, name)))
    }

    /// Add a solid bounded outside by `outer`, with `voids` hollowed out.
    ///
    /// `None` if any shell handle is dead or listed twice.
    pub fn add_solid(
        &mut self,
        outer: ShellId,
        voids: Vec<ShellId>,
        name: PersistentName,
    ) -> Option<SolidId> {
        let mut seen = BTreeSet::new();
        seen.insert(outer);
        for id in &voids {
            if !seen.insert(*id) {
                return None;
            }
        }
        if !seen.iter().all(|id| self.shells.contains(*id)) {
            return None;
        }
        self.bump();
        Some(self.solids.insert(Solid::new(outer, voids, name)))
    }

    /// The vertex `id` refers to, or `None` if the handle is dead.
    pub fn vertex(&self, id: VertexId) -> Option<&Vertex> {
        self.vertices.get(id)
    }

    /// The edge `id` refers to.
    pub fn edge(&self, id: EdgeId) -> Option<&Edge> {
        self.edges.get(id)
    }

    /// The loop `id` refers to. Named `edge_loop` because `loop` is a keyword.
    pub fn edge_loop(&self, id: LoopId) -> Option<&Loop> {
        self.loops.get(id)
    }

    /// The face `id` refers to.
    pub fn face(&self, id: FaceId) -> Option<&Face> {
        self.faces.get(id)
    }

    /// The shell `id` refers to.
    pub fn shell(&self, id: ShellId) -> Option<&Shell> {
        self.shells.get(id)
    }

    /// The solid `id` refers to.
    pub fn solid(&self, id: SolidId) -> Option<&Solid> {
        self.solids.get(id)
    }

    /// The vertex arena, for callers that must walk everything.
    pub const fn vertices(&self) -> &Arena<VertexId, Vertex> {
        &self.vertices
    }

    /// The edge arena.
    pub const fn edges(&self) -> &Arena<EdgeId, Edge> {
        &self.edges
    }

    /// The loop arena.
    pub const fn loops(&self) -> &Arena<LoopId, Loop> {
        &self.loops
    }

    /// The face arena.
    pub const fn faces(&self) -> &Arena<FaceId, Face> {
        &self.faces
    }

    /// The shell arena.
    pub const fn shells(&self) -> &Arena<ShellId, Shell> {
        &self.shells
    }

    /// The solid arena.
    pub const fn solids(&self) -> &Arena<SolidId, Solid> {
        &self.solids
    }

    /// Every [`Heightfield`](super::carrier::Heightfield) a face in this
    /// topology carries, one yield per face.
    ///
    /// The read the undo ring's terrain budget (`TOOL-242`) is built on: a
    /// `History` of `Snapshot` clones holds one *allocation* per distinct
    /// grid, not one per record, because the grid is shared behind an `Arc`
    /// (see `Heightfield::elevation_bytes`). The ring walks this per snapshot
    /// and dedups on `Heightfield::grid_identity`, so the bound it states is
    /// over *distinct* grids — a record whose terrain is unchanged adds no
    /// new grid to the set.
    ///
    /// Yields duplicates when two faces share one grid (the iterator is per
    /// face, not per distinct buffer); the caller dedups. Read-only, and the
    /// borrow ends with the iterator, so the caller can hold the count it
    /// needs without holding the topology.
    pub fn heightfield_grids(&self) -> impl Iterator<Item = &super::carrier::Heightfield> {
        self.faces
            .iter()
            .filter_map(|(_, face)| match face.surface() {
                super::carrier::Surface::Heightfield(grid) => Some(grid),
                _ => None,
            })
    }

    /// Assemble a topology from six decoded arenas. `persist` only (task `F1`).
    ///
    /// The counterpart of the six accessors above, and the reason it can be this
    /// plain: **the arenas are already checked** — each came out of
    /// [`Arena::from_raw_parts`], which refuses any slot/generation/free-list
    /// state this type could not have reached — and everything *between* them is
    /// [`validate`](super::validate)'s, which is where it has lived since `0.4`.
    ///
    /// So this is deliberately not a builder. It cannot be: the builders above
    /// refuse a handle that does not resolve, and they issue **new** handles, so
    /// replaying a document through them would renumber every id in the file —
    /// the one thing PERSISTENCE.md §4.3.5 forbids. A decoder therefore hands the
    /// arenas over as they were stored and calls
    /// [`validate_solid`](super::validate::validate_solid) afterwards, which is
    /// the same check the builders could never have performed anyway.
    ///
    /// `pub(crate)`: serialization is not a licence to publish representation,
    /// and a caller inside the crate that wants a *new* solid wants `add_solid`.
    pub(crate) fn from_arenas(
        vertices: Arena<VertexId, Vertex>,
        edges: Arena<EdgeId, Edge>,
        loops: Arena<LoopId, Loop>,
        faces: Arena<FaceId, Face>,
        shells: Arena<ShellId, Shell>,
        solids: Arena<SolidId, Solid>,
    ) -> Self {
        Self {
            vertices,
            edges,
            loops,
            faces,
            shells,
            solids,
            // A fresh instance, so a fresh stamp: the number counts *this*
            // value's edits and is not part of what was stored (`PERF-1`).
            topology_revision: 0,
            instance_stamp: NEXT_INSTANCE_STAMP.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Delete `solid` and everything only it could reach.
    ///
    /// **Mark and sweep over the roots** (**D26**). The entities reachable from
    /// `solid`, *less* the entities reachable from every other live root, are
    /// removed. So a face — or an edge, or a single vertex — that another solid
    /// can still reach outlives the first solid that used it, and no surviving
    /// entity is ever left holding a dead handle. Nothing is reference-counted
    /// and nothing points upward: "is anyone else still using this?" is answered
    /// by walking the other roots, which is why [`entity`](super::entity)'s
    /// downward-only rule survives deletion.
    ///
    /// Returns `false` when the handle is already dead, having changed nothing:
    /// deleting twice is a no-op, not a panic.
    ///
    /// **Two things it deliberately does not do.**
    ///
    /// - **It does not collect rootless entities.** Something reachable from no
    ///   root at all — a solid abandoned after failing validation, which
    ///   `wasm_api` does today — is untouched here *by construction*, since it
    ///   is in neither set. Collecting those is the same mark phase with a
    ///   different subtrahend (everything, less everything reachable), and it is
    ///   additive.
    /// - **Its revision bump does not name the solid.** Deletion moves
    ///   [`Topology::topology_revision`] like every other mutation, and that is
    ///   all it says: `PERF-1`'s stamp reports *that* the topology changed, never
    ///   which entity, so a caller that deletes a solid must still call
    ///   [`TessCache::invalidate`](crate::kernel::tess::TessCache::invalidate)
    ///   for it.
    ///
    /// The cost is O(live topology) rather than O(deleted), because the other
    /// roots are re-walked on every call. That is the price of holding no state;
    /// if it ever stops being invisible at document scale, a cached partition is
    /// additive where a reference count would not have been.
    pub fn remove_solid(&mut self, solid: SolidId) -> bool {
        if !self.solids.contains(solid) {
            return false;
        }
        self.bump();
        let target = Root::Solid(solid);
        let doomed = self.reachable_from(std::iter::once(target));
        let kept = self.reachable_from(self.roots().filter(|&root| root != target));

        self.sweep(&doomed, &kept);
        true
    }

    /// Delete an **open** shell root and everything only it could reach — the
    /// second root kind's [`Topology::remove_solid`], same mark-and-sweep
    /// (**D26**), same sharing rules: an entity another root still reaches
    /// outlives this one, and no survivor is left holding a dead handle.
    ///
    /// Returns `false` — having changed nothing — when the handle is dead *or*
    /// the shell is closed. A closed shell is not a root: it is interior
    /// structure of whatever solid owns it, deleting it alone would leave that
    /// solid dangling, and the operation that removes it correctly is
    /// [`Topology::remove_solid`]'s cascade.
    pub fn remove_shell(&mut self, shell: ShellId) -> bool {
        if !self.shells.get(shell).is_some_and(Shell::is_open) {
            return false;
        }
        self.bump();
        let target = Root::Shell(shell);
        let doomed = self.reachable_from(std::iter::once(target));
        let kept = self.reachable_from(self.roots().filter(|&root| root != target));
        self.sweep(&doomed, &kept);
        true
    }

    /// Remove everything in `doomed` that `kept` does not vouch for, one arena
    /// at a time — the sweep half both root removals share.
    fn sweep(&mut self, doomed: &Reachable, kept: &Reachable) {
        for &id in doomed.solids.difference(&kept.solids) {
            self.solids.remove(id);
        }
        for &id in doomed.shells.difference(&kept.shells) {
            self.shells.remove(id);
        }
        for &id in doomed.faces.difference(&kept.faces) {
            self.faces.remove(id);
        }
        for &id in doomed.loops.difference(&kept.loops) {
            self.loops.remove(id);
        }
        for &id in doomed.edges.difference(&kept.edges) {
            self.edges.remove(id);
        }
        for &id in doomed.vertices.difference(&kept.vertices) {
            self.vertices.remove(id);
        }
    }

    /// Every root of this topology — the entities nothing else refers to, and
    /// therefore the set reachability is measured from.
    ///
    /// Two kinds since `TOOL-421`, exactly as the **D12** note here promised
    /// when there was one: every [`Solid`], and every **open** [`Shell`] — a
    /// sheet body is a root with no [`SolidId`]. The second kind arrived as
    /// one variant and one match arm, not a rewrite of the traversal, which
    /// is what asking here rather than reading `self.solids` inside the walk
    /// bought. A *closed* shell is never a root: it is interior structure,
    /// and the solid above it vouches for it. An open shell is a root even
    /// when a (defective) solid also references it — rootness is what keeps a
    /// sheet body alive through its neighbours' deletions, and a defect must
    /// not change who owns whom.
    fn roots(&self) -> impl Iterator<Item = Root> + '_ {
        self.solids.ids().map(Root::Solid).chain(
            self.shells
                .iter()
                .filter(|(_, shell)| shell.is_open())
                .map(|(id, _)| Root::Shell(id)),
        )
    }

    /// Everything `roots` can reach, marked **totally**: a handle that does not
    /// resolve contributes nothing and is not an error.
    ///
    /// Deliberately not assembled from [`Topology::shell_faces`] and its
    /// siblings. Those are the right shape and the wrong totality — they run
    /// through [`Topology::edge_adjacency`], which returns `None` at the first
    /// dead handle, so they refuse to walk exactly the damaged topology a
    /// deletion has to be able to clean up.
    fn reachable_from(&self, roots: impl Iterator<Item = Root>) -> Reachable {
        let mut marked = Reachable::default();
        for root in roots {
            match root {
                Root::Solid(id) => self.mark_solid(id, &mut marked),
                Root::Shell(id) => self.mark_shell(id, &mut marked),
            }
        }
        marked
    }

    fn mark_solid(&self, id: SolidId, marked: &mut Reachable) {
        let Some(solid) = self.solids.get(id) else {
            return;
        };
        if !marked.solids.insert(id) {
            return;
        }
        for shell in solid.shells() {
            self.mark_shell(shell, marked);
        }
    }

    fn mark_shell(&self, id: ShellId, marked: &mut Reachable) {
        let Some(shell) = self.shells.get(id) else {
            return;
        };
        if !marked.shells.insert(id) {
            return;
        }
        for &face in shell.faces() {
            self.mark_face(face, marked);
        }
    }

    fn mark_face(&self, id: FaceId, marked: &mut Reachable) {
        let Some(face) = self.faces.get(id) else {
            return;
        };
        if !marked.faces.insert(id) {
            return;
        }
        for cycle in face.loops() {
            self.mark_loop(cycle, marked);
        }
    }

    fn mark_loop(&self, id: LoopId, marked: &mut Reachable) {
        let Some(cycle) = self.loops.get(id) else {
            return;
        };
        if !marked.loops.insert(id) {
            return;
        }
        for edge_use in cycle.uses() {
            self.mark_edge(edge_use.edge(), marked);
        }
    }

    fn mark_edge(&self, id: EdgeId, marked: &mut Reachable) {
        let Some(edge) = self.edges.get(id) else {
            return;
        };
        if !marked.edges.insert(id) {
            return;
        }
        for vertex in [edge.start(), edge.end()] {
            if self.vertices.contains(vertex) {
                marked.vertices.insert(vertex);
            }
        }
    }

    /// Remove a vertex, edge or face, leaving every reference to it dangling.
    ///
    /// **Test-only, and deliberately so.** The deletion *cascade* — which of an
    /// entity's neighbours go with it — is now settled and implemented by
    /// [`Topology::remove_solid`] (**D26**); this is the opposite operation, and
    /// the reason it survives that arrival is that a *correct* cascade can no
    /// longer produce a dangling handle, so nothing else can reach
    /// `Defect::Dangling` — the validator's most basic check would otherwise
    /// ship unverified. It also builds the damaged topology
    /// [`Topology::reachable_from`] has to walk.
    ///
    /// It stays `#[cfg(test)]`: a caller that wants to delete something calls
    /// [`Topology::remove_solid`].
    #[cfg(test)]
    pub(crate) fn remove_for_test(&mut self, target: crate::kernel::topo::validate::EntityRef) {
        use crate::kernel::topo::validate::EntityRef;
        self.bump();
        match target {
            EntityRef::Vertex(id) => {
                self.vertices.remove(id);
            }
            EntityRef::Edge(id) => {
                self.edges.remove(id);
            }
            EntityRef::Face(id) => {
                self.faces.remove(id);
            }
            EntityRef::Loop(id) => {
                self.loops.remove(id);
            }
            EntityRef::Shell(id) => {
                self.shells.remove(id);
            }
            EntityRef::Solid(id) => {
                self.solids.remove(id);
            }
        }
    }

    /// The vertices an edge use runs from and to, in the direction it is
    /// walked. `None` if the edge handle is dead.
    pub fn use_vertices(&self, edge_use: &EdgeUse) -> Option<(VertexId, VertexId)> {
        Some(self.edge(edge_use.edge())?.vertices(edge_use.orientation()))
    }

    /// The vertices a loop passes through, in traversal order — one per edge
    /// use, taken at the start of each.
    ///
    /// `None` if any handle in the chain is dead. This does **not** check the
    /// loop closes; a broken chain yields a broken polygon, which is exactly
    /// what `validate` reports on.
    pub fn loop_vertices(&self, id: LoopId) -> Option<Vec<VertexId>> {
        self.edge_loop(id)?
            .uses()
            .iter()
            .map(|u| Some(self.use_vertices(u)?.0))
            .collect()
    }

    /// The loop's corner points, in traversal order.
    ///
    /// A **chord polygon**: it samples the vertices only, so a loop containing
    /// arcs is approximated by its corners. That is the right primitive for the
    /// signed-volume check below (exact for planar polygonal faces, which is all
    /// of Phase 0) and for handing rings to `0.5a`'s triangulator; a caller that
    /// needs the curved boundary must walk the edges' curves itself.
    pub fn loop_polygon(&self, id: LoopId) -> Option<Vec<DVec3>> {
        self.loop_vertices(id)?
            .into_iter()
            .map(|v| Some(self.vertex(v)?.point()))
            .collect()
    }

    /// Every distinct face of a shell, in slot order.
    pub fn shell_faces(&self, id: ShellId) -> Option<BTreeSet<FaceId>> {
        Some(self.shell(id)?.faces().iter().copied().collect())
    }

    /// Every distinct edge reached from a shell.
    pub fn shell_edges(&self, id: ShellId) -> Option<BTreeSet<EdgeId>> {
        Some(self.edge_adjacency(id)?.keys().copied().collect())
    }

    /// Every distinct vertex reached from a shell.
    pub fn shell_vertices(&self, id: ShellId) -> Option<BTreeSet<VertexId>> {
        let mut out = BTreeSet::new();
        for edge in self.shell_edges(id)? {
            let edge = self.edge(edge)?;
            out.insert(edge.start());
            out.insert(edge.end());
        }
        Some(out)
    }

    /// Which faces use each edge of `shell`, and in which direction.
    ///
    /// The core adjacency query: a closed orientable shell gives every edge
    /// exactly two entries with opposite orientations, which is what
    /// `validate` checks and what a Phase 6 boolean will walk.
    ///
    /// `None` if any handle in the shell is dead.
    pub fn edge_adjacency(&self, shell: ShellId) -> Option<EdgeAdjacency> {
        let mut adjacency = EdgeAdjacency::new();
        for &face_id in self.shell(shell)?.faces() {
            let face = self.face(face_id)?;
            for loop_id in face.loops() {
                for edge_use in self.edge_loop(loop_id)?.uses() {
                    if !self.edges.contains(edge_use.edge()) {
                        return None;
                    }
                    adjacency.entry(edge_use.edge()).or_default().push(FaceUse {
                        face: face_id,
                        orientation: face.orientation().compose(edge_use.orientation()),
                    });
                }
            }
        }
        Some(adjacency)
    }

    /// Signed volume enclosed by `shell`, by the divergence theorem.
    ///
    /// `V = (1/3) * integral of (x . n) dA` over the boundary, evaluated exactly
    /// for a polyhedron as the sum of signed tetrahedra over a fan
    /// triangulation of each loop. Two properties make that valid here:
    ///
    /// - A fan from *any* vertex of a planar simple polygon gives the correct
    ///   signed area even when the polygon is concave — the L-plan mass at the
    ///   verification gate is exactly that case — because the triangles that
    ///   fall outside cancel.
    /// - Hole loops wind opposite to their outer loop, so their fans subtract.
    ///
    /// Positive when the face normals point outward, which is how "normals
    /// consistently outward" is checked without a point-in-solid test. It is a
    /// **chord** volume for curved edges (see [`Topology::loop_polygon`]); with
    /// every planar face and every edge straight, it is exact.
    ///
    /// A **heightfield** face is not planar, and its chord polygon is its four
    /// flat boundary corners — which carry none of the interior's relief, so
    /// the unrefined fan reads the flat-top volume (1.0 m³ against the mesh's
    /// 1.25 in F9a's fixture). That face's fan is refined per grid cell
    /// instead: the samples are the surface (bilinear interpolation is exact
    /// at them), so the per-cell fans sum the bilinear integral the mesh
    /// measures. See [`Topology::heightfield_fan_volume`].
    ///
    /// **The tetrahedra are taken from a shell-local origin, not from the world
    /// origin** (`0.4h`). The sum is translation-invariant in exact arithmetic —
    /// the offset terms telescope to zero around a closed shell — but not in
    /// floating point: with absolute coordinates each cross product is of order
    /// `d²` for a shell `d` from the origin, while the answer is of order the
    /// shell's own size, so the result is a difference of large near-equal terms.
    /// Measured before this was changed, a 1 cm cube at 9999.9 m came back as
    /// **-1.1e-4 m³** — five orders too large and the wrong *sign*, which
    /// [`validate`](super::validate) duly reported as an inverted shell for a
    /// correctly wound solid. Subtracting a local origin first costs one
    /// subtraction per corner and makes the same case exact to ~1e-10 relative.
    ///
    /// The origin is the shell's first corner: O(1), no bounds walk, and stable
    /// under refinement, which the alternative is not (**D12** — the refinement
    /// step a curved [`Surface`] variant needs is the heightfield fan below; a
    /// refined ring still contains its first corner, whereas a bounds centre
    /// would move with the chords and make the two paths disagree by
    /// construction).
    ///
    /// It must be one origin for the **whole shell**: translation invariance is
    /// a property of the closed sum, so per-loop origins would not cancel and
    /// would return a wrong answer rather than an imprecise one.
    ///
    /// `None` if any handle in the shell is dead.
    pub fn signed_volume(&self, shell: ShellId) -> Option<f64> {
        let faces = self.shell(shell)?.faces();
        let origin = self.shell_origin(faces);
        let mut total = 0.0;
        for &face_id in faces {
            let face = self.face(face_id)?;
            let sign = face.orientation().sign();
            if let Surface::Heightfield(grid) = face.surface() {
                total += sign * self.heightfield_fan_volume(face, grid, origin)?;
            } else {
                for loop_id in face.loops() {
                    total += sign * fan_volume(&self.loop_polygon(loop_id)?, origin);
                }
            }
        }
        Some(total / 6.0)
    }

    /// The refined fan for a heightfield face: every grid cell fanned as its
    /// own polygon, with the face's boundary clipped on.
    ///
    /// The corner polygon alone reads the *flat* top (the boundary hugs the
    /// surface, so its corners carry none of the interior's relief), while
    /// [`tess`](crate::kernel::tess) triangulates the bilinear grid — the two
    /// answers disagreed by the pyramid's volume until this refinement (F9a's
    /// fixture: 1.0 m³ against the mesh's 1.25 m³). The grid's own cells are
    /// the refinement step the note at [`Topology::signed_volume`] reserved:
    /// bilinear interpolation is exact *at* the samples, so the samples are
    /// the surface, and summing the per-cell fans of every cell whose centre
    /// the loop covers reproduces the mesh's integral.
    ///
    /// A kept cell is fanned from its four sample points, whose `z` comes off
    /// the grid — the interior relief the corner polygon cannot see. Boundary
    /// cells are then clipped to the loop in the surface's own `(x, y)`
    /// parameter space, so a loop that does not follow the grid lines still
    /// meets its neighbours along the shared boundary polyline.
    ///
    /// On a boundary cell the mesh and this volume agree in the *direction* of
    /// conservatism, not in value: [`tess`](crate::kernel::tess) clips a
    /// crossed cell exactly against the ring's half-planes while
    /// [`heightfield_loop_fan_volume`] below keeps the cell whole by
    /// `ring_contains(centre).unwrap_or(true)`, so for a diagonal boundary the
    /// two answers differ at O(cell) — both conservative, both erring toward
    /// keeping rather than gapping, and nothing compares the numbers.
    ///
    /// `None` if any handle in the face's boundary is dead, exactly as
    /// [`Topology::loop_polygon`] reports it.
    fn heightfield_fan_volume(
        &self,
        face: &Face,
        grid: &Heightfield,
        origin: DVec3,
    ) -> Option<f64> {
        let mut total = 0.0;
        for loop_id in face.loops() {
            total += heightfield_loop_fan_volume(self, self.edge_loop(loop_id)?, grid, origin);
        }
        Some(total)
    }

    /// The point [`Topology::signed_volume`] fans about: the first corner of the
    /// first face's outer loop.
    ///
    /// For a heightfield-led shell the corner is taken on the surface — the
    /// grid's first sample — because the refined fan's validity rests on the
    /// origin lying on the face: a boundary fan triangle is degenerate (zero
    /// volume) exactly when the origin shares the surface, and the samples are
    /// the one point set guaranteed to lie on every heightfield face. The first
    /// sample is O(1) and, for a grid-aligned loop, is a loop corner too.
    ///
    /// Falls back to the world origin when that corner cannot be read, which
    /// keeps the choice of origin from deciding whether a dead handle is
    /// reported: every face is walked below regardless, so a shell this cannot
    /// resolve is one `signed_volume` returns `None` for anyway. Answering
    /// `DVec3::ZERO` here rather than short-circuiting keeps that `None` coming
    /// from the traversal, exactly as it did before the local origin existed.
    fn shell_origin(&self, faces: &[FaceId]) -> DVec3 {
        let Some(&first) = faces.first() else {
            return DVec3::ZERO;
        };
        let Some(face) = self.face(first) else {
            return DVec3::ZERO;
        };
        if let Surface::Heightfield(grid) = face.surface() {
            // The first sample, on the surface: samples are absolute z (the
            // `Heightfield` type's contract), so only the lateral anchor is
            // the origin's.
            let mut corner = grid.origin();
            corner.z = grid.elevations()[0];
            return corner;
        }
        self.loop_polygon(face.outer())
            .and_then(|points| points.first().copied())
            .unwrap_or(DVec3::ZERO)
    }

    /// Signed volume of a whole solid: its outer shell less its voids.
    ///
    /// Voids enclose negative volume under the "normals point away from
    /// material" convention, so this is a plain sum rather than a subtraction.
    pub fn solid_volume(&self, solid: SolidId) -> Option<f64> {
        let shells: Vec<ShellId> = self.solid(solid)?.shells().collect();
        shells
            .iter()
            .try_fold(0.0, |acc, &shell| Some(acc + self.signed_volume(shell)?))
    }
}

/// One entity that nothing else refers to, from which reachability is measured.
///
/// Two variants since `TOOL-421`: the second root kind this enum existed to
/// receive — an open shell, a sheet body outside any solid — arrived exactly
/// as the **D12** note said it would, as a variant and a match arm instead of
/// a second traversal (see [`Topology::roots`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    Solid(SolidId),
    /// An **open** shell standing as its own root. Closed shells never appear
    /// here — they are interior structure, vouched for by a [`Solid`].
    Shell(ShellId),
}

/// Everything a set of roots can reach, one set per arena.
///
/// `BTreeSet` rather than `HashSet` so the sweep frees slots in slot order:
/// removal pushes the freed index onto the arena's free list, so a hash order
/// would make two identical deletions leave arenas that reuse slots differently.
#[derive(Debug, Default)]
struct Reachable {
    vertices: BTreeSet<VertexId>,
    edges: BTreeSet<EdgeId>,
    loops: BTreeSet<LoopId>,
    faces: BTreeSet<FaceId>,
    shells: BTreeSet<ShellId>,
    solids: BTreeSet<SolidId>,
}

/// Six times the signed volume of the cone from `origin` over one polygon,
/// fan-triangulated from its first point.
///
/// `origin` is subtracted from every corner *before* the cross products, which
/// is where the precision is won or lost: see [`Topology::signed_volume`], whose
/// caller must pass one origin for a whole closed shell.
fn fan_volume(points: &[DVec3], origin: DVec3) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let apex = points[0] - origin;
    points[1..]
        .windows(2)
        .map(|w| apex.dot((w[0] - origin).cross(w[1] - origin)))
        .sum()
}

/// Six times the signed volume of the cone from `origin` over a heightfield
/// loop's refined fan: every cell the loop covers, fanned as its own polygon.
///
/// The loop's role is only to select cells — the boundary edges already lie on
/// the surface exactly (the heightfield face's contract, F9a), so the grid
/// surface over the loop's footprint *is* the face, and the boundary polyline
/// the fan needs is the grid's own samples, not the corner polygon. A cell
/// whose centre the loop covers contributes its four samples, in the loop's
/// winding; a centre within `join` of the ring is *kept* — the conservative
/// direction, erring toward keeping a boundary cell whole rather than gapping
/// it. That is a *direction* agreement with the mesh, not a value agreement:
/// [`tess`](crate::kernel::tess) clips a boundary cell exactly against the
/// ring's half-planes, so the mesh's boundary area and this volume's
/// whole-cell boundary genuinely differ at O(cell) for a diagonal loop, and
/// nothing compares the two numbers.
///
/// The topology is passed whole rather than as an edge resolver so the pcurve
/// fallback can read the vertices too — this is a volume query, not a
/// validator, so a dead handle degrades to `0.0` for that loop rather than
/// poisoning the shell (the caller's own dead-handle `None` still governs).
fn heightfield_loop_fan_volume(
    topo: &Topology,
    edge_loop: &Loop,
    grid: &Heightfield,
    origin: DVec3,
) -> f64 {
    // The boundary in `(x, y)`, one point per edge use's *start*, in the
    // loop's traversal order — the same ring `tess` reads off the pcurves.
    // A use with no pcurve is a contract violation, but this is a volume
    // query, not a validator: fall back to the 3D start point's `(x, y)`,
    // which is exact where the pcurve is recorded and a chord where it is
    // not, matching `loop_polygon`'s own degraded answer.
    let mut ring: Vec<glam::DVec2> = Vec::with_capacity(edge_loop.len());
    for edge_use in edge_loop.uses() {
        let Some(edge) = topo.edge(edge_use.edge()) else {
            return 0.0;
        };
        let point = match edge_use.pcurve() {
            Some(pcurve) => {
                let (t0, t1) = pcurve.parameter_range();
                pcurve.subs(if edge_use.orientation().is_reversed() {
                    t1
                } else {
                    t0
                })
            }
            None => {
                let (start, _) = topo
                    .use_vertices(edge_use)
                    .unwrap_or((edge.start(), edge.end()));
                let Some(vertex) = topo.vertex(start) else {
                    return 0.0;
                };
                vertex.point().truncate()
            }
        };
        ring.push(point);
    }
    if ring.len() < 3 {
        return 0.0;
    }

    // Fan every cell whose centre the ring covers. `ring_contains` is the
    // conservative predicate `tess` shares: `None` (on the boundary) is kept.
    let (cols, rows) = grid.dimensions();
    // The default below is the convention this fan lives by, named rather than
    // silent (TOOL-319): a `None` — a centre within `join` of the ring, the
    // case `ring_contains` refuses to decide — is read as refusal-as-INSIDE,
    // and the cell is kept whole. Inward is the right bias for a volume
    // oracle: the catastrophic direction is a spurious near-zero or negative
    // volume (the −1.1e-4 m³ false inversion `signed_volume` was measured
    // producing, the failure `Defect::InvertedShell` exists to catch), so the
    // sum errs toward keeping rather than gapping; and it is *earned* here,
    // because terrain's producer already refuses chords straying more than
    // `join` off-surface, which bounds how much ring a kept cell can wrongly
    // claim. Do not flip this to refusal-as-outside without a recorded
    // decision.
    let (dx, dy) = grid.spacing();
    // A cell corner is `tess::grid_point`'s point: the origin anchors `(x, y)`
    // only — the sample is its own z (the `Heightfield` type's absolute
    // contract), so the fan measures the same surface the mesh triangulates.
    let corner = grid.origin();
    let sample = |i: usize, j: usize| {
        DVec3::new(
            corner.x + i as f64 * dx,
            corner.y + j as f64 * dy,
            grid.elevations()[j * cols + i],
        )
    };
    let mut total = 0.0;
    for j in 0..rows - 1 {
        for i in 0..cols - 1 {
            let centre = glam::DVec2::new((i as f64 + 0.5) * dx, (j as f64 + 0.5) * dy);
            if !ring_contains(&ring, centre).unwrap_or(true) {
                continue;
            }
            // Counter-clockwise seen from the up side, matching `tess`'s
            // Forward-face winding; the caller's `sign` flips a reversed face.
            let cell = [
                sample(i, j),
                sample(i + 1, j),
                sample(i + 1, j + 1),
                sample(i, j + 1),
            ];
            total += fan_volume(&cell, origin);
        }
    }
    total
}

/// Is `p` inside the 2D ring? This module's seam onto the one shared
/// signed-angle-sum predicate,
/// [`geom::contain::ring_contains`](crate::kernel::geom::contain::ring_contains),
/// which four private copies — this one among them — were merged into by
/// `TOOL-322`. The
/// day two modules shared that body was the day it moved to `geom`, exactly as
/// the note here said it would.
///
/// `None` when `p` lies within `join` of the ring — the boundary case the
/// predicate must not decide, which the cell test above reads as *kept*
/// (conservative: the volume then holds the whole cell rather than gap the
/// boundary), exactly as [`tess`](crate::kernel::tess)'s own use reads it.
/// [`Containment::inside`](crate::kernel::geom::contain::Containment::inside) is
/// that mapping, and the refusal reaches `unwrap_or(true)` above as `None`
/// rather than as `Some(false)`.
///
/// **The tolerance is the document default, and that is the whole content of
/// this wrapper.** This predicate has no tolerance plumbing of its own — its
/// one caller is a volume query, not a validator — so it reads the default
/// rather than take a parameter nothing passes through. The band itself, and
/// the reason it is armed before any `atan2`, live with the shared body.
///
/// **The corners are exact only while pcurves are straight.** The ring handed
/// in is one pcurve start point per edge use, and
/// [`PCurve`](crate::kernel::topo::carrier::PCurve) is line-only today, so
/// the chords ARE the edges. The day the reserved 2D arc variant lands, this
/// seam routes arc uses through
/// [`geom::contain::ring_contains_edges`](crate::kernel::geom::contain::ring_contains_edges)
/// — the sweep-corrected sum `TOOL-323` landed — rather than flattening them
/// to corners a chord sum misreads by up to `2π`.
fn ring_contains(ring: &[glam::DVec2], p: glam::DVec2) -> Option<bool> {
    // Spelled in full rather than imported: the shared predicate and this seam
    // share a name, and `geom::contain::ring_contains` says at the call site
    // which of the two a reader is looking at.
    crate::kernel::geom::contain::ring_contains(ring, p, &Tolerance::default()).inside()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Line3, Plane};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::carrier::Curve;
    use crate::kernel::topo::id::{CapEnd, EntityId, FaceRole, FeatureId, NameRole};
    use crate::kernel::topo::test_shapes::{
        add_prism, box_solid, box_with_cavity, box_with_void, prism, prism_placed, rectangle,
        unit_square, Placement, PrismParts,
    };
    use crate::kernel::topo::validate::validate_solid;
    use glam::DVec2;

    fn body() -> PersistentName {
        PersistentName::new(FeatureId::new(1), NameRole::Body)
    }

    fn plane_xy() -> Surface {
        Surface::Plane(
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &Tolerance::default()).expect("valid"),
        )
    }

    fn two_vertices(topo: &mut Topology) -> (VertexId, VertexId) {
        (
            topo.add_vertex(DVec3::ZERO, body()),
            topo.add_vertex(DVec3::X, body()),
        )
    }

    fn segment(topo: &mut Topology) -> EdgeId {
        let (a, b) = two_vertices(topo);
        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        topo.add_edge(a, b, curve, body()).expect("live vertices")
    }

    /// Builders exist to catch the O(1) caller bug — a handle that does not
    /// resolve — at the point it is made, rather than as a mysterious `None`
    /// three traversals later.
    /// Handles are scoped to one [`Topology`] — nothing distinguishes slot 0 of
    /// one from slot 0 of another — so "dead" here means dead *in this*
    /// topology: a slot that was never issued, or one whose generation moved on.
    #[test]
    fn builders_refuse_dead_handles() {
        use crate::kernel::topo::handle::TopoHandle;
        use crate::kernel::topo::id::EntityId;

        let mut topo = Topology::new();
        let (a, b) = two_vertices(&mut topo);
        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        let edge = topo.add_edge(a, b, curve.clone(), body()).expect("live");

        let stranger = VertexId::from_entity(EntityId::new(999, 0));
        assert!(topo.add_edge(stranger, b, curve.clone(), body()).is_none());
        assert!(topo.add_edge(a, stranger, curve, body()).is_none());

        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live edge");
        assert!(topo.add_loop(vec![]).is_none(), "an empty loop is not one");
        let dead_edge = EdgeId::from_entity(EntityId::new(0, 7));
        assert!(
            topo.add_loop(vec![EdgeUse::new(dead_edge, Orientation::Forward)])
                .is_none(),
            "a stale generation must not resolve"
        );

        let face = topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![], body())
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");
        assert!(
            topo.add_shell(vec![]).is_none(),
            "an empty shell is not one"
        );
        assert!(topo.add_solid(shell, vec![], body()).is_some());
    }

    /// A loop listed as both boundary and hole would count twice in every area
    /// and volume sum, with no error raised anywhere — a silent wrong answer,
    /// which is the class of bug worth refusing at construction.
    #[test]
    fn a_boundary_cannot_also_be_one_of_its_own_holes() {
        let mut topo = Topology::new();
        let edge = segment(&mut topo);
        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live");

        assert!(topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![cycle], body())
            .is_none());
        let face = topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![], body())
            .expect("valid");
        assert!(topo.add_shell(vec![face, face]).is_none(), "duplicate face");

        let shell = topo.add_shell(vec![face]).expect("valid");
        assert!(
            topo.add_solid(shell, vec![shell], body()).is_none(),
            "a shell cannot be its own void"
        );
    }

    /// The traversal every consumer depends on: `0.5b` walks it to tessellate,
    /// `3.0` to collect snap candidates. Each loop must report its corners in
    /// walk order, following reversed uses backwards.
    #[test]
    fn a_loop_reports_its_corners_in_traversal_order() {
        let (mut topo, square) = unit_square();
        let points = topo.loop_polygon(square).expect("live");
        assert_eq!(
            points,
            vec![
                DVec3::ZERO,
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(1.0, 1.0, 0.0),
                DVec3::new(0.0, 1.0, 0.0),
            ]
        );

        // Walking the same edges the other way must reverse the corner order,
        // not repeat the forward one.
        let reversed: Vec<EdgeUse> = topo
            .edge_loop(square)
            .expect("live")
            .uses()
            .iter()
            .rev()
            .map(|u| EdgeUse::new(u.edge(), u.orientation().reversed()))
            .collect();
        let back = topo.add_loop(reversed).expect("live edges");
        let mut expected = points.clone();
        expected.reverse();
        expected.rotate_right(1);
        assert_eq!(topo.loop_polygon(back).expect("live"), expected);
    }

    /// Adjacency is what manifoldness is checked against, so it must compose the
    /// face's sense with the use's: a reversed face walks its loops backwards.
    #[test]
    fn adjacency_composes_the_face_sense_with_the_use_sense() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let adjacency = topo.edge_adjacency(shell).expect("live");

        assert_eq!(adjacency.len(), 12, "a box has twelve edges");
        for (edge, uses) in &adjacency {
            assert_eq!(uses.len(), 2, "edge {edge:?} is not used twice");
            assert_ne!(
                uses[0].orientation(),
                uses[1].orientation(),
                "edge {edge:?} is walked the same way twice"
            );
            assert_ne!(uses[0].face(), uses[1].face());
        }
        assert_eq!(topo.shell_faces(shell).expect("live").len(), 6);
        assert_eq!(topo.shell_edges(shell).expect("live").len(), 12);
        assert_eq!(topo.shell_vertices(shell).expect("live").len(), 8);
    }

    /// The L-plan mass from the verification gate: concave, so a fan
    /// triangulation from an arbitrary corner is only correct because the
    /// triangles falling outside cancel. The case that would expose a
    /// convex-only implementation.
    fn l_plan() -> Vec<DVec2> {
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(6.0, 0.0),
            DVec2::new(6.0, 2.0),
            DVec2::new(2.0, 2.0),
            DVec2::new(2.0, 5.0),
            DVec2::new(0.0, 5.0),
        ]
    }

    /// The divergence theorem, which is the invariant this whole module is
    /// arranged around: volume comes from the boundary alone, is exact for a
    /// polyhedron, and is independent of where the origin sits.
    ///
    /// **`0.4h` made that last clause testable.** Every fixture here used to sit
    /// *at* the origin — boxes at 0, the L-plan over `0..6` — so the property in
    /// the name was claimed and never exercised. Each shape is now measured
    /// twice, once at the origin and once at the far corner of the ±1e4 m model
    /// range, and both must match the closed form to the same relative bound.
    /// Against the world-origin fan this test fails on its first moved fixture.
    ///
    /// The moved fixture is `test_shapes`'s (`0.4i`), not a local one: the
    /// placement, and the two traps in choosing one, are stated once where every
    /// module's tests can reach them.
    #[test]
    fn signed_volume_matches_the_closed_form_and_ignores_the_origin() {
        for (w, d, h) in [(1.0, 1.0, 1.0), (3.0, 5.0, 7.0), (0.25, 4.0, 0.5)] {
            let truth = w * d * h;
            let footprint = rectangle(DVec2::ZERO, DVec2::new(w, d));
            for at in [
                Placement::ORIGIN,
                Placement::far_corner(DVec3::new(w, d, h)),
            ] {
                let (topo, solid) = prism_placed(at, &footprint, &[], h);
                let volume = topo.solid_volume(solid).expect("live");
                assert!(
                    (volume - truth).abs() <= truth * 1e-12,
                    "box {w}x{d}x{h} at {} measured {volume}, truth {truth}",
                    at.translation()
                );
            }
        }

        let truth = (6.0 * 2.0 + 2.0 * 3.0) * 3.0;
        for at in [
            Placement::ORIGIN,
            Placement::far_corner(DVec3::new(6.0, 5.0, 3.0)),
        ] {
            let (topo, solid) = prism_placed(at, &l_plan(), &[], 3.0);
            let volume = topo.solid_volume(solid).expect("live");
            assert!(
                (volume - truth).abs() <= truth * 1e-12,
                "L-plan at {} measured {volume}, truth {truth}",
                at.translation()
            );
        }

        // The shared fixtures still agree with the moved ones, so this test
        // keeps covering the builder the rest of the module uses.
        let (topo, solid) = box_solid(3.0, 5.0, 7.0);
        assert!((topo.solid_volume(solid).expect("live") - 105.0).abs() < 1e-12);
        let (topo, solid) = prism(&l_plan(), &[], 3.0);
        assert!((topo.solid_volume(solid).expect("live") - truth).abs() < 1e-12);
    }

    /// The measurement that made `0.4h` a defect rather than a tidy-up: a
    /// **small** feature **far** from the origin. A metre-scale body out there
    /// survives either way — `0.4b`'s far-from-origin prism is 1 m and was
    /// exact before this changed — so the loss only shows when the answer is
    /// small next to the coordinates it is computed from.
    ///
    /// Measured on 2026-08-07 with the world-origin fan, a 1 mm cube at
    /// 9999.9 m came back as **-8.85e-5 m³** against a truth of 1e-9: eight
    /// orders too large, and *negative*. A 1 cm cube gave -1.10e-4. The sign is
    /// the part that escapes this module — `validate` reads it as
    /// `Defect::InvertedShell` — so both solids, correctly wound, were rejected
    /// outright by the validator. That is asserted below and was red.
    ///
    /// The surviving error is the *input*, not the sum: one ulp at 9999.9 m is
    /// 2^-39 ≈ 1.8e-12 m, so a 1 mm edge held as the difference of two such
    /// coordinates is itself only good to ~2e-9 relative, and a volume to
    /// roughly three times that. No arithmetic over these points can do better
    /// than ~1e-8, which is what the bound below says; the fan measures 6e-10.
    ///
    /// **Re-measured 2026-08-08 (`0.4i`)** while routing this test through the
    /// shared fixture, by making `fan_volume` ignore its origin again: both
    /// cubes come back four orders too large, as recorded — but *positive*
    /// (+1.08e-5 and +8.91e-5), not negative. The magnitude bound is what fails
    /// first today. Keep the sign assertion anyway: which way a cancellation
    /// this total lands depends on the order the faces and loops are summed in,
    /// so `0.4h`'s negative reading is one ordering away, and the sign is the
    /// half that escapes this module as `Defect::InvertedShell`.
    #[test]
    fn a_millimetre_feature_at_the_model_bound_keeps_its_volume_and_its_sign() {
        let tol = Tolerance::default();
        for side in [1e-2, 1e-3] {
            let at = Placement::far_corner(DVec3::splat(side));
            let corner = at.translation();
            let (topo, solid) =
                prism_placed(at, &rectangle(DVec2::ZERO, DVec2::splat(side)), &[], side);
            let truth = side * side * side;
            let volume = topo.solid_volume(solid).expect("live");

            assert!(
                volume > 0.0,
                "a {side} m cube at {corner} measured {volume}: an outward shell must not read as inverted"
            );
            assert!(
                (volume - truth).abs() <= truth * 1e-8,
                "a {side} m cube at {corner} measured {volume}, truth {truth}"
            );
            assert_eq!(
                validate_solid(&topo, solid, &tol),
                vec![],
                "a {side} m cube at {corner} is a valid solid wherever it sits"
            );
        }
    }

    /// `solid_volume` sums its shells, and each shell is fanned about **its
    /// own** first corner — so a solid is a sum of numbers each computed in a
    /// different local frame, and each has to be right on its own terms.
    ///
    /// The void here is a 1 mm cavity in a 2 m block, which is what makes the
    /// per-shell part of "shell-local" load-bearing rather than decorative: the
    /// block is large enough to survive a world-origin fan, the cavity is not,
    /// and only a *per-shell* origin gets both. A single origin shared across
    /// the solid — the block's corner, say — would leave the cavity measured
    /// from 2 m away and back at the error this row exists to remove.
    ///
    /// It must not go finer than a shell. Translation invariance is a property
    /// of the **closed** sum, so a per-loop or per-face origin would not
    /// telescope away and would return a wrong answer rather than an imprecise
    /// one — a much worse failure, and silent.
    #[test]
    fn every_shell_is_measured_about_its_own_origin() {
        let cavity = 1e-3;
        let (topo, solid) = box_with_cavity(Placement::far_corner(DVec3::splat(2.0)), 2.0, cavity);
        let outer_shell = topo.solid(solid).expect("live").outer();
        let void_shell = topo.solid(solid).expect("live").voids()[0];

        let block = topo.signed_volume(outer_shell).expect("live");
        let hole = topo.signed_volume(void_shell).expect("live");
        let truth = cavity * cavity * cavity;

        assert!((block - 8.0).abs() <= 8.0 * 1e-12, "block measured {block}");
        assert!(
            hole < 0.0,
            "cavity measured {hole}: a void shell encloses negative volume"
        );
        assert!(
            (hole + truth).abs() <= truth * 1e-8,
            "cavity measured {hole}, truth {}",
            -truth
        );
        assert!(
            (topo.solid_volume(solid).expect("live") - (8.0 - truth)).abs() <= 1e-11,
            "the solid is the block less the cavity"
        );
    }

    /// A void encloses negative volume under the "normals point away from
    /// material" convention, so a solid's volume is the plain sum of its
    /// shells — no special-casing, which is what makes Phase 6 subtraction a
    /// matter of appending a shell.
    #[test]
    fn a_void_subtracts_from_the_solid_volume() {
        let (mut topo, solid) = crate::kernel::topo::test_shapes::box_with_void();
        let outer = topo.solid(solid).expect("live").outer();
        let void = topo.solid(solid).expect("live").voids()[0];

        assert!((topo.signed_volume(outer).expect("live") - 8.0).abs() < 1e-12);
        assert!((topo.signed_volume(void).expect("live") + 1.0).abs() < 1e-12);
        assert!((topo.solid_volume(solid).expect("live") - 7.0).abs() < 1e-12);

        // Deleting a face leaves the traversal dangling rather than lying about
        // the volume.
        let face = topo.shell(outer).expect("live").faces()[0];
        topo.faces.remove(face);
        assert!(topo.signed_volume(outer).is_none());
        assert!(topo.solid_volume(solid).is_none());
    }

    /// A solid whose top face is a heightfield, the volume disagreement this
    /// row exists to close: a 2×2-cell pyramid grid (only the centre sample
    /// raised, to 1.0) over the unit square, walls and a flat base at z = -1.
    /// `validate.rs` and `tess.rs` build the same shape by hand; it is repeated
    /// here because `test_shapes` is a fifth file this row does not own and the
    /// builder wants to live beside the assertion that reads it.
    ///
    /// The corner polygon of the top face is its four flat boundary corners,
    /// so the *unrefined* fan reads the flat-top 1.0 m³. The mesh — and the
    /// bilinear truth — add the pyramid's `Σ (z₁+z₂+z₃+z₄)/4 · dx·dy` =
    /// 4 · ¼ · 0.25 = 0.25 m³. This is the fixture the brief measures
    /// (1.0 against 1.25), and the assertion below is its done-condition.
    fn heightfield_topped_solid() -> (Topology, SolidId) {
        let t = Tolerance::default();
        let name = |role: NameRole| PersistentName::new(FeatureId::new(1), role);
        let wall = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let top = FaceRole::Cap(CapEnd::End);
        let base = FaceRole::Cap(CapEnd::Start);

        let grid = Heightfield::new(
            DVec3::ZERO,
            0.5,
            0.5,
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a 3x3 pyramid");
        let corner = |j: usize| {
            let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)][j];
            DVec3::new(x, y, 0.0)
        };
        let ground = |j: usize| DVec3::new(corner(j).x, corner(j).y, -1.0);

        let mut topo = Topology::new();
        let top_v: Vec<VertexId> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), top).expect("distinct faces");
                topo.add_vertex(corner(j), name(role))
            })
            .collect();
        let base_v: Vec<VertexId> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), base).expect("distinct faces");
                topo.add_vertex(ground(j), name(role))
            })
            .collect();

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };
        let mut top_e = Vec::with_capacity(4);
        let mut base_e = Vec::with_capacity(4);
        let mut side_e = Vec::with_capacity(4);
        for j in 0..4 {
            let next = (j + 1) % 4;
            let role = NameRole::edge(wall(j), top).expect("distinct faces");
            let curve = straight(&topo, top_v[j], top_v[next]);
            top_e.push(
                topo.add_edge(top_v[j], top_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall(j), base).expect("distinct faces");
            let curve = straight(&topo, base_v[j], base_v[next]);
            base_e.push(
                topo.add_edge(base_v[j], base_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall((j + 3) % 4), wall(j)).expect("distinct faces");
            let curve = straight(&topo, top_v[j], base_v[j]);
            side_e.push(
                topo.add_edge(top_v[j], base_v[j], curve, name(role))
                    .expect("live vertices"),
            );
        }

        let pcurve = |topo: &Topology, edge: EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                pa.truncate(),
                pb.truncate(),
            ))
        };
        let top_loop = topo
            .add_loop(
                (0..4)
                    .map(|j| {
                        EdgeUse::with_pcurve(
                            top_e[j],
                            Orientation::Forward,
                            pcurve(&topo, top_e[j], Orientation::Forward),
                        )
                    })
                    .collect(),
            )
            .expect("live edges");
        let top_face = topo
            .add_face(
                Surface::Heightfield(grid),
                Orientation::Forward,
                top_loop,
                vec![],
                name(NameRole::Face(top)),
            )
            .expect("live loop");

        let base_loop = topo
            .add_loop(
                (0..4)
                    .map(|j| EdgeUse::new(base_e[j], Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        let base_face = topo
            .add_face(
                Surface::Plane(
                    Plane::new(DVec3::new(0.0, 0.0, -1.0), DVec3::X, DVec3::Y, &t)
                        .expect("valid plane"),
                ),
                Orientation::Reversed,
                base_loop,
                vec![],
                name(NameRole::Face(base)),
            )
            .expect("live loop");

        let mut faces = vec![top_face, base_face];
        for j in 0..4 {
            let next = (j + 1) % 4;
            let wall_loop = topo
                .add_loop(vec![
                    EdgeUse::new(base_e[j], Orientation::Forward),
                    EdgeUse::new(side_e[next], Orientation::Reversed),
                    EdgeUse::new(top_e[j], Orientation::Reversed),
                    EdgeUse::new(side_e[j], Orientation::Forward),
                ])
                .expect("live edges");
            let along = corner(next).truncate() - corner(j).truncate();
            let plane = Plane::new(ground(j), along.extend(0.0), DVec3::Z, &t)
                .expect("a wall has independent axes");
            faces.push(
                topo.add_face(
                    Surface::Plane(plane),
                    Orientation::Forward,
                    wall_loop,
                    vec![],
                    name(NameRole::Face(wall(j))),
                )
                .expect("live loop"),
            );
        }

        let shell = topo.add_shell(faces).expect("live faces");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");
        (topo, solid)
    }

    /// **The brief's done-condition.** The topological volume of a
    /// heightfield-topped solid agrees with the mesh's bilinear truth, not with
    /// the flat top its corner polygon describes. Before the refinement this
    /// read 1.0 m³ against the mesh's 1.25 — the two volume paths disagreed on
    /// a solid each of them passed.
    #[test]
    fn a_heightfield_topped_solid_measures_the_bilinear_volume_not_the_flat_top() {
        let (topo, solid) = heightfield_topped_solid();
        assert!(
            validate_solid(&topo, solid, &Tolerance::default()).is_empty(),
            "the fixture itself is a valid solid"
        );
        let volume = topo.solid_volume(solid).expect("live");
        assert!(
            (volume - 1.25).abs() < 1e-12,
            "topological volume {volume} against the bilinear 1.25 m³ (the flat top reads 1.0)"
        );
    }

    /// The refinement fans the cells the loop *covers*, not the whole grid:
    /// shrink the top loop to the south-west quarter (one cell, hugging the
    /// surface, flat there) and the covered cell alone contributes. This is
    /// what keeps a boundary loop that does not span the grid from reading
    /// terrain it does not bound — the loop is the selector, the grid its
    /// refinement. The walls still meet the old boundary, so the shell is no
    /// longer closed and the absolute number is not meaningful; what is
    /// asserted is that only the south-west cell's fan is summed.
    #[test]
    fn a_heightfield_fan_covers_only_the_cells_its_loop_bounds() {
        let (mut topo, solid) = heightfield_topped_solid();
        let name = |role: NameRole| PersistentName::new(FeatureId::new(9), role);
        let top_role = FaceRole::Cap(CapEnd::End);
        let quarter = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.5, 0.0, 0.0),
            DVec3::new(0.5, 0.5, 0.0),
            DVec3::new(0.0, 0.5, 0.0),
        ];
        let role = NameRole::Face(top_role);
        let vs: Vec<VertexId> = quarter
            .iter()
            .map(|&p| topo.add_vertex(p, name(role)))
            .collect();
        let mut es = Vec::with_capacity(4);
        for j in 0..4 {
            let k = (j + 1) % 4;
            let curve = Curve::Line(Line3::new(quarter[j], quarter[k]));
            es.push(
                topo.add_edge(vs[j], vs[k], curve, name(role))
                    .expect("live vertices"),
            );
        }
        let uses: Vec<EdgeUse> = (0..4)
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                        quarter[j].truncate(),
                        quarter[(j + 1) % 4].truncate(),
                    )),
                )
            })
            .collect();
        let loop_id = topo.add_loop(uses).expect("live edges");
        let shell = topo.solid(solid).expect("live").outer();
        let old_top = topo.shell(shell).expect("live").faces()[0];
        let old = topo.face(old_top).expect("live");
        let shrunk = topo
            .add_face(
                old.surface().clone(),
                Orientation::Forward,
                loop_id,
                vec![],
                old.name(),
            )
            .expect("live loop");
        let swapped: Vec<FaceId> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .map(|&f| if f == old_top { shrunk } else { f })
            .collect();
        let shell = topo.add_shell(swapped).expect("live faces");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");

        // Only cell (0,0) is covered. Its four samples are all z=0 (the
        // pyramid's lift is the centre sample (1,1), outside this cell), so
        // the top face contributes its flat fan — exactly the unrefined
        // answer over the quarter. The volume is not asserted (the shell is
        // open); what is asserted is that the covered cell's samples, and no
        // other's, drive the top face's contribution. Compare the same shell
        // measured with the loop shrunk against a hand-computed single-cell
        // fan: the difference between the shrunk and full readings is the
        // three uncovered cells' contribution, which must be the pyramid's
        // 0.25 m³ — the lift lives entirely in the uncovered cells.
        let shrunk_volume = topo.solid_volume(solid).expect("live");
        let (full_topo, full_solid) = heightfield_topped_solid();
        let full_volume = full_topo.solid_volume(full_solid).expect("live");
        assert!(
            (full_volume - shrunk_volume - 0.25).abs() < 1e-12,
            "the uncovered cells contribute exactly the pyramid's 0.25 m³: full {full_volume}, shrunk {shrunk_volume}"
        );
    }

    /// **TOOL-319's done-condition, the graze.** First, `ring_contains`
    /// itself: a point well inside a ring is `Some(true)`, well outside is
    /// `Some(false)`, and a point *on* a segment — dead on it, the per-edge
    /// `atan2` singularity — is `None`, the refusal the doc comment has
    /// promised since the fan landed and the body only now arms.
    ///
    /// Second, the bias it feeds. Shrink the top loop eastward by half a
    /// `join` (5e-6 m): the two east cells' centres (0.75, 0.25) and
    /// (0.75, 0.75) now sit *inside* the join band of the moved west edge,
    /// which crosses both cells. `ring_contains` refuses each centre, and
    /// `unwrap_or(true)` — refusal-as-inside — keeps both cells whole. The
    /// volume is then the flat unit square (walls and base reach the moved
    /// loop) plus the **whole** pyramid: 1.0 + 0.25 = 1.25 m³. Under
    /// refusal-as-OUTSIDE the two grazed cells would be gapped, carrying away
    /// their flat 0.5 m³ and 0.125 m³ of pyramid lift for a reading of
    /// 0.625 m³ — the sign convention is asserted against that number, not
    /// left vague, and the pyramid sample (1,1) sitting outside the loop is
    /// irrelevant: kept cells fan from their grid samples, not their centres.
    /// The test flips loudly if a future strengthening of the sampler stops
    /// keeping a grazed cell whole.
    #[test]
    fn a_grazing_cell_is_kept_whole_by_refusal_as_inside() {
        let unit = [
            DVec2::new(0.0, 0.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(0.0, 1.0),
        ];
        assert_eq!(ring_contains(&unit, DVec2::new(0.5, 0.5)), Some(true));
        assert_eq!(ring_contains(&unit, DVec2::new(2.0, 0.5)), Some(false));
        assert_eq!(
            ring_contains(&unit, DVec2::new(0.5, 0.0)),
            None,
            "a point on a segment is refused, not rounded into an answer"
        );

        let (mut topo, solid) = heightfield_topped_solid();
        let half_join = Tolerance::DEFAULT_JOIN / 2.0;
        let name = |role: NameRole| PersistentName::new(FeatureId::new(10), role);
        let top_role = FaceRole::Cap(CapEnd::End);
        let graze = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0 - half_join, 0.0, 0.0),
            DVec3::new(1.0 - half_join, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let role = NameRole::Face(top_role);
        let vs: Vec<VertexId> = graze
            .iter()
            .map(|&p| topo.add_vertex(p, name(role)))
            .collect();
        let mut es = Vec::with_capacity(4);
        for j in 0..4 {
            let k = (j + 1) % 4;
            let curve = Curve::Line(Line3::new(graze[j], graze[k]));
            es.push(
                topo.add_edge(vs[j], vs[k], curve, name(role))
                    .expect("live vertices"),
            );
        }
        let uses: Vec<EdgeUse> = (0..4)
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                        graze[j].truncate(),
                        graze[(j + 1) % 4].truncate(),
                    )),
                )
            })
            .collect();
        let loop_id = topo.add_loop(uses).expect("live edges");
        let shell = topo.solid(solid).expect("live").outer();
        let old_top = topo.shell(shell).expect("live").faces()[0];
        let old = topo.face(old_top).expect("live");
        let shrunk = topo
            .add_face(
                old.surface().clone(),
                Orientation::Forward,
                loop_id,
                vec![],
                old.name(),
            )
            .expect("live loop");
        let swapped: Vec<FaceId> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .map(|&f| if f == old_top { shrunk } else { f })
            .collect();
        let shell = topo.add_shell(swapped).expect("live faces");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");

        let volume = topo.solid_volume(solid).expect("live");
        assert!(
            (volume - 1.25).abs() < 1e-12,
            "the grazed east cells are kept whole: {volume} against 1.25 m³ \
             (refusal-as-outside would gap them and read 0.625 m³)"
        );
    }

    /// Topology is a snapshot unit: `1.2`'s undo ring clones it whole, and
    /// `Element::solid` resolves into it afterwards. A clone must therefore be
    /// independent and compare equal.
    #[test]
    fn a_clone_is_an_independent_snapshot() {
        let (mut topo, solid) = box_solid(2.0, 2.0, 2.0);
        let snapshot = topo.clone();
        assert_eq!(topo, snapshot);

        let vertex = topo.vertices.ids().next().expect("non-empty");
        *topo.vertices.get_mut(vertex).expect("live") = Vertex::new(DVec3::splat(100.0), body());

        assert_ne!(topo, snapshot);
        assert!((snapshot.solid_volume(solid).expect("live") - 8.0).abs() < 1e-12);
    }

    /// The identity that makes a fan valid: an empty or degenerate ring
    /// contributes nothing rather than a `NaN`.
    #[test]
    fn degenerate_rings_contribute_no_volume() {
        let o = DVec3::ZERO;
        assert_eq!(fan_volume(&[], o), 0.0);
        assert_eq!(fan_volume(&[DVec3::X], o), 0.0);
        assert_eq!(fan_volume(&[DVec3::X, DVec3::Y], o), 0.0);
        // A triangle through the apex point encloses no cone volume.
        assert_eq!(fan_volume(&[DVec3::ZERO, DVec3::X, DVec3::Y], o), 0.0);
        // And that is a statement about the *fan origin*, not about the world
        // origin: the same triangle taken from a point off its plane does
        // enclose one, which is the term `signed_volume` relies on being
        // measured locally.
        assert_eq!(
            fan_volume(&[DVec3::ZERO, DVec3::X, DVec3::Y], -DVec3::Z),
            1.0
        );
    }

    #[test]
    fn accessors_resolve_live_handles_and_refuse_dead_ones() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let face = topo.shell(shell).expect("live").faces()[0];
        let cycle = topo.face(face).expect("live").outer();
        let edge_use = topo.edge_loop(cycle).expect("live").uses()[0].clone();
        let edge = topo.edge(edge_use.edge()).expect("live").clone();
        assert!(topo.vertex(edge.start()).is_some());
        assert_eq!(
            topo.use_vertices(&edge_use),
            Some((edge.start(), edge.end()))
        );
        assert_eq!(topo.solids().len(), 1);
        assert_eq!(topo.shells().len(), 1);
        assert_eq!(topo.faces().len(), 6);
        assert_eq!(topo.loops().len(), 6);
        assert_eq!(topo.edges().len(), 12);
        assert_eq!(topo.vertices().len(), 8);

        let dead = topo.solids.ids().next().expect("live");
        topo.solids.remove(dead);
        assert!(topo.solid(dead).is_none());
        assert!(topo.solid_volume(dead).is_none());
        assert_eq!(Topology::new(), Topology::default());
    }

    /// A face's name is the atom of the naming scheme; the fixtures must carry
    /// real ones, or every name-versus-adjacency check in `validate` would be
    /// testing the fixture rather than the validator.
    #[test]
    fn fixture_faces_carry_derivation_names() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let roles: Vec<NameRole> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .map(|&f| topo.face(f).expect("live").name().role())
            .collect();

        assert!(roles.contains(&NameRole::Face(FaceRole::Cap(CapEnd::Start))));
        assert!(roles.contains(&NameRole::Face(FaceRole::Cap(CapEnd::End))));
        for edge in 0..4u32 {
            assert!(roles.contains(&NameRole::Face(FaceRole::Sweep { profile_edge: edge })));
        }
        assert_eq!(
            topo.solid(solid).expect("live").name().role(),
            NameRole::Body
        );
    }

    // ---- deletion by mark and sweep (`0.4e`, D26) ----------------------------

    /// Live counts arena by arena: vertices, edges, loops, faces, shells,
    /// solids. Every wrong cascade leaves a *valid* topology behind, so what
    /// separates the right one from a sweep that stopped a level too early is
    /// the count.
    fn counts(topo: &Topology) -> [usize; 6] {
        [
            topo.vertices.len(),
            topo.edges.len(),
            topo.loops.len(),
            topo.faces.len(),
            topo.shells.len(),
            topo.solids.len(),
        ]
    }

    /// Live handles arena by arena, untyped so the six can sit in one array.
    ///
    /// Compared instead of two whole `Topology` values because removal advances
    /// slot generations and pushes freed slots onto a free list: two deletion
    /// orders leave equal live sets in unequal arenas, and `PartialEq` would
    /// report a difference that means nothing about what survived.
    fn live(topo: &Topology) -> [Vec<EntityId>; 6] {
        [
            topo.vertices.ids().map(VertexId::entity).collect(),
            topo.edges.ids().map(EdgeId::entity).collect(),
            topo.loops.ids().map(LoopId::entity).collect(),
            topo.faces.ids().map(FaceId::entity).collect(),
            topo.shells.ids().map(ShellId::entity).collect(),
            topo.solids.ids().map(SolidId::entity).collect(),
        ]
    }

    /// Every handle held by a live entity resolves — "nothing dangles" stated
    /// over the arenas themselves.
    ///
    /// Stronger than `validate_solid` here, and deliberately so: the validator
    /// walks what one solid reaches, so it cannot see an entity the sweep
    /// stranded outside every solid.
    fn assert_no_dangling(topo: &Topology) {
        for (id, solid) in topo.solids.iter() {
            for shell in solid.shells() {
                assert!(topo.shells.contains(shell), "{id:?} -> dead {shell:?}");
            }
        }
        for (id, shell) in topo.shells.iter() {
            for &face in shell.faces() {
                assert!(topo.faces.contains(face), "{id:?} -> dead {face:?}");
            }
        }
        for (id, face) in topo.faces.iter() {
            for cycle in face.loops() {
                assert!(topo.loops.contains(cycle), "{id:?} -> dead {cycle:?}");
            }
        }
        for (id, cycle) in topo.loops.iter() {
            for edge_use in cycle.uses() {
                let edge = edge_use.edge();
                assert!(topo.edges.contains(edge), "{id:?} -> dead {edge:?}");
            }
        }
        for (id, edge) in topo.edges.iter() {
            assert!(topo.vertices.contains(edge.start()), "{id:?} -> dead start");
            assert!(topo.vertices.contains(edge.end()), "{id:?} -> dead end");
        }
    }

    /// A 1 m cube's faces, added to `topo` with its low corner at `corner` and
    /// **no shell assembled**, so the test decides what two solids share.
    fn unit_prism(topo: &mut Topology, corner: DVec2, feature: u32) -> PrismParts {
        add_prism(
            topo,
            &[&rectangle(corner, corner + DVec2::ONE)],
            0.0,
            1.0,
            feature,
            false,
        )
    }

    /// The counts of one such cube, which is the unit every assertion below is
    /// stated in.
    const CUBE: [usize; 6] = [8, 12, 6, 6, 1, 1];

    fn solid_over(topo: &mut Topology, faces: Vec<FaceId>) -> SolidId {
        let shell = topo.add_shell(faces).expect("live faces");
        topo.add_solid(shell, vec![], body()).expect("live shell")
    }

    /// Invariant 2, and the one worth writing first: every wrong answer passes
    /// "nothing dangles", and only a count catches a cascade that stopped one
    /// level too early. A void and an inner loop are here because they are the
    /// two branches a walk down the outer shell alone would miss.
    #[test]
    fn removing_the_only_solid_leaves_every_arena_empty() {
        let fixtures = [
            box_solid(2.0, 3.0, 4.0),
            box_with_void(),
            prism(
                &rectangle(DVec2::ZERO, DVec2::splat(4.0)),
                &[&crate::kernel::topo::test_shapes::hole(
                    DVec2::ONE,
                    DVec2::splat(3.0),
                )],
                2.0,
            ),
        ];
        for (mut topo, solid) in fixtures {
            assert!(topo.remove_solid(solid), "the handle was live");
            assert_eq!(counts(&topo), [0; 6]);
            assert!(topo.solid(solid).is_none());
        }
    }

    /// Invariant 1 in the disjoint case: a neighbour that shares nothing must
    /// lose nothing, and must still validate — not merely still resolve.
    #[test]
    fn a_disjoint_neighbour_survives_whole() {
        let mut topo = Topology::new();
        let a_parts = unit_prism(&mut topo, DVec2::ZERO, 1);
        let b_parts = unit_prism(&mut topo, DVec2::new(5.0, 0.0), 2);
        let a = solid_over(&mut topo, a_parts.faces);
        let b = solid_over(&mut topo, b_parts.faces);
        assert_eq!(counts(&topo), [16, 24, 12, 12, 2, 2]);

        assert!(topo.remove_solid(a));
        assert_eq!(counts(&topo), CUBE);
        assert!(topo.solid(a).is_none());

        let defects = validate_solid(&topo, b, &Tolerance::default());
        assert!(defects.is_empty(), "{defects:?}");
        assert!((topo.solid_volume(b).expect("live") - 1.0).abs() < 1e-12);
        assert_no_dangling(&topo);
    }

    /// Invariant 3 at its coarsest, and the only sharing case that is also a
    /// pair of *valid* solids: two solids over one shell. The first deletion
    /// must take the solid record and nothing else, and the second must then
    /// take everything.
    #[test]
    fn two_solids_over_one_shell_share_all_of_it() {
        let mut topo = Topology::new();
        let parts = unit_prism(&mut topo, DVec2::ZERO, 1);
        let shell = topo.add_shell(parts.faces).expect("live faces");
        let a = topo.add_solid(shell, vec![], body()).expect("live shell");
        let b = topo.add_solid(shell, vec![], body()).expect("live shell");

        assert!(topo.remove_solid(a));
        assert_eq!(counts(&topo), CUBE, "only the solid record was unshared");
        let defects = validate_solid(&topo, b, &Tolerance::default());
        assert!(defects.is_empty(), "{defects:?}");
        assert_no_dangling(&topo);

        assert!(topo.remove_solid(b));
        assert_eq!(counts(&topo), [0; 6]);
    }

    /// Invariant 3 at face granularity: one face in two shells outlives the
    /// first solid, and takes exactly its own loop, edges and vertices with it
    /// when the second goes.
    ///
    /// The pair is not a body anyone could build — two closed shells cannot
    /// share a face *and* both keep outward normals, since the shared face's
    /// normal would have to point two ways at once, and a shell stores no
    /// per-face sense to fix that. Validity is pinned by the two cases above;
    /// what this pins is that survival is decided by **reachability**, at the
    /// granularity of a single entity, and not by kind or by shell membership.
    #[test]
    fn a_face_in_two_shells_outlives_the_first_solid() {
        let mut topo = Topology::new();
        let a_parts = unit_prism(&mut topo, DVec2::ZERO, 1);
        let b_parts = unit_prism(&mut topo, DVec2::new(5.0, 0.0), 2);
        let shared = a_parts.start_cap;
        let a = solid_over(&mut topo, a_parts.faces.clone());
        let mut b_faces = b_parts.faces;
        b_faces.push(shared);
        let b = solid_over(&mut topo, b_faces);

        assert!(topo.remove_solid(a));
        // B's own cube, plus the shared cap and exactly what it reaches: its
        // one loop, its four edges, their four vertices.
        assert_eq!(counts(&topo), [8 + 4, 12 + 4, 6 + 1, 6 + 1, 1, 1]);
        assert!(
            topo.face(shared).is_some(),
            "another shell still reaches it"
        );
        assert!(topo.face(a_parts.end_cap).is_none(), "nothing reaches it");
        for wall in a_parts.walls {
            assert!(topo.face(wall).is_none());
        }
        for &vertex in &a_parts.bottom[0] {
            assert!(topo.vertex(vertex).is_some(), "a corner of the shared cap");
        }
        for &vertex in &a_parts.top[0] {
            assert!(topo.vertex(vertex).is_none(), "the far end went with it");
        }
        assert_no_dangling(&topo);

        assert!(topo.remove_solid(b));
        assert_eq!(counts(&topo), [0; 6]);
    }

    /// Invariant 3 at its finest: two solids sharing **one vertex** and nothing
    /// else. Seven of the first cube's eight corners go; the eighth stays,
    /// because one edge in the other solid still ends there.
    #[test]
    fn a_single_shared_vertex_is_kept_for_the_edge_that_reaches_it() {
        let mut topo = Topology::new();
        let a_parts = unit_prism(&mut topo, DVec2::ZERO, 1);
        let b_parts = unit_prism(&mut topo, DVec2::new(5.0, 0.0), 2);
        let shared = a_parts.bottom[0][0];
        let far = b_parts.bottom[0][0];

        let curve = Curve::Line(Line3::new(
            topo.vertex(shared).expect("live").point(),
            topo.vertex(far).expect("live").point(),
        ));
        let tie = topo.add_edge(shared, far, curve, body()).expect("live");
        let cycle = topo
            .add_loop(vec![EdgeUse::new(tie, Orientation::Forward)])
            .expect("live edge");
        let bridge = topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![], body())
            .expect("live loop");

        let a = solid_over(&mut topo, a_parts.faces.clone());
        let mut b_faces = b_parts.faces;
        b_faces.push(bridge);
        let b = solid_over(&mut topo, b_faces);

        assert!(topo.remove_solid(a));
        assert_eq!(counts(&topo), [8 + 1, 12 + 1, 6 + 1, 6 + 1, 1, 1]);
        assert!(topo.vertex(shared).is_some(), "the tie still ends here");
        for &vertex in a_parts.bottom[0].iter().skip(1) {
            assert!(topo.vertex(vertex).is_none());
        }
        for &vertex in &a_parts.top[0] {
            assert!(topo.vertex(vertex).is_none());
        }
        assert_no_dangling(&topo);

        assert!(topo.remove_solid(b));
        assert_eq!(counts(&topo), [0; 6]);
    }

    /// Invariant 4. Generational handles make "already deleted" decidable, so a
    /// second deletion is a no-op rather than a panic or — worse — a partial
    /// sweep of whatever took the slot over.
    #[test]
    fn a_dead_solid_handle_changes_nothing() {
        use crate::kernel::topo::handle::TopoHandle;

        let mut topo = Topology::new();
        let a_parts = unit_prism(&mut topo, DVec2::ZERO, 1);
        let b_parts = unit_prism(&mut topo, DVec2::new(5.0, 0.0), 2);
        let a = solid_over(&mut topo, a_parts.faces);
        let b = solid_over(&mut topo, b_parts.faces);

        assert!(topo.remove_solid(a));
        let after = live(&topo);
        assert!(!topo.remove_solid(a), "already gone");
        assert_eq!(live(&topo), after);

        let never_issued = SolidId::from_entity(EntityId::new(999, 0));
        assert!(!topo.remove_solid(never_issued));
        assert_eq!(live(&topo), after);

        let defects = validate_solid(&topo, b, &Tolerance::default());
        assert!(defects.is_empty(), "{defects:?}");
    }

    /// Two solids sharing a face, plus a bystander that shares nothing.
    fn shared_pair_and_a_bystander() -> (Topology, SolidId, SolidId) {
        let mut topo = Topology::new();
        let a_parts = unit_prism(&mut topo, DVec2::ZERO, 1);
        let b_parts = unit_prism(&mut topo, DVec2::new(5.0, 0.0), 2);
        let c_parts = unit_prism(&mut topo, DVec2::new(10.0, 0.0), 3);
        let a = solid_over(&mut topo, a_parts.faces.clone());
        let mut b_faces = b_parts.faces;
        b_faces.push(a_parts.start_cap);
        let b = solid_over(&mut topo, b_faces);
        solid_over(&mut topo, c_parts.faces);
        (topo, a, b)
    }

    /// Invariant 5. Sharing is decided against whichever roots are live at the
    /// time of each call, so the order two shared solids are deleted in cannot
    /// change what is left — which is also what makes a batch API additive
    /// rather than a different answer (D26).
    #[test]
    fn deletion_order_does_not_change_the_live_set() {
        let (mut forward, a, b) = shared_pair_and_a_bystander();
        assert!(forward.remove_solid(a));
        assert!(forward.remove_solid(b));

        let (mut backward, a, b) = shared_pair_and_a_bystander();
        assert!(backward.remove_solid(b));
        assert!(backward.remove_solid(a));

        assert_eq!(live(&forward), live(&backward));
        assert_eq!(counts(&forward), CUBE, "the bystander, and only it");
        assert_no_dangling(&forward);
        // And the reason the assertion above is over live handles: the arenas
        // themselves differ, because the two orders freed slots in different
        // orders and will hand them back out in different orders.
        assert_ne!(forward, backward);
    }

    /// The boundary this row stops at. An entity no root reaches is in neither
    /// set, so the sweep cannot touch it — collecting those is a separate
    /// subtrahend over the same mark phase, and the abandoned-root leak it would
    /// close is one call in a file this task does not own.
    #[test]
    fn an_entity_no_root_reaches_is_left_alone() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let stray = topo.add_vertex(DVec3::splat(9.0), body());

        assert!(topo.remove_solid(solid));
        assert_eq!(counts(&topo), [1, 0, 0, 0, 0, 0]);
        assert_eq!(
            topo.vertex(stray).map(Vertex::point),
            Some(DVec3::splat(9.0))
        );
    }

    /// The mark walk is **total**, which is the one place this row departs from
    /// the traversals already here: `edge_adjacency` — and so `shell_edges` and
    /// `shell_vertices` — returns `None` at the first dead handle, refusing to
    /// walk exactly the damaged topology a deletion has to cope with.
    #[test]
    fn the_walk_finishes_where_the_adjacency_query_refuses_to_start() {
        use crate::kernel::topo::validate::EntityRef;

        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let face = topo.shell(shell).expect("live").faces()[0];
        let boundary = topo.face(face).expect("live").outer();
        let edge = topo.edge_loop(boundary).expect("live").uses()[0].edge();
        topo.remove_for_test(EntityRef::Edge(edge));

        assert!(
            topo.edge_adjacency(shell).is_none(),
            "the query the mark phase is deliberately not built from"
        );
        assert!(topo.remove_solid(solid));
        assert_eq!(
            counts(&topo),
            [0; 6],
            "a dead handle contributes nothing and stops nothing"
        );
    }

    /// The stamp's whole contract (`PERF-1`): **every mutation that lands moves
    /// it, and nothing else does.** A consumer that skips work while the number
    /// holds still is correct exactly to the extent this is true, so it is
    /// asserted over every builder rather than over one.
    #[test]
    fn every_mutation_that_lands_moves_the_revision() {
        let mut topo = Topology::new();
        let start = topo.topology_revision();

        let moved = |topo: &Topology, last: &mut u64, what: &str| {
            assert_ne!(
                topo.topology_revision(),
                *last,
                "{what} changed the topology and left the stamp behind"
            );
            *last = topo.topology_revision();
        };

        let mut last = start;
        let (a, b) = two_vertices(&mut topo);
        moved(&topo, &mut last, "add_vertex");

        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        let edge = topo.add_edge(a, b, curve, body()).expect("live vertices");
        moved(&topo, &mut last, "add_edge");

        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live edge");
        moved(&topo, &mut last, "add_loop");

        let face = topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![], body())
            .expect("live loop");
        moved(&topo, &mut last, "add_face");

        let shell = topo.add_shell(vec![face]).expect("live face");
        moved(&topo, &mut last, "add_shell");

        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");
        moved(&topo, &mut last, "add_solid");

        assert!(topo.remove_solid(solid));
        moved(&topo, &mut last, "remove_solid");

        // A read is not a mutation, and neither is a traversal that allocates.
        let _ = topo.solids().len();
        let _ = topo.vertex(a);
        assert_eq!(
            topo.topology_revision(),
            last,
            "reading the topology moved the stamp"
        );
    }

    /// The other half of the contract: a **refused** builder changed nothing, so
    /// a consumer keyed on the stamp must not be told to rebuild. Cheap to get
    /// wrong — bumping at the top of each builder would compile and would make
    /// every rejected caller bug cost a frame's work.
    #[test]
    fn a_refused_mutation_leaves_the_revision_alone() {
        use crate::kernel::topo::handle::TopoHandle;

        let mut topo = Topology::new();
        let (a, _) = two_vertices(&mut topo);
        let before = topo.topology_revision();

        let stranger = VertexId::from_entity(EntityId::new(999, 0));
        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        assert!(topo.add_edge(stranger, a, curve, body()).is_none());
        assert!(topo.add_loop(vec![]).is_none());
        assert!(topo.add_shell(vec![]).is_none());
        assert!(!topo.remove_solid(SolidId::from_entity(EntityId::new(4, 0))));

        assert_eq!(
            topo.topology_revision(),
            before,
            "a call that changed nothing must not cost a rebuild"
        );
    }

    /// The stamp is **provenance, not content** — so equality ignores it, and a
    /// clone keeps it. Both halves matter: `F3b` compares a saved `Snapshot`
    /// against the live one to answer "modified?", and a decoded document
    /// (`from_arenas`, stamp 0) must compare equal to the topology it was saved
    /// from, or every loaded file would report unsaved changes.
    #[test]
    fn equality_is_content_and_ignores_the_revision() {
        let (built, _) = box_solid(1.0, 1.0, 1.0);
        // The decoder's route, exactly: the six arenas as they were stored,
        // handed over without replaying a single builder — so the stamp of the
        // value that comes back is 0 while the one it was taken from is deep
        // into its session's edits.
        let decoded = Topology::from_arenas(
            built.vertices().clone(),
            built.edges().clone(),
            built.loops().clone(),
            built.faces().clone(),
            built.shells().clone(),
            built.solids().clone(),
        );

        assert_eq!(
            decoded.topology_revision(),
            0,
            "a fresh value, a fresh stamp"
        );
        assert_ne!(
            built.topology_revision(),
            decoded.topology_revision(),
            "the builders must be visible to a consumer watching the stamp"
        );
        assert!(
            built == decoded,
            "the same six arenas are the same topology, whatever their histories"
        );

        let copy = built.clone();
        assert_eq!(
            copy.topology_revision(),
            built.topology_revision(),
            "a clone is the same value at the same point in its history"
        );
    }

    // ---- the instance stamp (`TOOL-125`) ------------------------------------

    /// The stamp's one contract: **no two `Topology` instances ever share
    /// one** — including the two a clone produces, which is the case a
    /// revision-keyed cache cannot see (draw / undo / draw-else hands the slot
    /// a new instance at an old revision). Asserted over the property, not the
    /// issuing mechanism.
    #[test]
    fn every_instance_carries_a_stamp_no_other_instance_carries() {
        let (built, _) = box_solid(1.0, 1.0, 1.0);
        let clone = built.clone();
        let decoded = Topology::from_arenas(
            built.vertices().clone(),
            built.edges().clone(),
            built.loops().clone(),
            built.faces().clone(),
            built.shells().clone(),
            built.solids().clone(),
        );
        let empty = Topology::new();

        assert_ne!(built.instance_stamp(), clone.instance_stamp());
        assert_ne!(built.instance_stamp(), decoded.instance_stamp());
        assert_ne!(clone.instance_stamp(), decoded.instance_stamp());
        assert_ne!(empty.instance_stamp(), built.instance_stamp());
        assert_eq!(clone, built, "the stamps differ; the content does not");
    }

    /// A restored undo snapshot is exactly that clone: same arenas, same
    /// revision, a **new instance** — so a consumer keyed on
    /// `(instance_stamp, topology_revision)` sees the swap that a key on the
    /// revision alone cannot.
    #[test]
    fn an_undo_restored_clone_is_a_new_instance_at_an_old_revision() {
        let (mut session, _) = box_solid(1.0, 1.0, 1.0);
        let checkpoint = session.clone();
        let _ = two_vertices(&mut session); // draw something else
        assert_ne!(session.topology_revision(), checkpoint.topology_revision());

        let restored = checkpoint.clone(); // undo puts the checkpoint back
        assert_eq!(restored.topology_revision(), checkpoint.topology_revision());
        assert_ne!(restored.instance_stamp(), checkpoint.instance_stamp());
        assert_ne!(restored.instance_stamp(), session.instance_stamp());
    }

    /// A square sheet: one face on the XY plane over a fresh unit-square loop,
    /// standing as an **open shell root** named `name`.
    fn add_sheet(topo: &mut Topology, name: PersistentName) -> (ShellId, FaceId) {
        let corners = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let vertices: Vec<VertexId> = corners.iter().map(|&p| topo.add_vertex(p, name)).collect();
        let edges: Vec<EdgeId> = (0..4)
            .map(|i| {
                let (a, b) = (vertices[i], vertices[(i + 1) % 4]);
                let line = Line3::new(corners[i], corners[(i + 1) % 4]);
                topo.add_edge(a, b, Curve::Line(line), name).expect("live")
            })
            .collect();
        let boundary = topo
            .add_loop(
                edges
                    .iter()
                    .map(|&e| EdgeUse::new(e, Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        let face = topo
            .add_face(plane_xy(), Orientation::Forward, boundary, vec![], name)
            .expect("live loop");
        let shell = topo.add_open_shell(vec![face], name).expect("live face");
        (shell, face)
    }

    /// **The second root kind, against D26's mark-and-sweep** (`TOOL-421`).
    /// Before this row, reachability was keyed on solid roots alone, so a
    /// parentless shell was garbage by construction — the exact sentence the
    /// brief quotes. Now an open shell is a root: it survives a neighbouring
    /// solid's deletion, keeps alive whatever it shares with one, and dies by
    /// [`Topology::remove_shell`] — which refuses closed shells, because they
    /// are interior structure whose deletion is the owning solid's cascade.
    #[test]
    fn an_open_shell_is_a_root_that_survives_sweeps_and_shares_entities() {
        let mut topo = Topology::new();
        let parts = add_prism(
            &mut topo,
            &[&rectangle(DVec2::ZERO, DVec2::splat(1.0))],
            0.0,
            1.0,
            1,
            false,
        );
        let boundary = topo.add_shell(parts.faces.clone()).expect("live faces");
        let solid = topo.add_solid(boundary, vec![], body()).expect("live");

        // A sheet body over one of the SOLID'S OWN faces — sharing, not a
        // copy, which is what makes the kept-walk observable: only a root of
        // the second kind can vouch for this face once the solid is gone.
        let shared = parts.faces[0];
        let sheet_name = PersistentName::new(FeatureId::new(2), NameRole::Body);
        let sheet = topo
            .add_open_shell(vec![shared], sheet_name)
            .expect("live face");
        assert!(topo.shell(sheet).expect("live").is_open());
        assert_eq!(topo.shell(sheet).expect("live").name(), Some(sheet_name));

        assert!(topo.remove_solid(solid), "the neighbour goes");
        assert!(
            topo.face(shared).is_some(),
            "the shared face outlives the solid: the sheet root vouches for it"
        );
        assert!(
            topo.shell(sheet).is_some(),
            "the sheet itself survived the sweep"
        );
        assert!(topo.solid(solid).is_none(), "the solid is gone");
        assert_eq!(
            topo.faces().len(),
            1,
            "the five faces only the solid reached went with it"
        );

        // remove_shell is the sheet's own deletion, and only the sheet's.
        assert!(!topo.remove_shell(boundary), "a dead handle is a no-op");
        let revision = topo.topology_revision();
        assert!(topo.remove_shell(sheet));
        assert!(
            topo.topology_revision() > revision,
            "deletion is a mutation"
        );
        assert_eq!(topo.shells().len(), 0);
        assert_eq!(topo.faces().len(), 0);
        assert_eq!(topo.loops().len(), 0);
        assert_eq!(topo.edges().len(), 0);
        assert_eq!(topo.vertices().len(), 0, "nothing was left behind");
        assert!(!topo.remove_shell(sheet), "deleting twice is a no-op");
    }

    /// The refusal half of [`Topology::remove_shell`]: a **closed** shell is
    /// not a root, so removal through this path is refused with nothing
    /// changed — the owning solid's cascade is the operation that ends it.
    #[test]
    fn remove_shell_refuses_a_closed_shell_and_changes_nothing() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let boundary = topo.solid(solid).expect("live").outer();
        let untouched = topo.clone();

        assert!(!topo.remove_shell(boundary));
        assert_eq!(topo, untouched, "a refusal mutates nothing");
        assert!(topo.solid(solid).is_some());
    }

    /// Two sheets sharing one face: removing the first must keep everything
    /// the second still reaches — the same sharing rule two solids enjoy,
    /// stated for the root kind that has no solid above it.
    #[test]
    fn two_sheets_over_one_face_share_all_of_it() {
        let mut topo = Topology::new();
        let name = |feature: u32| PersistentName::new(FeatureId::new(feature), NameRole::Body);
        let (first, face) = add_sheet(&mut topo, name(1));
        let second = topo.add_open_shell(vec![face], name(2)).expect("live");

        assert!(topo.remove_shell(first));
        assert!(topo.face(face).is_some(), "the second sheet vouches");
        assert!(topo.shell(second).is_some());
        assert_eq!(topo.shells().len(), 1);

        assert!(topo.remove_shell(second));
        assert_eq!(topo.vertices().len(), 0, "the last root took everything");
    }

    /// `add_open_shell` holds `add_shell`'s line: same reference checks, same
    /// refusals, and a refused call moves nothing — revision included.
    #[test]
    fn add_open_shell_refuses_what_add_shell_refuses() {
        let mut topo = Topology::new();
        let (_, face) = add_sheet(&mut topo, body());
        let revision = topo.topology_revision();

        assert!(topo.add_open_shell(vec![], body()).is_none(), "empty");
        assert!(
            topo.add_open_shell(vec![face, face], body()).is_none(),
            "duplicate face"
        );
        let dead = {
            use crate::kernel::topo::handle::TopoHandle;
            FaceId::from_entity(EntityId::new(99, 0))
        };
        assert!(topo.add_open_shell(vec![dead], body()).is_none());
        assert_eq!(
            topo.topology_revision(),
            revision,
            "refusals do not move the revision"
        );
    }
}
