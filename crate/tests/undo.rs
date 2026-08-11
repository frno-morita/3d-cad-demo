//! What a restore reissues, and what that costs anything keyed by a handle
//! (`1.5a`).
//!
//! `History::undo` assigns a whole [`Snapshot`] over the caller's state, and a
//! `Snapshot` carries the [`Topology`] and the [`Document`] together. Both are
//! built out of generational arenas, and an arena clone carries its **free list
//! and its generation counters** with it — so the restore does not merely delete
//! the undone entity, it rewinds the id space that named it. The next entity
//! minted afterwards takes the undone one's handle: same slot, same generation,
//! `==` to it.
//!
//! Two call sites in `crate-wasm/src/wasm_api/app.rs` are load-bearing on
//! exactly that, and both were written from *reading* rather than measurement:
//!
//! | Site | What it does because of the reuse |
//! | --- | --- |
//! | `App::resync` | drops the [`TessCache`] and the GPU meshes at every restore |
//! | `App::adopt_document_solids` | re-seats each drawn solid's `ElementId` on every scan |
//!
//! **Nothing tested either.** Every module under `wasm_api/` is
//! `#[cfg(target_arch = "wasm32")]`, D40 forbids a `#[cfg(test)]` module inside
//! a gated one (`cargo check` does not compile one at all, so such a test
//! silently does not exist), and `1.5` owned no pure module to move the logic
//! into. An edit that "optimises away" the cache drop, or that seats an
//! `ElementId` once at creation, passes every gate this repo has and shows up
//! as a solid drawn with the wrong *geometry* or the wrong *colour*, with no
//! error on any path.
//!
//! So this file measures the premise instead of the workaround. It asserts that
//! the reuse **happens** — on both id spaces, generation included — and then
//! pins what one cache held across a restore returns: the wrong mesh, silently.
//! Read the failures accordingly. If a future arena stops reusing generations,
//! the equality assertions fail loudly and `resync` can be relaxed on evidence;
//! if the cache assertions fail, something started detecting the edit, which is
//! the [`Topology`] revision stamp `0.5b`, D26 and `adopt_document_solids` all
//! name as the eventual answer and none of them has built.
//!
//! **What this file deliberately does not do.** It does not test `Aurora::undo`,
//! which is not reachable from the host — that is the reason it exists. It owns
//! `crate/tests/undo.rs` and nothing else: not `wasm_api/app.rs`, not
//! `tess.rs`, and it does not add the revision stamp, which needs its own row
//! and its own evidence.

use aurora::command::history::{History, Snapshot};
use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::tess::{RenderOrigin, TessCache};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::{SolidId, Topology};
use aurora::model::{ElementClass, ElementId};
use glam::DVec3;

/// How far a mesh volume may sit from its hand-derived number.
///
/// `MeshData::signed_volume` sums f32 triple products at the GPU boundary
/// (invariant 2) over bodies of a few tens of cubic metres, so this is a
/// narrowing allowance, not a claim about the kernel. The two shapes below
/// differ by 12 m³, four orders larger.
const AGREEMENT_M3: f32 = 1.0e-3;

/// A 4 x 4 m square at z = 0. Extruded 3 m it is 48 m³ in 12 triangles.
const SQUARE: [DVec3; 4] = [
    DVec3::new(0.0, 0.0, 0.0),
    DVec3::new(4.0, 0.0, 0.0),
    DVec3::new(4.0, 4.0, 0.0),
    DVec3::new(0.0, 4.0, 0.0),
];
/// Volume of `SQUARE` swept by [`SQUARE_SWEEP`]: 4 x 4 x 3.
const SQUARE_VOLUME: f64 = 48.0;
/// Two caps of two triangles plus four walls of two.
const SQUARE_TRIANGLES: usize = 12;
const SQUARE_SWEEP: DVec3 = DVec3::new(0.0, 0.0, 3.0);

/// A right triangle with 6 m legs at z = 0 — a *different shape*, not the same
/// one moved, so a mesh served for the wrong solid is unmistakable.
const TRIANGLE: [DVec3; 3] = [
    DVec3::new(0.0, 0.0, 0.0),
    DVec3::new(6.0, 0.0, 0.0),
    DVec3::new(0.0, 6.0, 0.0),
];
/// Volume of `TRIANGLE` swept by [`TRIANGLE_SWEEP`]: (6 x 6 / 2) x 2.
const TRIANGLE_VOLUME: f64 = 36.0;
/// Two caps of one triangle plus three walls of two.
const TRIANGLE_TRIANGLES: usize = 8;
const TRIANGLE_SWEEP: DVec3 = DVec3::new(0.0, 0.0, 2.0);

