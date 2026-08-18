//! The object id space and the draw walk: everything about *which objects
//! exist and in what order they are drawn*, with no `wgpu` in it. Owned by
//! task `2.1b`; the logic and the tests are `2.1`'s, moved.
//!
//! # Why this is not in `scene.rs`
//!
//! It was, and its seven tests never ran. `lib.rs` gates `mod scene` to
//! `wasm32`, so `pnpm test:core` never compiles that file — and `done`'s wasm
//! leg is a plain `cargo check`, which builds the lib target and therefore does
//! **not** compile `#[cfg(test)]` **at all**. Not "compiles but does not run":
//! does not compile. A deliberate type error inside those tests left every gate
//! green (measured 2026-08-07, see `PLAN.md`'s `2.1b` section).
//!
//! Nothing here needs a GPU, which `2.1` had already noticed and worked around —
//! its fixtures build no `GpuMesh` because that needs a `wgpu::Device`. So the
//! tests were pure, and only their *address* was gated. Moving them to this
//! module — whose parent already declares itself free of `wgpu`/`wasm-bindgen`
//! precisely so it unit-tests on the host — is what makes them real.
//!
//! # What stayed behind
//!
//! `scene.rs` keeps [`GpuMesh`](crate::scene::GpuMesh), `vertex_layout`,
//! `upload_mesh` and the `DrawableMesh` impl — the parts that genuinely name
//! `wgpu` — and re-exports every name here, so `renderer.rs` and the
//! `wasm_api/` modules are untouched by the split.
//!
//! # Handles are generational, not indices (`2.1`)
//!
//! Both collections are [`Arena`](crate::model::Arena)s and both hand out opaque
//! handles — [`ObjectId`] and [`MeshId`], each a newtype over `EntityId` so one
//! cannot be passed where the other belongs (`AGENTS.md` invariant 7). The arena
//! is `0.6`'s and is deliberately *not* reimplemented here: a second slot table
//! would be a second id space with its own stale-handle bugs.
//!
//! Two consequences are the whole reason `2.1` existed:
//!
//! * **Removing an object renumbers nothing.** Every other handle stays valid,
//!   and a handle to the removed object resolves to `None` rather than to
//!   whatever later reuses its slot. That is what makes a selection set, an undo
//!   record or a JavaScript-side object list survive a `Delete`.
//! * **Arena iteration is sparse, so an arena index is not a GPU slot.** The
//!   per-object uniform buffer is addressed by *dynamic offset*, which must stay
//!   dense; [`ObjectStore::draw_order`] is the single walk that assigns those
//!   offsets, and its position — not the handle inside it — is the slot.

use std::cell::RefCell;

use glam::{DMat4, DVec3, Vec3};

use crate::kernel::tess::RenderOrigin;
use crate::kernel::topo::id::EntityId;
use crate::model::element::{srgb_bytes_to_linear, DisplayState};
use crate::model::Arena;
use crate::pick::{GridPick, PickBoundsCache};

/// What [`ObjectStore`] needs to know about a mesh in order to decide whether an
/// object is drawable and where it sits.
///
/// Two questions, both answerable without a GPU, which is what lets the store —
/// and every one of its tests — live on the host. `scene.rs` implements this for
/// `GpuMesh`; the tests implement it for a stub.
///
/// It is deliberately **not** a general mesh trait. `MeshData` already exists
/// and is a different thing (CPU geometry, pre-upload); this is the narrow
/// question "can this be drawn, and how big is it", asked of whatever the store
/// happens to be holding.
pub trait DrawableMesh {
    /// Indices in the mesh. Zero means there is nothing to draw, which is a
    /// legitimate transient state rather than an error — see
    /// [`ObjectStore::clear_meshes`].
    fn index_count(&self) -> u32;

    /// Local-space bounds, used for framing the camera.
    ///
    /// f32 because it comes from mesh data, which is GPU-side by invariant 2.
    /// [`ObjectStore::bounds`] widens to f64 before applying the placement, for
    /// the reason given there.
    fn bounds(&self) -> (Vec3, Vec3);
}

/// Handle to a mesh the store is holding.
///
/// A *separate id space* from [`ObjectId`]: both are `(index, generation)` pairs
/// and would substitute for each other silently without the newtypes, exactly as
/// `model/store.rs` argues for `ElementId` and `LevelId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(EntityId);

/// Handle to a placed object.
///
/// Stable across the removal of any *other* object, and across the full scene
/// rebuild that a moving render origin forces (`wasm_api/draw.rs`,
/// `sync_scene`):
/// that rebuild replaces meshes and leaves objects alone, so a handle handed out
/// before it still names the same object after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(EntityId);

impl ObjectId {
    /// The slot this handle names.
    ///
    /// **Not a position in anything drawn.** The arena is sparse once anything
    /// has been removed, and the GPU slot is a position in
    /// [`ObjectStore::draw_order`] instead — see that method. This is half of
    /// the handle's identity and is meaningful only paired with
    /// [`ObjectId::generation`].
    pub const fn index(self) -> u32 {
        self.0.index()
    }

    /// How many times this slot has been reused before the object it names.
    ///
    /// The other half of the identity, and the half that makes a stale handle
    /// detectable: a handle whose generation no longer matches the slot's
    /// resolves to `None` rather than to the object that took the slot over.
    pub const fn generation(self) -> u32 {
        self.0.generation()
    }
}

// `to_bits` was here until `2.1a` (2026-08-08), and its removal is the whole of
// that row. It packed the handle into one integer for the one boundary that
// could not carry a struct — JavaScript, where an id arrived as a `number`,
// i.e. an f64, exact only to 2^53. An `EntityId` is 64 bits, so **no total
// lossless packing into a `number` exists**: the packing spent all 53 bits (the
// full 32-bit slot index and 21 bits of generation) and returned `None` above
// that, which the boundary then reported to the user as a failed creation.
//
// The cap was not raised, because raising it cannot work — 64 into 53 does not
// go at any split. It was deleted, by making the boundary carry the two fields
// instead of an encoding of them (`{index, generation}`, see
// `wasm_api/objects.rs`'s `ObjectHandle`). The two accessors above are what
// that boundary reads, and they are total.
//
// A constructor is deliberately **not** here. Nothing turns a pair back into an
// `ObjectId` yet, and `EntityId::new` is public, so `from_parts` is one additive
// `pub const fn` for the first caller that needs one — `2.3`'s `Hide`/`Show` or
// a `Delete` command, which are what will send a handle the other way.

/// Where an object sits, in **render space**.
///
/// Render space is model space minus [`RenderOrigin::offset`] — the space every
/// vertex the renderer receives is already in, and the space `renderer.rs`
/// composes its view-projection for. A newtype rather than a bare `DMat4`
/// because the two spaces differ by a translation of up to the 1e4 m model
/// bound: a model-space matrix stored here compiles, draws, and puts the object
/// one offset away from where it belongs, which is a defect no screenshot shows.
/// `GATE` asked for this to be said in the type rather than in a comment, and
/// this is that.
///
/// It stays **f64** for the same reason the model does (invariant 2). The
/// narrowing happens once, at `ObjectData::new`.
///
/// **This is render state, which is why the store is in `geometry/` and not in
/// `model/`** — D8 keeps render state out of the semantic model, and a type
/// whose whole job is to name the render origin's offset is the clearest case
/// of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderPlacement(DMat4);

