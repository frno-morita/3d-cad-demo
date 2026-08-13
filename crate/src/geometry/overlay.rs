//! What a frame's derived work was built from, so an idle frame can skip it
//! (`PERF-1`).
//!
//! Three per-frame costs used to run whether or not anything had changed: the
//! overlay rebuild (`wasm_api/draw.rs#rebuild_overlay`, an
//! [`edges`](super::MeshData::edges) pass and a sort **per drawn solid, per
//! frame**), the upload of the lines it produced, and the per-object uniform
//! write in `renderer.rs`. Each of them is now guarded by a *key*: a small value
//! that says what the work was made from, compared against the key of the frame
//! about to run.
//!
//! # This caches provenance, never output
//!
//! Nothing here holds lines, meshes, placements or any other copy of geometry.
//! [`FrameCache`] holds one key; the pixels stay where they were — in the
//! renderer's own [`OverlayLines`](super::OverlayLines) and GPU buffers, which
//! is state that already existed and already survived the frame. That is the
//! rule `rebuild_overlay` states for itself and this row does not weaken: **the
//! key decides *whether* to rebuild, never *what* the rebuild composes.** A
//! producer added later needs a line in the key and no line here.
//!
//! # What makes a key sound
//!
//! A key must move whenever *anything a producer reads* moves. Three mechanisms
//! carry that, in descending order of preference:
//!
//! 1. **A revision stamp on the owner of the data** — O(1), exact, and
//!    impossible for a caller to forget because the owning type bumps it
//!    itself:
//!    [`Topology::topology_revision`](crate::kernel::topo::Topology::topology_revision)
//!    for every line derived from geometry,
//!    [`ObjectStore::object_revision`](super::objects::ObjectStore::object_revision)
//!    for placements, visibility, colour and which objects exist, and — since
//!    `PERF-2` —
//!    [`Document::document_revision`](crate::model::Document::document_revision)
//!    for the drawn curves.
//! 2. **The value itself**, when it is a scalar the frame already has: the
//!    render origin, the wireframe toggle, the viewport, the device pixel ratio.
//! 3. **A [`Digest`] of the bytes**, when neither is available. What is left of
//!    it is the small *session* values — the selection, the camera, the pointer,
//!    the CPlane — which are cheaper to fold in than to store beside the key,
//!    and each of which is a handful of words rather than a walk over the model.
//!
//! **The digest is the weak leg, and `PERF-2` is what made it small.** Until
//! then it also carried the document's drawn curves, at O(their points) per
//! *idle* frame — 10.7 µs at 50 ten-point curves against a 30 ns stamps-only
//! floor, measured by `geometry::draw`'s `what_an_idle_frame_costs`. That leg is
//! now case 1, in a field of its own: a collision in `digest` cannot mask an
//! edit to the document any more than it can mask one to the geometry, because
//! neither is behind it. What remains in the digest is bounded by the session's
//! own scalars, so an idle frame's key no longer grows with the model at all.
//!
//! # The invariant the model half rests on
//!
//! [`Frame::outline`](super::draw::Frame::outline) reads
//! [`DocumentSolid::transform`](super::draw::DocumentSolid) — model state the
//! `ObjectStore` does not own — and it is covered by case 1 above only because
//! that field has exactly one writer, `App::move_object`, which writes the
//! derived [`RenderPlacement`](super::objects::RenderPlacement) into the store
//! in the same statement, and because `sync_objects` re-derives the two
//! together. A future writer that moved an entry without placing its object
//! would leave a stale outline on screen. That is why `DocumentSolid::transform`
//! says so at its definition, where a writer reads.

use glam::DVec3;

use crate::kernel::tess::RenderOrigin;
use crate::model::DrawnCurveId;

use super::objects::ObjectId;

/// One remembered key: what the work now sitting in a buffer was made from.
///
/// Generic because the same three-line dance guards three different costs, and
/// the differences are all in the key: the overlay's producers, the overlay's
/// upload and the per-object uniform writes each hold their own cache over their
/// own key type. Writing it once is also what keeps the *rule* in one place —
/// `needs_work` is the only place that decides, and [`FrameCache::invalidate`]
/// is the escape hatch for the one thing a key cannot see (a GPU buffer being
/// recreated under the same data).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameCache<K> {
    /// `None` means "nothing has been produced yet", which is not the same as
    /// "produced from a key that happens to differ" only in that it cannot be
    /// compared — both answer `true` below.
    current: Option<K>,
}