/// Extrude `ring` by `sweep` into `topo`, named as derived by feature `feature`.
///
/// Distinct feature numbers per call throughout: the point of these tests is
/// that *handles* collide across a restore, and a persistent-name collision
/// would be a different failure wearing the same shirt.
fn draw(topo: &mut Topology, ring: &[DVec3], sweep: DVec3, feature: u32) -> SolidId {
    extrude(
        topo,
        &Profile::polygon(ring, &[]),
        sweep,
        FeatureId::new(feature),
        &Tolerance::default(),
    )
    .expect("a closed ring sweeps")
}

/// The premise, in its simplest form: draw, undo, draw something else, and the
/// second solid answers to the first one's handle.
#[test]
fn a_restore_reissues_the_undone_solids_id() {
    let mut state = Snapshot::default();
    let mut history = History::new(&state);

    let first = draw(&mut state.topology, &SQUARE, SQUARE_SWEEP, 1);
    history.push(&state);
    assert_eq!(state.topology.solid_volume(first), Some(SQUARE_VOLUME));

    history.undo(&mut state).expect("one record to undo");
    assert!(
        state.topology.solid(first).is_none(),
        "the undone solid is gone from the restored topology"
    );

    let second = draw(&mut state.topology, &TRIANGLE, TRIANGLE_SWEEP, 2);
    assert_eq!(
        first, second,
        "a solid minted after a restore takes the undone solid's id"
    );
    // Same handle, different body — which is the whole hazard in one line.
    assert_eq!(state.topology.solid_volume(second), Some(TRIANGLE_VOLUME));
}

/// The durable half: the restore rewinds the **generation counter**, not just
/// the slot index.
///
/// A fresh arena handing out slot 0 twice would prove nothing, so the baseline
/// here is a topology that has already freed slot 0 — its generation is 1 and
/// the free list is not empty. If a future arena retires reused generations
/// instead of rewinding them, this is the assertion that fails, and `resync`'s
/// cache drop can then be relaxed on evidence rather than by guess.
#[test]
fn a_restore_rewinds_the_generation_not_only_the_slot() {
    let mut state = Snapshot::default();

    // Baseline: one solid built and removed, so the solid arena's slot 0 is free
    // at generation 1 rather than untouched at generation 0.
    let scratch = draw(&mut state.topology, &SQUARE, SQUARE_SWEEP, 1);
    assert!(
        state.topology.remove_solid(scratch),
        "the scratch solid goes"
    );
    let mut history = History::new(&state);

    let first = draw(&mut state.topology, &SQUARE, SQUARE_SWEEP, 2);
    history.push(&state);
    assert_eq!(
        first.entity().index(),
        scratch.entity().index(),
        "the freed slot is reused"
    );
    assert_ne!(
        first, scratch,
        "the generation is what keeps the dead handle dead"
    );

    history.undo(&mut state).expect("one record to undo");
    let second = draw(&mut state.topology, &TRIANGLE, TRIANGLE_SWEEP, 3);

    assert_eq!(
        first, second,
        "the restore put back the free list and the generation counter"
    );
    assert_ne!(
        second.entity().generation(),
        0,
        "the reissued id carries a rewound generation, not a virgin slot"
    );
}