impl RenderPlacement {
    /// A mesh whose vertices already carry the offset — everything `tess.rs`
    /// produces — is placed with this.
    pub const IDENTITY: Self = Self(DMat4::IDENTITY);

    /// Move a model-space placement into render space.
    ///
    /// The one constructor that knows which direction the offset goes, so the
    /// sign is written down once. `Element::placement` (`0.6c`) is the first
    /// producer of a non-identity model-space placement; the ground quad in
    /// `renderer.rs` is the worked example that exists today.
    pub fn from_model(origin: RenderOrigin, placement: DMat4) -> Self {
        Self(DMat4::from_translation(-origin.offset()) * placement)
    }

    /// A model-space transform applied to a mesh whose vertices are **already**
    /// render-space — everything `kernel::tess` produces (`4.1`).
    ///
    /// **Not [`RenderPlacement::from_model`], and the difference is a whole
    /// offset.** That constructor is for a mesh authored about the *model*
    /// origin — the ground quad — where `translate(-offset) * placement` is
    /// exactly right. A tessellated solid has had the offset subtracted already,
    /// so its vertex is `v = m - offset`; to land the point at `T(m) - offset`
    /// the offset has to be added back before `T` and taken off after, which is
    /// the conjugation below. Passing such a mesh through `from_model` instead
    /// draws it at `T(v) - offset`, i.e. one full offset out of place, and at a
    /// zero render origin the two agree — so the mistake is invisible until a
    /// document sits far enough from the world origin for
    /// [`RenderOrigin::for_bounds`](crate::kernel::tess::RenderOrigin::for_bounds)
    /// to move it, which is the failure mode the newtype exists to catch.
    ///
    /// `transform` is in model space and stays f64 (invariant 2): it is composed
    /// with the offset, which reaches 1e4 m.
    pub fn for_render_mesh(origin: RenderOrigin, transform: DMat4) -> Self {
        Self(
            DMat4::from_translation(-origin.offset())
                * transform
                * DMat4::from_translation(origin.offset()),
        )
    }

    /// The matrix, for the one consumer that has to narrow it to f32.
    pub const fn matrix(self) -> DMat4 {
        self.0
    }
}

/// The render-side mirror of an element's display state (`2.3`).
///
/// **A cache of a document fact, not a second record of one.** The truth for
/// both channels is [`Element`](crate::model::Element) — `visible` and
/// `color_override` — because `scene.rs` is `wasm32`-gated (so state there is
/// untestable) and because `1.2` snapshots the `Document` for undo (so state
/// outside it is silently un-undoable). What lives here is what the *frame*
/// needs, refreshed from the document by [`ObjectStore::set_object_display`].
///
/// Two things it does that the document deliberately does not:
///
/// * it **resolves** the colour, applying the caller's default where the element
///   has no override — the model stores the absence of one and must not invent a
///   default it does not own (**D51**);
/// * it **converts** those bytes from sRGB to the linear floats the shader wants.
///   The surface is `Srgb`, so a shader value is linear light; a naive `/ 255.0`
///   would darken every colour the user picked. The conversion is the model's —
///   [`srgb_bytes_to_linear`](crate::model::element::srgb_bytes_to_linear),
///   shared with every exporter since `F4d` — and only the narrowing to f32 is
///   this module's, in [`linear_color`].
///
/// The fields are private for exactly that second reason: a `[f32; 4]` that
/// reached the GPU without passing through [`DisplayMirror::from_element`] would
/// be a plausible-looking colour in the wrong space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayMirror {
    visible: bool,
    color: [f32; 4],
}

impl DisplayMirror {
    /// A shown object of a colour that is already linear.
    ///
    /// The seed [`ObjectStore::add_object`] uses, and the one path for a caller
    /// with no element behind it — a boundary that builds solids the
    /// [`Document`](crate::model::Document) knows nothing about has no display
    /// state to mirror for those.
    pub const fn shown(color: [f32; 4]) -> Self {
        Self {
            visible: true,
            color,
        }
    }

    /// Learn **every** display channel from one element, in one call.
    ///
    /// One function rather than one per channel is the whole of `2.3`'s
    /// correction to `F0a`: a refresh that picked up `visible` and left the
    /// colour behind would be a second reader of one document fact, which is the
    /// divergence the single-walk rule exists to stop. Adding `Lock` (D12) is a
    /// field on [`DisplayState`] and a line here, and every call site inherits it.
    ///
    /// `default_color` is what an element with no override resolves to — today
    /// [`geometry::draw`](crate::geometry::draw)'s `DEFAULT_COLOR` grey. It is
    /// an argument and not a constant because "the default" is the *consumer's*
    /// to choose, and Phase 7 resolves it from material and layer before this is
    /// reached.
    pub fn from_element(state: DisplayState, default_color: [f32; 4]) -> Self {
        Self {
            visible: state.visible,
            color: state.color_override.map_or(default_color, linear_color),
        }
    }

    /// Whether a frame draws this object. See [`ObjectStore::draw_order`], which
    /// is the only thing that should be asking.
    pub const fn visible(self) -> bool {
        self.visible
    }

    /// The object's colour, **linear**, ready for `ObjectData`.
    pub const fn color(self) -> [f32; 4] {
        self.color
    }
}

/// The document's sRGB bytes (**D51**) as the linear floats a shader multiplies
/// with — [`srgb_bytes_to_linear`](crate::model::element::srgb_bytes_to_linear),
/// narrowed here and nowhere else.
///
/// The transfer function itself lives beside the encoding it undoes, in
/// `model/element.rs` (`F4d`). It was written out here first, and the glTF
/// exporter wrote it a second time *because* this copy was private to a module
/// that row did not own — two writings of one curve being two answers to "what
/// colour did the user pick", which differ the day either one is corrected.
///
/// The narrowing is this module's own business and stays here, in the shape
/// invariant 2 uses for geometry: wide in the model, f32 only at the boundary
/// the GPU reads. `ObjectData` carries f32, and the difference between decoding
/// in f32 and decoding in f64 is a last-bit one on a value that is about to be
/// multiplied by a light.
fn linear_color(bytes: [u8; 4]) -> [f32; 4] {
    srgb_bytes_to_linear(bytes).map(|channel| channel as f32)
}

/// A placed instance of a mesh.
///
/// Read-only to everything outside this module: the fields are `pub` for the
/// renderer's benefit, but the way to *change* one is
/// [`ObjectStore::set_object_mesh`] and friends, so the arena stays the only
/// thing that decides what is live.
pub struct Object {
    pub mesh: MeshId,
    pub placement: RenderPlacement,
    /// What the document says about how this object is shown. Replaced whole by
    /// [`ObjectStore::set_object_display`]; never edited a channel at a time.
    pub display: DisplayMirror,
}

/// What it takes to place a mesh in the store.
///
/// A descriptor rather than positional arguments because `name`, `layer` and
/// `visible` are all on the roadmap (`2.3`, from `IDEA-3`) and each would
/// otherwise be a signature break at every call site (D12). Room, not the
/// extension: a field lands here when it has a consumer, and `2.3` decided that
/// the *truth* for visibility is `model::Element`, so what arrives here is a
/// mirror refreshed on rebuild.
///
/// **`2.3` deliberately added no field here, and the reason is worth stating
/// because it is the opposite of what the paragraph above predicts.** A new
/// field on this struct is *still* a break at every call site — Rust struct
/// literals are exhaustive, and both existing callers write one — so the
/// descriptor buys nothing over positional arguments unless a `Default` or a
/// builder arrives with it. Visibility is not a *creation* parameter anyway: it
/// arrives from the document, changes without the object being recreated, and
/// must land on the two channels together. So it is seeded here (every new
/// object is [`DisplayMirror::shown`]) and refreshed through
/// [`ObjectStore::set_object_display`] — the same split
/// [`ObjectStore::set_object_mesh`] already uses for the mesh handle.
pub struct ObjectDesc {
    pub mesh: MeshId,
    pub placement: RenderPlacement,
    /// The object's colour, **linear**, for a caller with no element behind it.
    /// One built from an element goes through [`DisplayMirror::from_element`],
    /// which is where sRGB is converted.
    pub color: [f32; 4],
}