impl<K: Copy + PartialEq> FrameCache<K> {
    /// An empty cache: the first frame always works.
    pub const fn new() -> Self {
        Self { current: None }
    }

    /// Whether the work must run for `key`.
    pub fn needs_work(&self, key: &K) -> bool {
        self.current.as_ref() != Some(key)
    }

    /// Record that the work just ran, and what it was made from.
    pub fn done(&mut self, key: K) {
        self.current = Some(key);
    }

    /// The key the held work was made from, if any.
    pub const fn current(&self) -> Option<K> {
        self.current
    }

    /// Forget everything, so the next frame works whatever its key says.
    ///
    /// For the case no key can express: the *destination* changed rather than
    /// the input — a GPU buffer reallocated by a capacity growth holds no data
    /// at all, however unchanged the thing that would have been written to it.
    pub fn invalidate(&mut self) {
        self.current = None;
    }
}

/// What either half of the split overlay was built from, folded into one
/// comparable value (`PERF-1`, halved by `PERF-4`).
///
/// The three stamps are exact and O(1); `digest` carries what neither a stamp
/// nor a scalar can (see the module header). Kept as separate fields rather than
/// one digest so that the strong legs stay strong: a collision in `digest`
/// cannot mask a geometry edit or a curve edit, because each of those moved a
/// stamp in a field of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayKey {
    topology_revision: u64,
    object_revision: u64,
    /// `PERF-2`: what the drawn curves used to be digested point by point.
    document_revision: u64,
    digest: u64,
}

impl OverlayKey {
    /// Assemble the key from the three stamps and a digest the caller has folded
    /// every remaining producer input into.
    ///
    /// The caller does the folding because the inputs are split across the
    /// boundary: [`digest_selection`] below is the model half, and the pointer,
    /// camera and widget state is `wasm_api/draw.rs`'s, which is the same line
    /// the producers themselves are split along.
    pub const fn new(
        topology_revision: u64,
        object_revision: u64,
        document_revision: u64,
        digest: Digest,
    ) -> Self {
        Self {
            topology_revision,
            object_revision,
            document_revision,
            digest: digest.finish(),
        }
    }
}

/// What the per-object uniform block was last written from (`PERF-1`).
///
/// `renderer.rs` rewrites every object's transform and colour every frame, and
/// every one of those values is derived from an [`ObjectStore`](super::objects::ObjectStore)
/// the stamp already watches. The render origin rides along because the ground
/// slot is derived from it directly rather than from any object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniformKey {
    object_revision: u64,
    origin: RenderOrigin,
}

impl UniformKey {
    /// The key for a frame drawing `objects` against `origin`.
    pub const fn new(object_revision: u64, origin: RenderOrigin) -> Self {
        Self {
            object_revision,
            origin,
        }
    }
}

/// FNV-1a over 64-bit words: a fold of every byte handed to it into one number.
///
/// **A change detector, not a hash table's hash and not a checksum of record.**
/// It exists so an input with no revision stamp can still be compared in
/// constant space; the only property asked of it is that two different inputs
/// almost never agree. FNV-1a is chosen for being short enough to read in one
/// screen and having no dependency — a `Hasher` from `std` would do as well, but
/// `DefaultHasher`'s output is explicitly not stable across releases, and a key
/// that changed meaning on a toolchain upgrade would silently rebuild every
/// frame (or, worse, not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Digest(u64);

impl Default for Digest {
    fn default() -> Self {
        Self::new()
    }
}

impl Digest {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    /// An empty digest.
    pub const fn new() -> Self {
        Self(Self::OFFSET)
    }