/// What that costs a [`TessCache`] held across the restore: the undone solid's
/// mesh, served for the new one, with no error anywhere.
///
/// This asserts the **wrong** answer on purpose. It is the measurement behind
/// `App::resync`'s cache drop, and the reason that drop is a correctness
/// requirement rather than housekeeping.
#[test]
fn one_cache_across_a_restore_serves_the_undone_solids_mesh() {
    let tol = Tolerance::default();
    let mut cache = TessCache::new(RenderOrigin::ZERO);
    let mut state = Snapshot::default();
    let mut history = History::new(&state);

    let first = draw(&mut state.topology, &SQUARE, SQUARE_SWEEP, 1);
    history.push(&state);
    let mesh = cache
        .mesh(&state.topology, first, &tol)
        .expect("a box meshes");
    assert_eq!(mesh.triangle_count(), SQUARE_TRIANGLES);

    history.undo(&mut state).expect("one record to undo");
    let second = draw(&mut state.topology, &TRIANGLE, TRIANGLE_SWEEP, 2);

    // The cache claims to hold a mesh for a solid that did not exist when the
    // mesh was built. Nothing in its API can tell the difference: the key is a
    // `SolidId` and the `SolidId` matches.
    assert!(
        cache.is_cached(second),
        "the reissued id hits the undone solid's entry"
    );
    let stale = cache
        .mesh(&state.topology, second, &tol)
        .expect("the cache answers from the entry it holds");
    assert_eq!(
        stale.triangle_count(),
        SQUARE_TRIANGLES,
        "the triangle prism is served the box's mesh"
    );
    assert!(
        (stale.signed_volume() - SQUARE_VOLUME as f32).abs() <= AGREEMENT_M3,
        "a {TRIANGLE_VOLUME} m3 solid is drawn as {SQUARE_VOLUME} m3: {} m3 measured",
        stale.signed_volume()
    );
}

/// And the fix `resync` applies: a cache cleared at the restore rebuilds, and
/// the reissued handle then names the mesh it should.
#[test]
fn a_cache_cleared_at_the_restore_serves_the_new_solid() {
    let tol = Tolerance::default();
    let mut cache = TessCache::new(RenderOrigin::ZERO);
    let mut state = Snapshot::default();
    let mut history = History::new(&state);

    let first = draw(&mut state.topology, &SQUARE, SQUARE_SWEEP, 1);
    history.push(&state);
    cache
        .mesh(&state.topology, first, &tol)
        .expect("a box meshes");

    history.undo(&mut state).expect("one record to undo");
    // The one line `App::resync` runs, and the only thing separating this test
    // from the one above.
    cache.clear();
    assert!(cache.is_empty(), "the restore drops every mesh");

    let second = draw(&mut state.topology, &TRIANGLE, TRIANGLE_SWEEP, 2);
    let mesh = cache
        .mesh(&state.topology, second, &tol)
        .expect("a triangular prism meshes");
    assert_eq!(mesh.triangle_count(), TRIANGLE_TRIANGLES);
    assert!(
        (mesh.signed_volume() - TRIANGLE_VOLUME as f32).abs() <= AGREEMENT_M3,
        "the rebuilt mesh is the solid that is actually there: {} m3",
        mesh.signed_volume()
    );
}

/// The second id space, on the same terms — the one `2.3a` leans on.
///
/// `App::adopt_document_solids` stores an `ElementId` per drawn solid and
/// **re-seats it on every scan**, because a handle kept across a restore does
/// not go dead: it resolves to whatever element was minted into the slot
/// afterwards. That is worse than dangling — a dangling handle strands the
/// visibility mirror on its last value, while a reused one hands the solid
/// someone else's colour and someone else's name.
#[test]
fn a_restore_reissues_the_undone_elements_id() {
    let mut state = Snapshot::default();

    // Same baseline trick as the solid arena: free slot 0 first, so the
    // equality below cannot pass merely because both arenas start at zero.
    let scratch = state.document.add_element(ElementClass::Generic);
    assert!(state.document.remove_element(scratch), "the scratch goes");
    let mut history = History::new(&state);

    let wall = state.document.add_element(ElementClass::Wall);
    let solid = draw(&mut state.topology, &SQUARE, SQUARE_SWEEP, 1);
    state
        .document
        .element_mut(wall)
        .expect("a fresh element is live")
        .set_solid(Some(solid))
        .expect("an authored element takes a solid");
    history.push(&state);

    history.undo(&mut state).expect("one record to undo");
    assert!(
        !state.document.contains_element(wall),
        "the undone element is gone from the restored document"
    );

    let slab = state.document.add_element(ElementClass::Slab);
    assert_eq!(
        wall, slab,
        "an element minted after a restore takes the undone element's id"
    );
    assert_ne!(
        slab.entity().generation(),
        0,
        "the reissued id carries a rewound generation, not a virgin slot"
    );

    // What a mirror holding the pre-restore handle now reads. Not `None` — a
    // different element, answering confidently.
    let stale: ElementId = wall;
    assert_eq!(
        state.document.element(stale).map(|e| e.class()),
        Some(ElementClass::Slab),
        "a handle kept across the restore silently names another element"
    );
}