/// Meshes plus the objects that instance them.
///
/// Generic in the mesh payload so the bookkeeping can be tested without a GPU;
/// `scene.rs` instantiates it as `Scene = ObjectStore<GpuMesh>` and adds the one
/// method that needs a `wgpu::Device`.
pub struct ObjectStore<M> {
    meshes: Arena<M>,
    /// One [`PickBoundsCache`] per mesh, kept beside it in its own arena so
    /// the mesh payload stays free of it (`TOOL-124`). See
    /// [`ObjectStore::pick_bounds`].
    pick_bounds: Arena<RefCell<PickBoundsCache>>,
    /// The grid-pick geometry of a heightfield mesh, keyed by the same
    /// [`MeshId`] (`TOOL-226`). A mesh over a `Surface::Heightfield` shell
    /// holds **no** retained [`PickMesh`](crate::pick::PickMesh) at all —
    /// the DDA walk reads its kept samples straight off this grid — so the
    /// f64 triangle soup and its bounds cache are never built for terrain.
    /// `None` at a slot names a flat (non-heightfield) mesh, whose pick
    /// geometry lives in the payload as it always has.
    pick_grids: Arena<Option<GridPick>>,
    objects: Arena<Object>,
    /// Bumped whenever a mutation changes what a frame would draw (`PERF-1`).
    /// See [`ObjectStore::object_revision`].
    object_revision: u64,
}

/// Hand-written rather than derived: `#[derive(Default)]` on a generic struct
/// bounds `M: Default`, and `GpuMesh` is not — it owns GPU buffers. The store is
/// empty for every `M`, so the bound is an artefact of the derive, not a real
/// requirement.
impl<M> Default for ObjectStore<M> {
    fn default() -> Self {
        Self {
            meshes: Arena::new(),
            pick_bounds: Arena::new(),
            pick_grids: Arena::new(),
            objects: Arena::new(),
            object_revision: 0,
        }
    }
}

impl<M> ObjectStore<M> {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many times this store has changed what a frame would draw
    /// (`PERF-1`), for a consumer that wants to know in O(1) whether it may
    /// reuse last frame's work.
    ///
    /// **Every mutator moves it; a mutator that changed nothing does not.**
    /// `set_object_placement` and `set_object_display` are the two that can be
    /// handed the value already there — `sync_objects` refreshes both over
    /// *every* entry after any command — and writing the same value is not a
    /// change: treating it as one would rebuild the whole overlay each time a
    /// user hid an unrelated object, which is exactly the O(model) idle cost
    /// this stamp exists to remove.
    ///
    /// It counts **draw-visible** state: placements, display mirrors, mesh
    /// links, and objects arriving or leaving. It is not a content hash of the
    /// meshes themselves — geometry changes are
    /// [`Topology::topology_revision`](crate::kernel::topo::Topology::topology_revision)'s
    /// to report, and the two are read side by side.
    ///
    /// Instance-local, like the topology's: the numbers of two stores mean
    /// nothing to each other, and comparing across a `clear` is comparing one
    /// store with itself, which is the only supported use.
    pub const fn object_revision(&self) -> u64 {
        self.object_revision
    }

    /// Record that what a frame draws has changed.
    fn bump(&mut self) {
        self.object_revision = self.object_revision.wrapping_add(1);
    }

    /// Take ownership of a mesh and return its handle.
    ///
    /// The pure half of `Scene::upload_mesh`, split out so the upload — the only
    /// part that needs a `wgpu::Device` — stays in `scene.rs`.
    ///
    /// **The pick broad phase is reset here** (`TOOL-124`): a re-upload is the
    /// only invalidation a [`PickBoundsCache`] has, because a mesh is immutable
    /// once uploaded. The cache is refilled lazily by the next pick through
    /// [`ObjectStore::pick_bounds`], so this costs one arena insert and no
    /// triangle walk.
    pub fn insert_mesh(&mut self, mesh: M) -> MeshId {
        // Bumped although no object points at this mesh yet: the caller is
        // mid-upload and the `set_object_mesh` that follows bumps too, so the
        // cost is nothing and the rule stays "every mutator", which is the one
        // form of this that a later method cannot forget to follow.
        self.bump();
        let id = self.meshes.insert(mesh);
        // Insert a fresh cache rather than reusing whatever was at this slot:
        // a reused slot means a mesh was dropped and re-uploaded, which is
        // exactly the invalidation the broad phase exists to survive.
        self.pick_bounds
            .insert(RefCell::new(PickBoundsCache::new()));
        self.pick_grids.insert(None);
        MeshId(id)
    }

    /// Record that the mesh at `id` picks through its heightfield grid
    /// (`TOOL-226`) rather than through a retained [`PickMesh`](crate::pick::PickMesh).
    ///
    /// Called beside `insert_mesh` by the upload path, which is the one
    /// place that knows the mesh is a heightfield display. The payload is
    /// the [`GridPick`] — the shared grid, the upload's stride, the face's
    /// winding — and the arena slot is keyed by the [`MeshId`] itself, so a
    /// re-upload at the same slot (a re-stride) replaces it exactly as the
    /// mesh and its bounds cache are replaced.
    pub fn set_mesh_grid_pick(&mut self, id: MeshId, grid: GridPick) {
        if let Some(slot) = self.pick_grids.get_mut(id.0) {
            *slot = Some(grid);
        }
    }

    /// The grid-pick geometry of the mesh at `id`, when it is a heightfield
    /// display — `None` for a flat mesh or a dead handle.
    pub fn grid_pick(&self, id: MeshId) -> Option<&GridPick> {
        self.pick_grids.get(id.0).and_then(Option::as_ref)
    }

    /// The [`PickBoundsCache`] for `mesh`, or `None` if the handle is dead.
    ///
    /// The cache lives in its own arena beside the meshes, keyed by the same
    /// [`MeshId`] — not in the mesh payload, because `GpuMesh` is
    /// `PartialEq`-compared and cloned into the GPU upload path, and an
    /// identity stamp or a box list would ride both. Interior mutability
    /// (`RefCell`, the `Acquire` precedent from `PERF-7`) is what lets
    /// `Scene::raycast` keep its `&self` signature: the narrow phase mutates
    /// nothing the cache does not already own, and a second raycast of the
    /// same mesh re-syncs only if the mesh was re-uploaded.
    pub fn pick_bounds(&self, mesh: MeshId) -> Option<&RefCell<PickBoundsCache>> {
        self.pick_bounds.get(mesh.0)
    }

    /// The mesh `mesh` names, or `None` if the handle is dead.
    ///
    /// The one read the store did not already expose, added for `TOOL-183`'s
    /// drain: the boundary's pick-bounds rebuild needs the retained
    /// [`PickMesh`](crate::pick::PickMesh) the upload kept, and that lives
    /// in the payload (`GpuMesh::pick`) — behind the same handle the cache
    /// is keyed by. Deliberately not used by the draw walks, which read
    /// through [`ObjectStore::draw_order`]'s filter instead.
    pub fn mesh(&self, mesh: MeshId) -> Option<&M> {
        self.meshes.get(mesh.0)
    }