    /// Fold in one 64-bit word, byte by byte.
    pub fn u64(&mut self, value: u64) {
        let mut hash = self.0;
        let mut byte = 0;
        while byte < 8 {
            hash ^= (value >> (byte * 8)) & 0xff;
            hash = hash.wrapping_mul(Self::PRIME);
            byte += 1;
        }
        self.0 = hash;
    }

    /// Fold in a float **by its bits**, which is what a change detector wants:
    /// `NaN != NaN` under [`PartialEq`] while two identical `NaN`s are the same
    /// input, and `0.0 == -0.0` under `PartialEq` while the two draw the same
    /// picture. Bits get both cases right for this use — a producer fed the same
    /// bits draws the same lines — where a float comparison gets one of them
    /// wrong in each direction.
    pub fn f64(&mut self, value: f64) {
        self.u64(value.to_bits());
    }

    /// Fold in a point or a direction.
    pub fn vec3(&mut self, value: DVec3) {
        self.f64(value.x);
        self.f64(value.y);
        self.f64(value.z);
    }

    /// Fold in a flag. Distinguishable from an integer 0/1 only by position,
    /// which is all a key needs: two keys differ in the same field or they do
    /// not.
    pub fn bool(&mut self, value: bool) {
        self.u64(u64::from(value));
    }

    /// Fold in an optional point, `None` included — a rubber band that
    /// disappears is a change like any other.
    pub fn opt_vec3(&mut self, value: Option<DVec3>) {
        match value {
            Some(point) => {
                self.bool(true);
                self.vec3(point);
            }
            None => self.bool(false),
        }
    }

    /// The number.
    pub const fn finish(self) -> u64 {
        self.0
    }
}

/// Fold the selection into `digest`: both halves, in the order the producers
/// walk them.
///
/// Selection is the one input that changes what an *unchanged* model draws — a
/// selected solid's edges move from [`Frame::wireframe`](super::draw::Frame::wireframe)
/// to [`Frame::selection`](super::draw::Frame::selection) and change colour — so
/// it belongs in the key even though nothing about the document moved.
///
/// The two id spaces are folded with a marker between them, so selecting object
/// *n* is not the same key as selecting curve *n*.
pub fn digest_selection(digest: &mut Digest, objects: &[ObjectId], curves: &[DrawnCurveId]) {
    digest.u64(objects.len() as u64);
    for id in objects {
        digest.u64(entity_word(id.index(), id.generation()));
    }
    digest.u64(curves.len() as u64);
    for id in curves {
        digest.u64(entity_word(id.entity().index(), id.entity().generation()));
    }
}