    /// Drop every mesh, leaving the objects — and therefore every [`ObjectId`]
    /// already handed out — alone.
    ///
    /// This is what a moving render origin needs: every vertex buffer was built
    /// against the old origin and none of them can be reused, but *which objects
    /// exist* has not changed. Between this call and the re-upload each object's
    /// [`Object::mesh`] is dead, which [`ObjectStore::object_is_drawable`]
    /// reports and [`ObjectStore::draw_order`] skips, so a frame landing in the
    /// middle draws less rather than drawing garbage.
    pub fn clear_meshes(&mut self) {
        self.bump();
        self.meshes = Arena::new();
        self.pick_bounds = Arena::new();
        self.pick_grids = Arena::new();
    }

    /// Place a mesh in the store, returning a handle to the new object.
    ///
    /// The object starts **shown**. A hidden element's object is created shown
    /// and hidden by the same `sync_scene` pass, before any frame runs, so there
    /// is no window in which it appears — see [`ObjectDesc`] for why the flag is
    /// not a creation parameter.
    pub fn add_object(&mut self, desc: ObjectDesc) -> ObjectId {
        self.bump();
        ObjectId(self.objects.insert(Object {
            mesh: desc.mesh,
            placement: desc.placement,
            display: DisplayMirror::shown(desc.color),
        }))
    }

    /// Refresh a live object's mirror of its element's display state (`2.3`).
    ///
    /// `false` if the handle is dead, in which case nothing is disturbed —
    /// [`ObjectStore::set_object_mesh`]'s contract, for the same reason.
    ///
    /// **Whole-value, and there is deliberately no `set_object_visible`.** The
    /// caller reads [`Element::display`](crate::model::Element::display) and
    /// writes the result; a per-channel setter is how a refresh comes to update
    /// visibility and not colour, which is the divergence `2.3` exists to
    /// prevent. It is also what makes `Lock` (D12) cost nothing here.
    pub fn set_object_display(&mut self, id: ObjectId, display: DisplayMirror) -> bool {
        match self.objects.get_mut(id.0) {
            Some(object) => {
                // The write is unconditional, the *stamp* is not: `sync_objects`
                // refreshes every entry's mirror after every command, and a
                // frame's worth of skipped work should not turn on whether a
                // caller happened to re-send the value already there
                // (`PERF-1`).
                let changed = object.display != display;
                object.display = display;
                if changed {
                    self.bump();
                }
                true
            }
            None => false,
        }
    }

    /// Point a live object at a different mesh.
    ///
    /// The replace half of the API `GATE` found missing: re-tessellating after
    /// the render origin moves produces a new [`MeshId`] for an object that must
    /// keep its old [`ObjectId`]. `false` if the handle is dead, in which case
    /// nothing is disturbed.
    pub fn set_object_mesh(&mut self, id: ObjectId, mesh: MeshId) -> bool {
        match self.objects.get_mut(id.0) {
            Some(object) => {
                let changed = object.mesh != mesh;
                object.mesh = mesh;
                if changed {
                    self.bump();
                }
                true
            }
            None => false,
        }
    }

    /// Move a live object, by replacing where it sits (`4.1`).
    ///
    /// `false` if the handle is dead, in which case nothing is disturbed —
    /// [`ObjectStore::set_object_mesh`]'s contract, and for the same reason: an
    /// id that named a removed object must not silently move whatever reused its
    /// slot.
    ///
    /// **The gumball's drag is what this exists for, and the placement it writes
    /// is derived, not authored.** The caller holds the object's transform in
    /// *model* space and narrows it here through
    /// [`RenderPlacement::for_render_mesh`], because a placement stored against
    /// the wrong render origin is wrong by exactly the offset the moment
    /// [`ObjectStore::clear_meshes`] and a re-upload move it. So this is called
    /// again after every origin move, from the same pass that re-points the
    /// meshes, rather than once at the end of a drag.
    ///
    /// Whole-value, like `set_object_display`: there is no "translate by" here,
    /// because two callers accumulating into one matrix is how a widget comes to
    /// drift from the geometry it is measuring against.
    pub fn set_object_placement(&mut self, id: ObjectId, placement: RenderPlacement) -> bool {
        match self.objects.get_mut(id.0) {
            Some(object) => {
                // Re-derived from the same model-space transform against the
                // same origin, this is bit-identical to what is already stored —
                // which is what makes the per-command refresh in `sync_objects`
                // free to a consumer watching
                // [`ObjectStore::object_revision`] (`PERF-1`).
                let changed = object.placement != placement;
                object.placement = placement;
                if changed {
                    self.bump();
                }
                true
            }
            None => false,
        }
    }

    /// Where a live object sits, or `None` if the handle is dead.
    ///
    /// The read half of [`ObjectStore::set_object_placement`]. `4.1`'s overlay
    /// needs it: a wireframe is drawn from the mesh's own vertices and has to be
    /// placed by the same matrix the shaded draw uses, and reading it back from
    /// the one owner is what stops the two from being two records of one fact.
    pub fn object_placement(&self, id: ObjectId) -> Option<RenderPlacement> {
        self.objects.get(id.0).map(|object| object.placement)
    }

    /// Which mesh `id` instances, or `None` if the handle is dead — the
    /// half of the object the grid-pick pairing (`TOOL-226`) needs: the
    /// store records a [`GridPick`] against the [`MeshId`], and an
    /// [`ObjectId`] resolves to it through this.
    pub fn object_mesh(&self, id: ObjectId) -> Option<MeshId> {
        self.objects.get(id.0).map(|object| object.mesh)
    }

    /// Remove one object. Every other handle survives; `id` never resolves
    /// again, not even after its slot is reused.
    ///
    /// The mesh it instanced is deliberately left in place: meshes are shared
    /// between objects by design, so reclaiming one needs a reachability sweep
    /// rather than a removal — the same argument `0.4e` (D26) settled for the
    /// topology, and it has no caller here yet.
    pub fn remove_object(&mut self, id: ObjectId) -> Option<Object> {
        let removed = self.objects.remove(id.0);
        if removed.is_some() {
            self.bump();
        }
        removed
    }

    /// Drop every object *and* every mesh.
    ///
    /// Both, always: clearing objects alone would strand a vertex and an index
    /// buffer per object, which is the leak `GATE` avoided by reaching past the
    /// old `clear_objects` into both fields directly.
    pub fn clear(&mut self) {
        self.bump();
        self.meshes = Arena::new();
        self.pick_bounds = Arena::new();
        self.pick_grids = Arena::new();
        self.objects = Arena::new();
    }

    /// Number of live objects, drawable or not.
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }
}

impl<M: DrawableMesh> ObjectStore<M> {
    /// Whether `object` is live *and* the mesh it instances is still held.
    ///
    /// The caller-facing form of the transient state
    /// [`ObjectStore::clear_meshes`] creates: `false` here is the signal to
    /// re-upload, and it is `false` both for a dead object handle and for a live
    /// object whose mesh went away.
    ///
    /// # This is "has geometry", not "is drawn" (`2.3`)
    ///
    /// **It ignores visibility on purpose, and inverting that would be a real
    /// defect rather than a stricter answer.** Its caller is
    /// [`sync_objects`](crate::geometry::draw::sync_objects) — the pass
    /// `wasm_api/draw.rs`'s `sync_scene` drives — which reads it as *is this
    /// object already set up* and uploads a mesh when it is not: a hidden object
    /// reporting `false` here would be re-tessellated and re-uploaded on every
    /// sync, growing the mesh arena for as long as it stayed hidden. Hiding is
    /// not deleting — the mesh
    /// is **kept**, which is what makes showing again free.
    ///
    /// The question "will a frame draw this" is [`ObjectStore::object_is_drawn`].
    pub fn object_is_drawable(&self, object: ObjectId) -> bool {
        self.draw_mesh(object).is_some()
    }

    /// Whether a frame draws `object`: it is live, its mesh is held and has
    /// something in it, and the document says it is visible (`2.3`).
    ///
    /// **The one predicate a consumer asking "is this on screen" should call.**
    /// It agrees with [`ObjectStore::draw_order`] by construction rather than by
    /// repeating its condition — an overlay producer, a selection filter or a
    /// status readout that answers this question differently is precisely the
    /// divergence between drawing and picking that `2.3` was written to end.
    pub fn object_is_drawn(&self, object: ObjectId) -> bool {
        self.objects
            .get(object.0)
            .is_some_and(|object| object.display.visible())
            && self.object_is_drawable(object)
    }

    /// The mesh a live object would be drawn with, if it has one worth drawing.
    fn draw_mesh(&self, object: ObjectId) -> Option<&M> {
        let object = self.objects.get(object.0)?;
        let mesh = self.meshes.get(object.mesh.0)?;
        (mesh.index_count() > 0).then_some(mesh)
    }

    /// The objects a frame draws, in the order it draws them.
    ///
    /// **One walk, one order, and the position in this FULL walk is the GPU
    /// slot** (`TOOL-466`). The per-object uniform buffer is addressed by
    /// dynamic offset, so the offsets have to be dense in this walk; arena
    /// iteration is *sparse* the moment anything is removed, so an offset
    /// derived from the arena index would leave holes and reserve capacity
    /// for every id ever issued. Enumerating this instead makes the buffer
    /// cost the live object count. Culling filters the *draws*, never the
    /// numbering: a culled object keeps its slot, so the persistent uniform
    /// buffer's cache (whose key has no camera leg) never reads a survivor
    /// through its predecessor's slot.
    ///
    /// Both of `renderer.rs`'s loops — the uniform write and the draw call —
    /// consume this, which is the point: a filter applied to one and not the
    /// other misaligns every dynamic offset after the first skipped object.
    /// `2.3`'s visibility filter **is now the first line of the closure**, which
    /// is the whole point: the uniform write, the draw call, `Scene::raycast` and
    /// [`ObjectStore::bounds`] all consume this walk, so hiding an object removes
    /// it from drawing, picking and camera framing in one edit. Adding the same
    /// test to any of those loops instead would be the defect this paragraph has
    /// warned about since `2.1` — and `2.3` can test it here, which while this
    /// walk lived in a `wasm32`-gated module it could not.
    ///
    /// Order is arena slot order, which `model/store.rs` pins as deterministic,
    /// so two walks of one unchanged store agree.
    pub fn draw_order(&self) -> impl Iterator<Item = (ObjectId, &Object, &M)> {
        self.objects.iter().filter_map(move |(id, object)| {
            if !object.display.visible() {
                return None;
            }
            let mesh = self.meshes.get(object.mesh.0)?;
            (mesh.index_count() > 0).then_some((ObjectId(id), object, mesh))
        })
    }

    /// World-space bounds across every object a frame would draw, or `None` when
    /// nothing would be.
    ///
    /// Returned in f64 because the only consumer is `OrbitCamera::fit_bounds`.
    /// The mesh-local bounds are widened rather than the placement narrowed: a
    /// mesh spans metres, while its placement can sit at the 1e4 m model bound
    /// where f32 rounds to the nearest millimetre.
    ///
    /// Note this is **render**-space, like everything else the renderer sees;
    /// `zoomToFit` widens back through `RenderOrigin::to_model`. It reads
    /// [`ObjectStore::draw_order`] rather than every object so that framing
    /// cannot diverge from drawing — the third consumer `2.3` names, and the
    /// reason zoom-extents frames what can be *seen*: with everything hidden this
    /// is `None`, which `OrbitCamera::fit_bounds` already handles, rather than a
    /// degenerate box at the origin.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        let mut any = false;