/// One `(index, generation)` handle as a single word.
///
/// Both halves, never just the index: a generational id exists precisely so a
/// handle across a deletion is not the new occupant (invariant 7), and a digest
/// that dropped the generation would call them the same input.
const fn entity_word(index: u32, generation: u32) -> u64 {
    ((index as u64) << 32) | generation as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::objects::{ObjectDesc, ObjectStore, RenderPlacement};
    use crate::model::{Document, DrawnCurve};

    fn document_with_a_line(from: DVec3, to: DVec3) -> (Document, DrawnCurveId) {
        let mut document = Document::new();
        let tol = *document.tolerance();
        let curve = DrawnCurve::polyline(vec![from, to], &tol).expect("two distinct points");
        let id = document.add_curve(curve);
        (document, id)
    }

    /// Ids come from the arenas that issue them — there is no constructor for a
    /// handle, which is invariant 7 working as intended.
    fn store_with_objects(count: usize) -> (ObjectStore<()>, Vec<ObjectId>) {
        let mut store: ObjectStore<()> = ObjectStore::new();
        let mesh = store.insert_mesh(());
        let ids = (0..count)
            .map(|_| {
                store.add_object(ObjectDesc {
                    mesh,
                    placement: RenderPlacement::IDENTITY,
                    color: [1.0; 4],
                })
            })
            .collect();
        (store, ids)
    }

    /// The cache's whole contract, and the only behaviour every guarded cost
    /// shares: work once per distinct key, and never trust a buffer that was
    /// thrown away.
    #[test]
    fn a_cache_works_once_per_key_and_forgets_on_demand() {
        let mut cache: FrameCache<u32> = FrameCache::new();
        assert!(cache.needs_work(&1), "nothing has been produced yet");

        cache.done(1);
        assert!(!cache.needs_work(&1));
        assert!(cache.needs_work(&2));
        assert_eq!(cache.current(), Some(1));

        cache.done(2);
        assert!(
            cache.needs_work(&1),
            "the key is the current one, not a set"
        );

        cache.invalidate();
        assert!(
            cache.needs_work(&2),
            "a reallocated buffer holds nothing, whatever the key says"
        );
        assert_eq!(cache.current(), None);
    }

    /// Each leg of the key is compared, so a change in any one of them rebuilds.
    /// Written as four separate mutations because the failure this prevents is
    /// a field silently dropped from the comparison — which a single-field test
    /// would pass.
    #[test]
    fn every_leg_of_the_overlay_key_is_compared() {
        let base = OverlayKey::new(7, 11, 13, Digest::new());
        assert_eq!(base, OverlayKey::new(7, 11, 13, Digest::new()));

        assert_ne!(base, OverlayKey::new(8, 11, 13, Digest::new()), "topology");
        assert_ne!(base, OverlayKey::new(7, 12, 13, Digest::new()), "objects");
        assert_ne!(base, OverlayKey::new(7, 11, 14, Digest::new()), "document");

        let mut digest = Digest::new();
        digest.bool(true);
        assert_ne!(base, OverlayKey::new(7, 11, 13, digest), "digest");
    }

    /// The document leg is what `PERF-2` replaced a walk over every drawn
    /// curve's points with, so the property that walk had must still hold: an
    /// edit to the curves moves the key, and an idle frame's does not. Asserted
    /// through [`Document`] itself, because the stamp is the document's — the
    /// key merely carries it.
    #[test]
    fn the_document_leg_moves_for_a_curve_edit_and_holds_still_for_an_idle_frame() {
        let (mut document, id) = document_with_a_line(DVec3::ZERO, DVec3::X);
        let key = |document: &Document| {
            OverlayKey::new(3, 5, document.document_revision(), Digest::new())
        };

        let idle = key(&document);
        assert_eq!(idle, key(&document), "an idle frame must skip");

        // The case that rules out every cheaper stand-in: `curve_mut` moves the
        // points **in place**, leaving the count, the ids and the arena alone.
        let tol = *document.tolerance();
        document
            .curve_mut(id)
            .expect("live")
            .transform(glam::DAffine3::from_translation(DVec3::Z), &tol)
            .expect("a translation is not degenerate");
        assert_ne!(idle, key(&document), "a moved curve draws elsewhere");

        let moved = key(&document);
        let _ = document.add_curve(
            DrawnCurve::polyline(vec![DVec3::Y, DVec3::Z], document.tolerance()).expect("distinct"),
        );
        assert_ne!(moved, key(&document), "an added curve draws lines");
    }

    /// The uniform key is the pair the per-object write is a function of. The
    /// origin is not redundant: the ground slot is derived from it and from
    /// nothing in the store, so an origin move with an unchanged store must
    /// still rewrite.
    #[test]
    fn the_uniform_key_watches_the_store_and_the_origin() {
        let here = RenderOrigin::new(DVec3::ZERO).expect("finite");
        let there = RenderOrigin::new(DVec3::new(1024.0, 0.0, 0.0)).expect("finite");

        assert_eq!(UniformKey::new(3, here), UniformKey::new(3, here));
        assert_ne!(UniformKey::new(3, here), UniformKey::new(4, here));
        assert_ne!(UniformKey::new(3, here), UniformKey::new(3, there));
    }

    /// A digest folds *position* as well as value: the same numbers written in a
    /// different order are a different input, which is what makes one digest
    /// able to carry a whole heterogeneous list of producer inputs.
    #[test]
    fn a_digest_separates_order_and_value() {
        let of = |write: &dyn Fn(&mut Digest)| {
            let mut digest = Digest::new();
            write(&mut digest);
            digest.finish()
        };

        assert_eq!(of(&|d| d.u64(5)), of(&|d| d.u64(5)), "same input, same key");
        assert_ne!(of(&|d| d.u64(5)), of(&|d| d.u64(6)));
        assert_ne!(
            of(&|d| {
                d.u64(1);
                d.u64(2)
            }),
            of(&|d| {
                d.u64(2);
                d.u64(1)
            }),
            "order is part of the input"
        );
        assert_ne!(
            of(&|d| d.opt_vec3(None)),
            of(&|d| d.opt_vec3(Some(DVec3::ZERO))),
            "a rubber band that appears is a change, even from the origin"
        );
        assert_ne!(
            of(&|d| d.f64(0.0)),
            of(&|d| d.f64(-0.0)),
            "bits, not float equality: the two are different words"
        );
    }

    /// Selection changes what an unchanged model draws — colour and which
    /// producer owns the edges — so it is a key input in its own right, and the
    /// two id spaces must not alias.
    #[test]
    fn the_selection_is_part_of_the_key_and_its_two_id_spaces_do_not_alias() {
        let (mut store, objects) = store_with_objects(1);
        let object = objects[0];
        let (_, curve) = document_with_a_line(DVec3::ZERO, DVec3::X);

        let of = |objects: &[ObjectId], curves: &[DrawnCurveId]| {
            let mut digest = Digest::new();
            digest_selection(&mut digest, objects, curves);
            digest.finish()
        };

        assert_eq!(of(&[], &[]), of(&[], &[]));
        assert_ne!(of(&[], &[]), of(&[object], &[]), "selecting is a change");
        assert_ne!(
            of(&[object], &[]),
            of(&[], &[curve]),
            "the first object and the first curve are different selections"
        );

        // The slot comes back with a new generation, which is the whole of what
        // makes a handle held across a deletion safe (invariant 7).
        assert!(store.remove_object(object).is_some());
        let mesh = store.insert_mesh(());
        let reused = store.add_object(ObjectDesc {
            mesh,
            placement: RenderPlacement::IDENTITY,
            color: [1.0; 4],
        });
        assert_eq!(reused.index(), object.index(), "the same arena slot");
        assert_ne!(
            of(&[object], &[]),
            of(&[reused], &[]),
            "a reused slot is a different object"
        );
    }

    /// The tolerance a digest of floats needs stated: it has none. Two points a
    /// nanometre apart are different inputs and rebuild, which is the correct
    /// direction to be wrong in — invariant 4's "tolerant comparison is not
    /// transitive" is exactly why a *key* must not be tolerant, or two frames
    /// could each match their neighbour while drifting arbitrarily far apart.
    #[test]
    fn the_digest_is_exact_and_not_tolerant() {
        let of = |point: DVec3| {
            let mut digest = Digest::new();
            digest.vec3(point);
            digest.finish()
        };

        assert_ne!(of(DVec3::X), of(DVec3::X + DVec3::X * 1e-15));
    }

    /// The stamps are the strong legs, and this is what they buy: the store's
    /// number moves for every change a frame would show, and holds still for a
    /// write that changed nothing — which is the case `sync_objects` produces
    /// after every command, over every object in the document.
    #[test]
    fn the_object_stamp_moves_for_a_change_and_not_for_a_rewrite() {
        let (mut store, objects) = store_with_objects(2);
        let object = objects[0];
        let settled = store.object_revision();

        assert!(store.set_object_placement(object, RenderPlacement::IDENTITY));
        assert_eq!(
            store.object_revision(),
            settled,
            "re-deriving the same placement is not a change"
        );

        let moved = RenderPlacement::for_render_mesh(
            RenderOrigin::new(DVec3::ZERO).expect("finite"),
            glam::DMat4::from_translation(DVec3::Z),
        );
        assert!(store.set_object_placement(object, moved));
        assert_ne!(
            store.object_revision(),
            settled,
            "a moved object draws elsewhere"
        );

        let after_move = store.object_revision();
        assert!(store.remove_object(objects[1]).is_some());
        assert_ne!(store.object_revision(), after_move, "one fewer object");

        let after_remove = store.object_revision();
        assert!(store.remove_object(objects[1]).is_none());
        assert_eq!(
            store.object_revision(),
            after_remove,
            "a dead handle removed nothing"
        );
    }
}