        for (_, object, mesh) in self.draw_order() {
            let (lo, hi) = mesh.bounds();
            // Transform all 8 corners: the transform may include rotation.
            for i in 0..8 {
                let corner = Vec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                );
                let world = object
                    .placement
                    .matrix()
                    .transform_point3(corner.as_dvec3());
                min = min.min(world);
                max = max.max(world);
                any = true;
            }
        }

        if any {
            Some((min, max))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    //! `2.1`'s definition-of-done, which for two days ran nowhere.
    //!
    //! These were written in `scene.rs`, which `lib.rs` gates to `wasm32`. The
    //! module's own note claimed `done`'s wasm leg "does type-check them"; it
    //! does not — `cargo check` builds the lib target and skips `#[cfg(test)]`
    //! entirely, so a deliberate type error here passed every gate in the repo.
    //! They run on the host now, and `2.1b` reverified each one by mutation.
    //!
    //! [`StubMesh`] is what the move buys. `2.1` could build no mesh at all,
    //! because `GpuMesh` needs a `wgpu::Device` — so every fixture had a *dead*
    //! mesh handle, nothing was ever drawable, and the tests that care about
    //! `draw_order` had to read the arena instead and said so in a comment. A
    //! two-field stub makes the drawable path reachable, so those assertions now
    //! measure the walk they are named after.

    use super::*;

    /// A mesh that is not on a GPU. Exactly the two questions
    /// [`DrawableMesh`] asks, so the store cannot tell the difference.
    struct StubMesh {
        index_count: u32,
        bounds: (Vec3, Vec3),
    }

    impl StubMesh {
        /// A drawable unit cube at the origin.
        fn unit() -> Self {
            Self {
                index_count: 36,
                bounds: (Vec3::ZERO, Vec3::ONE),
            }
        }

        /// Uploaded, but with nothing in it — the state a mesh built from an
        /// empty `MeshData` is in, which must not be drawn.
        fn empty() -> Self {
            Self {
                index_count: 0,
                bounds: (Vec3::ZERO, Vec3::ZERO),
            }
        }
    }

    impl DrawableMesh for StubMesh {
        fn index_count(&self) -> u32 {
            self.index_count
        }

        fn bounds(&self) -> (Vec3, Vec3) {
            self.bounds
        }
    }

    type Store = ObjectStore<StubMesh>;

    /// A handle to a mesh that was never inserted — what every `2.1` fixture
    /// had to use, and what an object holds mid-rebuild.
    fn dead_mesh() -> MeshId {
        MeshId(EntityId::new(0, 0))
    }

    fn desc() -> ObjectDesc {
        ObjectDesc {
            mesh: dead_mesh(),
            placement: RenderPlacement::IDENTITY,
            color: [1.0; 4],
        }
    }

    fn desc_with(mesh: MeshId) -> ObjectDesc {
        ObjectDesc {
            mesh,
            placement: RenderPlacement::IDENTITY,
            color: [1.0; 4],
        }
    }

    /// The identity in `mesh.wgsl`'s `in.color * object.color.rgb`, and already
    /// linear — so a `2.3` test that fails is failing about visibility or about
    /// the sRGB curve, never about the fallback.
    const WHITE: [f32; 4] = [1.0; 4];

    /// An element the user has hidden and not recoloured.
    fn hidden() -> DisplayState {
        DisplayState {
            visible: false,
            color_override: None,
        }
    }

    /// `2.1`'s first definition-of-done clause: a handle taken before a removal
    /// still names the same object after it. This is the whole of invariant 7 —
    /// under the old `Vec`-index scheme removing `a` silently re-pointed `b`.
    #[test]
    fn removing_one_object_leaves_every_other_handle_alone() {
        let mut scene = Store::new();
        let a = scene.add_object(desc());
        let b = scene.add_object(desc());
        let c = scene.add_object(desc());

        assert!(scene.remove_object(a).is_some());
        assert_eq!(scene.object_count(), 2);
        assert!(scene.objects.get(b.0).is_some());
        assert!(scene.objects.get(c.0).is_some());
    }

    /// The second clause: a handle to a removed object resolves to `None`, and
    /// keeps doing so once its slot has been handed to somebody else.
    #[test]
    fn a_removed_handle_never_resolves_to_its_successor() {
        let mut scene = Store::new();
        let doomed = scene.add_object(desc());
        scene.remove_object(doomed);

        let replacement = scene.add_object(desc());
        assert_eq!(
            replacement.0.index(),
            doomed.0.index(),
            "the slot must have been reused, or this test proves nothing"
        );
        assert_ne!(replacement, doomed);
        assert!(scene.objects.get(doomed.0).is_none());
        assert!(!scene.object_is_drawable(doomed));
        assert!(scene.remove_object(doomed).is_none());
    }

    /// The dynamic offset an object gets is its *position* in `draw_order`, not
    /// its arena index. Removing the first of three must renumber the survivors
    /// to slots 0 and 1 — the mutation this catches is reusing the arena index,
    /// which reads correct and leaves a permanent hole at slot 0.
    ///
    /// **This now asserts on `draw_order` itself.** `2.1` could not: with no
    /// uploadable mesh nothing was ever drawable, so it read the arena directly
    /// and left a comment saying the ordering property was still the subject.
    /// The arena read is kept alongside, because the claim is that the two agree.
    #[test]
    fn draw_slots_are_dense_after_a_removal() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let a = scene.add_object(desc_with(mesh));
        let b = scene.add_object(desc_with(mesh));
        let c = scene.add_object(desc_with(mesh));
        scene.remove_object(a);

        let drawn: Vec<ObjectId> = scene.draw_order().map(|(id, _, _)| id).collect();
        assert_eq!(drawn, vec![b, c], "draw_order must skip the removed slot");
        // The slot is the *position* in that walk, so the survivors take 0 and 1
        // even though b's arena index is 1 and c's is 2.
        assert_eq!(drawn.len(), 2);
        assert!(b.0.index() > 0, "b is not at slot 0 in the arena");

        let order: Vec<ObjectId> = scene.objects.ids().map(ObjectId).collect();
        assert_eq!(order, drawn, "the walk and the arena must not disagree");
    }

    /// An object whose mesh was dropped is not drawable and not in `draw_order`,
    /// which is what makes a frame landing mid-rebuild draw less rather than
    /// dereference a dead handle.
    ///
    /// Extended past `2.1`'s reach: it could only test the *dead handle* arm,
    /// since it had no way to insert a mesh. The `index_count == 0` arm — a mesh
    /// that is present but empty — is the other half of `draw_mesh`'s condition
    /// and was never covered.
    #[test]
    fn an_object_without_an_uploaded_mesh_is_not_drawable() {
        let mut scene = Store::new();
        let object = scene.add_object(desc());
        assert_eq!(scene.object_count(), 1);
        assert!(!scene.object_is_drawable(object));
        assert_eq!(scene.draw_order().count(), 0);
        assert!(scene.bounds().is_none());

        // Present but empty: live handle, live mesh, nothing to draw.
        let empty = scene.insert_mesh(StubMesh::empty());
        let hollow = scene.add_object(desc_with(empty));
        assert!(!scene.object_is_drawable(hollow));
        assert_eq!(scene.draw_order().count(), 0);

        // And a real one is drawable, so this is about the mesh and not a
        // blanket refusal.
        let mesh = scene.insert_mesh(StubMesh::unit());
        let drawable = scene.add_object(desc_with(mesh));
        assert!(scene.object_is_drawable(drawable));
        assert_eq!(scene.draw_order().count(), 1);
        assert!(scene.bounds().is_some());
    }

    /// `clear_meshes` must not touch object identity: that is the property that
    /// makes an id handed to JavaScript survive a render-origin rebuild by
    /// construction rather than by `sync_scene` happening to rebuild in order.
    #[test]
    fn clearing_meshes_keeps_object_handles_alive() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let object = scene.add_object(desc_with(mesh));
        assert!(scene.object_is_drawable(object));

        scene.clear_meshes();
        assert_eq!(scene.object_count(), 1);
        assert!(scene.objects.get(object.0).is_some());
        // The handle lives, the mesh does not, so the object is undrawable
        // rather than gone — the transient state a rebuild passes through.
        assert!(!scene.object_is_drawable(object));

        scene.clear();
        assert_eq!(scene.object_count(), 0);
        assert!(scene.objects.get(object.0).is_none());
    }

    /// The parts a handle crosses to JavaScript as are **total and injective**:
    /// every handle an arena can issue has them, and two distinct handles never
    /// share both.
    ///
    /// This replaces `2.1`'s `the_packed_handle_is_exact_or_absent`, which
    /// asserted the opposite property — that the encoding refused rather than
    /// rounded outside the range it accepted. `2.1a` deleted that cap instead of
    /// raising it, so the thing to pin is now the absence of an excluded range.
    #[test]
    fn the_handle_parts_are_total_and_injective() {
        // The extremes of both fields, including the generation that used to be
        // the first refused one (2^21) and the largest either field can hold.
        // Under the packing these were `None`; there is no `None` any more.
        for (index, generation) in [
            (0, 0),
            (0, 1 << 21),
            (u32::MAX, 1 << 21),
            (u32::MAX, u32::MAX),
        ] {
            let id = ObjectId(EntityId::new(index, generation));
            assert_eq!(id.index(), index);
            assert_eq!(id.generation(), generation);
        }

        // Distinct handles that share an index, and handles that share a
        // generation, must differ in the pair — which is what the two
        // accessors' *caller* keys on.
        let parts = |id: ObjectId| (id.index(), id.generation());
        let a = ObjectId(EntityId::new(7, 1));
        let b = ObjectId(EntityId::new(7, 2));
        let c = ObjectId(EntityId::new(8, 1));
        assert_ne!(parts(a), parts(b));
        assert_ne!(parts(a), parts(c));

        // Each field crosses as a JavaScript `number`, which is an f64: 32 bits
        // is exact there, and 64 was not. This is the arithmetic that made the
        // cap necessary and makes the pair total.
        assert_eq!(f64::from(u32::MAX) as u32, u32::MAX);
    }

    /// The offset goes in one direction and `RenderPlacement` is where that is
    /// written down. A model point at the origin lands at `-offset` in render
    /// space, matching `RenderOrigin::to_render`.
    #[test]
    fn a_model_placement_narrows_by_exactly_the_offset() {
        let origin = RenderOrigin::for_bounds(
            DVec3::new(9_000.0, 9_000.0, 0.0),
            DVec3::new(9_010.0, 9_010.0, 3.0),
        )
        .expect("finite bounds");
        let placement = RenderPlacement::from_model(origin, DMat4::IDENTITY);
        let rendered = placement.matrix().transform_point3(DVec3::ZERO);
        assert_eq!(rendered, origin.to_render(DVec3::ZERO));
        assert_eq!(
            RenderPlacement::from_model(RenderOrigin::ZERO, DMat4::IDENTITY),
            RenderPlacement::IDENTITY
        );
    }

    /// The offset is added back before a model transform and taken off after it,
    /// so a mesh that already carries the offset lands where the model says
    /// (`4.1`).
    ///
    /// This is the assertion that separates the two constructors: at a non-zero
    /// render origin `from_model` would put the same point one whole offset out,
    /// and at `RenderOrigin::ZERO` the two agree — which is why the mistake is
    /// invisible until a document moves away from the world origin.
    #[test]
    fn a_transform_on_an_offset_mesh_lands_where_the_model_says() {
        let origin = RenderOrigin::for_bounds(
            DVec3::new(9_000.0, 9_000.0, 0.0),
            DVec3::new(9_010.0, 9_010.0, 3.0),
        )
        .expect("finite bounds");
        // A rigid move: 2 m along X and a quarter turn about Z, about the model
        // origin — the shape of transform a gumball drag produces.
        let transform = DMat4::from_translation(DVec3::new(2.0, 0.0, 0.0))
            * DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2);
        let placement = RenderPlacement::for_render_mesh(origin, transform);

        for model in [
            DVec3::new(9_000.0, 9_000.0, 0.0),
            DVec3::new(9_005.0, 9_010.0, 3.0),
            DVec3::ZERO,
        ] {
            // What the vertex buffer holds for that model point, then what the
            // placed draw makes of it.
            let vertex = origin.to_render(model);
            let drawn = placement.matrix().transform_point3(vertex);
            let expected = origin.to_render(transform.transform_point3(model));
            assert!(
                (drawn - expected).length() < 1e-9,
                "{model} drew at {drawn}, expected {expected}"
            );
            // And the wrong constructor really is wrong, by the whole offset.
            let mistaken = RenderPlacement::from_model(origin, transform)
                .matrix()
                .transform_point3(vertex);
            assert!((mistaken - expected).length() > 1.0);
        }

        // At a zero origin it degenerates to the transform itself, which is the
        // reason the two constructors cannot be told apart by a test that never
        // moves the origin.
        assert_eq!(
            RenderPlacement::for_render_mesh(RenderOrigin::ZERO, DMat4::IDENTITY),
            RenderPlacement::IDENTITY
        );
    }

    /// Moving an object replaces where it sits and disturbs nothing else, and a
    /// dead handle moves nothing at all (`4.1`).
    #[test]
    fn a_placement_can_be_replaced_and_a_dead_handle_moves_nothing() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let moved = scene.add_object(desc_with(mesh));
        let still = scene.add_object(desc_with(mesh));

        let placement = RenderPlacement::for_render_mesh(
            RenderOrigin::ZERO,
            DMat4::from_translation(DVec3::new(5.0, 0.0, 0.0)),
        );
        assert!(scene.set_object_placement(moved, placement));
        assert_eq!(scene.object_placement(moved), Some(placement));
        // The neighbour is untouched: one object moving is one object moving.
        assert_eq!(
            scene.object_placement(still),
            Some(RenderPlacement::IDENTITY)
        );
        // And the drawn box follows it, which is what makes the move visible to
        // framing and picking as well as to the shaded draw.
        let (min, max) = scene.bounds().expect("two drawable objects");
        assert_eq!(min, DVec3::ZERO);
        assert_eq!(max, DVec3::new(6.0, 1.0, 1.0));

        let doomed = scene.add_object(desc_with(mesh));
        scene.remove_object(doomed);
        assert!(!scene.set_object_placement(doomed, RenderPlacement::IDENTITY));
        assert_eq!(scene.object_placement(doomed), None);
        // A reused slot is not the same object, so it must not be moved by the
        // handle that used to name it.
        let heir = scene.add_object(desc_with(mesh));
        assert_eq!(heir.index(), doomed.index());
        assert!(!scene.set_object_placement(doomed, placement));
        assert_eq!(
            scene.object_placement(heir),
            Some(RenderPlacement::IDENTITY)
        );
    }

    /// `bounds` is in render space and reads the *drawn* set, so a placement
    /// moves it and an undrawable object contributes nothing.
    ///
    /// New with `2.1b`: `bounds` had no test at all, because with nothing ever
    /// drawable in `2.1`'s fixtures the only reachable assertion was `is_none`.
    #[test]
    fn bounds_cover_the_drawn_objects_and_follow_the_placement() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        scene.add_object(desc_with(mesh));

        let (min, max) = scene.bounds().expect("one drawable object");
        assert_eq!(min, DVec3::ZERO);
        assert_eq!(max, DVec3::ONE);

        // A second object, translated, must widen the box by exactly its offset.
        scene.add_object(ObjectDesc {
            mesh,
            placement: RenderPlacement(DMat4::from_translation(DVec3::new(5.0, 0.0, 0.0))),
            color: [1.0; 4],
        });
        let (min, max) = scene.bounds().expect("two drawable objects");
        assert_eq!(min, DVec3::ZERO);
        assert_eq!(max, DVec3::new(6.0, 1.0, 1.0));
    }

    // ---- `2.3`: visibility -------------------------------------------------

    /// Hide an object and it leaves drawing, picking and camera framing at once,
    /// because all three read [`ObjectStore::draw_order`] and the filter is
    /// inside it.
    ///
    /// **The picking half is proven by composition rather than restated here.**
    /// `Scene::raycast` is `pick::raycast(ray, draw_order().map(..), tol)` — one
    /// expression, copied verbatim into `pick.rs`'s `store_raycast` so the wasm
    /// gate cannot hide a divergence. This test pins that a hidden object is not
    /// in what that map is fed; `pick.rs`'s
    /// `an_object_that_is_not_drawable_is_not_pickable` pins that an empty feed
    /// answers `None`. Together: a hidden object is not pickable.
    #[test]
    fn a_hidden_object_is_not_drawn_not_picked_and_not_framed() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let object = scene.add_object(desc_with(mesh));
        assert!(scene.object_is_drawn(object), "a new object is shown");
        assert_eq!(scene.draw_order().count(), 1);
        assert!(scene.bounds().is_some());

        assert!(scene.set_object_display(object, DisplayMirror::from_element(hidden(), WHITE)));

        assert!(!scene.object_is_drawn(object));
        assert_eq!(scene.draw_order().count(), 0, "still drawn");
        // Exactly what `Scene::raycast` maps over. Empty means nothing to hit.
        let raycast_feed: Vec<(ObjectId, RenderPlacement)> = scene
            .draw_order()
            .map(|(id, object, _)| (id, object.placement))
            .collect();
        assert!(
            raycast_feed.is_empty(),
            "the raycast feed still contains it: {raycast_feed:?}"
        );
        assert!(
            scene.bounds().is_none(),
            "zoom-extents must frame what can be seen, not a hidden object"
        );

        // Hiding is not deleting: the handle resolves, the count is unchanged,
        // and showing restores the object rather than re-adding it.
        assert_eq!(scene.object_count(), 1);
        assert!(scene.set_object_display(object, DisplayMirror::shown(WHITE)));
        assert!(scene.object_is_drawn(object));
        assert_eq!(
            scene.draw_order().map(|(id, _, _)| id).collect::<Vec<_>>(),
            vec![object]
        );
        assert!(scene.bounds().is_some());
    }

    /// Hiding the **middle** object renumbers the survivors, and that is the
    /// defect the single walk exists to prevent.
    ///
    /// The dynamic uniform offset is the *position* in `draw_order`, and
    /// `renderer.rs` enumerates that same walk twice — once to write the uniform,
    /// once to draw. A filter applied to one loop and not the other would leave
    /// the third object drawing the second object's transform and colour. Here
    /// the survivors take slots 0 and 1 with no hole where `b` was.
    #[test]
    fn hiding_the_middle_object_keeps_the_draw_slots_dense() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let a = scene.add_object(desc_with(mesh));
        let b = scene.add_object(desc_with(mesh));
        let c = scene.add_object(desc_with(mesh));

        scene.set_object_display(b, DisplayMirror::from_element(hidden(), WHITE));

        let drawn: Vec<ObjectId> = scene.draw_order().map(|(id, _, _)| id).collect();
        assert_eq!(drawn, vec![a, c], "the walk must skip the hidden object");
        // The slot is the position in the walk, so `c` moves from 2 to 1 while
        // its arena index stays 2 — the two must not be confused.
        assert_eq!(drawn.iter().position(|id| *id == c), Some(1));
        assert_eq!(c.index(), 2, "c's arena index did not move");

        // And the two enumerations `renderer.rs` runs agree, which is the
        // property that a per-loop filter would break.
        let uniforms: Vec<(usize, ObjectId)> = scene
            .draw_order()
            .enumerate()
            .map(|(position, (id, _, _))| (position, id))
            .collect();
        let draws: Vec<(usize, ObjectId)> = scene
            .draw_order()
            .enumerate()
            .map(|(position, (id, _, _))| (position, id))
            .collect();
        assert_eq!(uniforms, draws);
    }

    /// With everything hidden there is nothing to frame, and `bounds` says so
    /// rather than returning a degenerate box at the origin.
    #[test]
    fn framing_a_fully_hidden_scene_has_no_answer() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let objects: Vec<ObjectId> = (0..3).map(|_| scene.add_object(desc_with(mesh))).collect();
        assert!(scene.bounds().is_some());

        for object in &objects {
            scene.set_object_display(*object, DisplayMirror::from_element(hidden(), WHITE));
        }
        assert!(scene.bounds().is_none());
        assert_eq!(scene.draw_order().count(), 0);
        assert_eq!(scene.object_count(), 3, "framing nothing is not deleting");
    }

    /// **Hidden keeps its mesh**, which is what makes showing again free — and
    /// what stops `sync_scene` from re-uploading one every frame.
    ///
    /// `object_is_drawable` answers *has geometry*, not *is drawn*. Its caller
    /// reads it as "already set up"; if hiding made it `false` the object would
    /// be re-tessellated and re-uploaded on every sync, growing the mesh arena
    /// for as long as it stayed hidden. This pins the distinction between the two
    /// predicates in both directions.
    #[test]
    fn hiding_keeps_the_mesh_so_showing_again_is_free() {
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let object = scene.add_object(desc_with(mesh));

        scene.set_object_display(object, DisplayMirror::from_element(hidden(), WHITE));
        assert!(
            scene.object_is_drawable(object),
            "the mesh must be retained while hidden"
        );
        assert!(!scene.object_is_drawn(object));

        // The other direction: no mesh means neither, whatever the flag says.
        scene.clear_meshes();
        assert!(!scene.object_is_drawable(object));
        assert!(!scene.object_is_drawn(object));
        scene.set_object_display(object, DisplayMirror::shown(WHITE));
        assert!(
            !scene.object_is_drawn(object),
            "visible but nothing to draw"
        );

        // A dead handle refuses the refresh instead of resurrecting anything.
        scene.remove_object(object);
        assert!(!scene.set_object_display(object, DisplayMirror::shown(WHITE)));
        assert!(!scene.object_is_drawn(object));
    }

    /// One call learns **every** channel. A refresh that picked up visibility and
    /// left the colour behind would be a second reader of one document fact,
    /// which is the divergence `2.3` exists to end (`F0a`'s open question).
    #[test]
    fn the_mirror_learns_both_channels_in_one_call() {
        let state = DisplayState {
            visible: false,
            color_override: Some([255, 255, 255, 128]),
        };
        let mirror = DisplayMirror::from_element(state, WHITE);
        assert!(!mirror.visible());
        assert_eq!(mirror.color(), [1.0, 1.0, 1.0, 128.0 / 255.0]);

        // No override resolves to the caller's default, and `None` is therefore
        // not a stored colour: the default is the consumer's to choose (D51).
        let grey = [0.25, 0.25, 0.25, 1.0];
        let plain = DisplayMirror::from_element(
            DisplayState {
                visible: true,
                color_override: None,
            },
            grey,
        );
        assert!(plain.visible());
        assert_eq!(plain.color(), grey);

        // The store takes the whole value, so the two channels land together.
        let mut scene = Store::new();
        let mesh = scene.insert_mesh(StubMesh::unit());
        let object = scene.add_object(desc_with(mesh));
        scene.set_object_display(object, mirror);
        let stored = scene.objects.get(object.0).expect("live").display;
        assert_eq!(stored, mirror);
    }

    /// The bytes are **sRGB** (D51) and the shader wants **linear**, so the
    /// mirror converts. A naive `/ 255.0` would darken every colour a user picked
    /// — the mutation this catches, and one no assertion on `visible` could.
    #[test]
    fn an_element_colour_reaches_the_gpu_linear_not_encoded() {
        let linear = |bytes: [u8; 4]| {
            DisplayMirror::from_element(
                DisplayState {
                    visible: true,
                    color_override: Some(bytes),
                },
                WHITE,
            )
            .color()
        };

        // The two fixed points are exact in both encodings, so they pin the
        // endpoints without pinning the curve.
        assert_eq!(linear([0, 0, 0, 255]), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(linear([255, 255, 255, 255]), [1.0, 1.0, 1.0, 1.0]);

        // Mid-grey is where the two disagree: sRGB 128 is ~0.216 of the light,
        // not 0.502. That gap is the whole reason this conversion exists.
        let mid = linear([128, 128, 128, 255])[0];
        assert!((mid - 0.215_86).abs() < 1e-4, "{mid}");
        assert!(
            (mid - 128.0 / 255.0).abs() > 0.25,
            "the naive division would pass this test"
        );

        // Below the knee the transfer function is linear, not a power: at byte 1
        // the two differ by a factor of ~12.9.
        let toe = linear([1, 1, 1, 255])[0];
        assert!((toe - (1.0 / 255.0) / 12.92).abs() < 1e-9, "{toe}");

        // Alpha is coverage, not light, so it is stored linear and stays linear —
        // it must NOT go through the curve.
        for alpha in [0u8, 1, 128, 254, 255] {
            assert_eq!(linear([0, 0, 0, alpha])[3], f32::from(alpha) / 255.0);
        }

        // Channels do not permute or bleed.
        assert_eq!(linear([255, 0, 0, 0]), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(linear([0, 255, 0, 0]), [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(linear([0, 0, 255, 0]), [0.0, 0.0, 1.0, 0.0]);
    }
}
