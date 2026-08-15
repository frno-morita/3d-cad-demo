//! The drawn document: which solids a frame shows, where each one sits, and
//! every line the model contributes to the overlay.
//!
//! **The pure half of `wasm_api/draw.rs`, moved here by `TOOL-56` along the
//! path `2.1b` cut.** That row moved the object bookkeeping out of `scene.rs`
//! into [`objects`](super::objects) and left the GPU half behind; this one does
//! the same for the *frame*. What is here names no GPU and no DOM type, so
//! `cargo test` compiles it — which is the whole point, because a
//! `#[cfg(target_arch = "wasm32")]` module holds code no host runner builds and
//! no test can reach (D40), and this logic had been accumulating there since
//! `0.8b`.
//!
//! # What the boundary keeps, and why the split falls where it does
//!
//! `wasm_api/draw.rs` keeps three things and nothing else: the per-frame
//! **composition** (`App::rebuild_overlay` — which producers run, in what
//! order), the two producers that draw *pointer and widget* state rather than
//! model state (the rubber band and the gumball, which read `command::acquire`
//! helpers and the live drag), and the `App` field destructures that hand this
//! module its arguments. Everything a frame draws *of the document* is here.
//!
//! The line is not "whatever compiles on the host" — it is **the state each
//! producer reads**. A wireframe is a function of the topology, the entry list
//! and the selection; a rubber band is a function of the pointer. Splitting
//! there is what makes the arguments below a short list rather than `&App`
//! with the GPU fields removed.
//!
//! # The pairs that must agree are still in one file
//!
//! `wasm_api/draw.rs` argued at length that [`sync_objects`] and
//! [`Frame::wireframe`] must live together, because they place one solid twice
//! and a placement derived twice is an outline that drifts off the shape it
//! outlines. That argument survives the move intact — both are here, and both
//! go through [`solid_placement`], which is the only function that derives a
//! [`RenderPlacement`] for a document solid. [`Frame::wireframe`] and
//! [`Frame::selection`] are the same pair one step on: they outline the *same*
//! solid, so which of them owns a selected one is one decision, stated once, in
//! `wireframe`.
//!
//! # The store is generic, so the tests run over a stub
//!
//! Every function that touches objects takes an
//! [`ObjectStore<M>`](super::objects::ObjectStore) rather than the boundary's
//! `Scene`, which is `ObjectStore<GpuMesh>` and nothing more. The one thing a
//! host cannot do is *upload* a mesh, so [`sync_objects`] takes that as a
//! closure — the single line of the sync that genuinely names the GPU, left at
//! the boundary where it belongs.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use glam::{DAffine3, DMat4, DVec3};

use crate::camera::OrbitCamera;
use crate::kernel::tess::{
    heightfield_stride_error_bound, solid_bounds, DisplayStride, RenderOrigin, TessCache,
};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{SolidId, Surface, Topology};
use crate::model::{Document, DrawnCurve, DrawnCurveId, ElementId};

use super::objects::{
    DisplayMirror, DrawableMesh, MeshId, ObjectDesc, ObjectId, ObjectStore, RenderPlacement,
};
use super::{MeshData, OverlayDepth, OverlayLines};

/// Default colour applied to new objects (a neutral architectural grey).
///
/// An **object** colour, not a vertex colour: tessellated vertices are white and
/// `mesh.wgsl` computes `in.color * object.color.rgb`, so this is the same grey
/// the f32 mesh builders used to bake into every vertex.
///
/// `f32` here is invariant 2's *correct* side and not a breach of it: this
/// number's only destination is `ObjectData`'s upload. Invariant 2 forbids
/// storing model **coordinates** narrow, and a colour is not a coordinate.
pub const DEFAULT_COLOR: [f32; 4] = [0.72, 0.73, 0.76, 1.0];

/// Colour of the wireframe overlay: a dark, slightly transparent grey.
///
/// Darker than [`DEFAULT_COLOR`] because it is drawn *over* it — an overlay the
/// same value as the surface behind it is invisible on every lit face and
/// visible only on the silhouette, which reads as a broken wireframe rather than
/// as a subtle one.
const WIREFRAME_COLOR: [f32; 4] = [0.15, 0.16, 0.18, 0.85];

/// Colour of a curve the document holds — a line, polyline, rectangle or
/// circle the user drew and committed (`3.8`).
///
/// Opaque and darker than [`WIREFRAME_COLOR`], because the two say different
/// things and are drawn in the same depth class. A wireframe is an *annotation
/// over* a surface, so it is translucent and lets the shading through; a drawn
/// curve is a document object in its own right, with nothing behind it to show.
/// Deliberately not the preview's amber either: the preview answers "where will
/// this go?" and vanishes at commit, so a committed curve that kept the
/// preview's colour would leave the user unable to tell a live rubber band from
/// the four curves already on screen.
const CURVE_COLOR: [f32; 4] = [0.10, 0.11, 0.13, 1.0];

/// Colour that says **this is what is selected** (`2.10`) — the selected
/// solids' edges ([`Frame::selection`]) and the segments of a selected drawn
/// curve ([`draw_curves`]).
///
/// **One constant for both kinds, and that is the point**: selection is one
/// state the user is in, and two highlight colours would have to be learned as
/// two. It is also the single home a later theme and `2.11`'s colour work
/// inherit, and the one a face/edge subset highlight (Phase 2 sub-object
/// selection) reuses by filtering the producers rather than adding a colour.
///
/// **Magenta, and deliberately none of the colours the widget spends.** Every
/// one of those can be on screen *at the same time as a selection* and most of
/// them on top of it: the gumball hangs on the selected object, so its
/// red/green/blue axes and its yellow active handle are drawn over these very
/// edges — a highlight in any of those would read as a widget rather than as
/// the object — and a drawing command can run with something selected, which
/// puts the rubber band (amber) and the snap marker (cyan) beside it. What is
/// left, and what CAD tools that already spend yellow and orange elsewhere also
/// land on, is magenta: nothing in the model is that hue, so the answer to
/// "which object did my click take?" is the one thing on screen that is not
/// grey, and it survives a solid drawn in an override colour.
///
/// Opaque, for [`CURVE_COLOR`]'s reason: this is not an annotation over a
/// surface that should let the shading through, it is the answer to a question,
/// and a translucent one is tinted by whatever it lands on.
const SELECTION_COLOR: [f32; 4] = [0.93, 0.26, 0.86, 1.0];

/// One solid the document holds, and how it is drawn.
///
/// Kept alongside the object store rather than in it because the GPU side is
/// derived: when the render origin moves every mesh is rebuilt, and this is the
/// list the rebuild reads.
///
/// `object` is the *link* to the GPU side and is what makes an id handed to
/// JavaScript stable (`2.1`). It used to be positional — `solids[i]` was drawn
/// by `scene.objects[i]`, and a rebuild preserved ids only because it happened
/// to walk this list in order. Now the handle is stored, the rebuild replaces
/// meshes without touching objects, and the correspondence is a fact rather than
/// a convention. `None` only between the push and the first successful
/// tessellation.
///
/// **Every field is `pub` because this type crossed the purity line, not
/// because its readers widened** (`TOOL-56`). It was `pub(super)` inside
/// `wasm_api`, whose modules are its only readers still; `pub` is simply what
/// `pub(super)` becomes when the definition moves out from under them.
#[derive(Clone, Debug)]
pub struct DocumentSolid {
    pub solid: SolidId,
    /// The mesh work this entry is waiting on, or `None` when the object on
    /// screen is the entry's current stride (`TOOL-183`).
    ///
    /// **Session state, not document state** — it never enters an undo
    /// snapshot, exactly as the meshes it queues do not. An entry whose work
    /// sits in the [`MeshQueue`] still draws: the queue drained so far keeps
    /// the object's previous mesh, so the terrain stays on screen at the
    /// stride it had until the replacement is ready — never blank, and never
    /// a *wrong* mesh, because the handle the frame reads is only re-pointed
    /// by the drain that uploads the replacement. See [`MeshQueue`].
    pub pending: Option<PendingMesh>,
    /// The display stride the object on screen was tessellated at — the state
    /// [`sync_stride_meshes`]'s trigger compares the camera's fresh choice
    /// against (`TOOL-146`).
    ///
    /// [`DisplayStride::EXACT`] at adoption: the entry has no object yet, and
    /// its first upload is [`sync_objects`]'s exact mesh, which is what the
    /// value records. Thereafter only `sync_stride_meshes` writes it, in the
    /// same statement that re-points the object, so the entry can never
    /// record a stride its object is not drawn at. It is deliberately **not**
    /// the hysteresis state: that lives beside the policy the band belongs
    /// to, in [`StridePolicy`] — see [`HeightfieldStrides`].
    pub stride: DisplayStride,
    pub label: String,
    /// The seed colour the [`ObjectDesc`] is created with, and the fallback a
    /// defect is drawn in.
    ///
    /// Not the resolved colour of a live entry: that one's truth is
    /// `Element::color_override` and it reaches the GPU through
    /// [`DocumentSolid::display`], in the same [`sync_objects`] pass that
    /// created the object, so no frame sees this value while the element
    /// resolves.
    pub color: [f32; 4],
    pub object: Option<ObjectId>,
    /// **The live drag's preview, and nothing else** (`4.3`): where a gumball
    /// gesture *currently in progress* is showing this solid, in model space.
    ///
    /// [`DAffine3::IDENTITY`] at rest — before a drag, between drags, and
    /// immediately after one — because at rest the model itself holds the move:
    /// `App::end_gumball_drag` applies the gesture to the solid's own
    /// coordinates through
    /// [`transform_solid`](crate::kernel::ops::transform::transform_solid) and
    /// puts this back to the identity in the same call. The solid is authored
    /// where it belongs, and that stays true after every completed drag.
    ///
    /// # Why a preview at all, when the model can hold the move (`4.3`)
    ///
    /// Because a pointer move is not an edit. `pointermove` fires tens of times
    /// a second, and committing each one would re-tessellate the solid, mint a
    /// fresh `SolidId` and take an undo record per frame — a gesture would cost
    /// a hundred Ctrl+Zs. So the gesture is drawn through the object's
    /// [`RenderPlacement`], which [`solid_placement`] derives from this, and the
    /// **whole** gesture becomes one model edit and one undo record when the
    /// pointer is released.
    ///
    /// That is one record of one fact, not two: while a drag is running this is
    /// the only place the move exists, and the moment it stops the topology is
    /// the only place it exists.
    ///
    /// **A gesture that ends without committing must reset this**, or the object
    /// would stand somewhere no part of the document agrees with. Every path
    /// that abandons a drag therefore goes through `App::cancel_drag`, which
    /// restores the value the gesture started from.
    ///
    /// # Whoever writes this must place the object in the same statement
    /// (`PERF-1`)
    ///
    /// There is one writer today — `App::move_object`, which sets this and calls
    /// [`ObjectStore::set_object_placement`](super::objects::ObjectStore::set_object_placement)
    /// with [`solid_placement`]'s derivation of it, and says so — plus
    /// [`sync_objects`]'s refresh, which re-derives both together. **Keep it
    /// that way.** [`Frame::outline`] draws the wireframe from this field while
    /// the frame's skip decision watches
    /// [`ObjectStore::object_revision`](super::objects::ObjectStore::object_revision),
    /// so a writer that moved an entry without placing its object would leave
    /// the outline of a moved solid drawn where the solid used to be, with the
    /// shaded faces in the right place and nothing reporting anything. That is
    /// not a new coupling — the two were already required to agree, which is
    /// what `move_object`'s "written in the same statement" is about — but it is
    /// now the thing an idle frame trusts.
    pub transform: DAffine3,
    /// The element whose realised geometry this is: what keeps the entry alive,
    /// and what says how it is drawn.
    ///
    /// **Re-seated on every [`adopt_document_solids`] scan, never assumed to
    /// outlive one** (`2.3a`): an undo assigns a whole `Snapshot`, which
    /// restores the element arena's slots and generations too, so the element
    /// referencing this solid afterwards can be a different [`ElementId`] than
    /// the one this entry was pushed with. Since `F4c` the scan is also the
    /// only producer of this struct — the `add_*` boundary mints an element and
    /// lets the scan draw it — so there is no entry the document cannot name:
    /// the moment no element references the solid, the entry and its object go.
    pub element: ElementId,
}

impl DocumentSolid {
    /// What a frame should show for this solid: **every display channel, as one
    /// value** (`2.3a`).
    ///
    /// One call rather than one per channel is `2.3`'s rule and the reason
    /// [`DisplayMirror::from_element`] takes a whole
    /// [`DisplayState`](crate::model::Element::display): a refresh that learned
    /// visibility and left the colour behind would be a second reader of one
    /// document fact, and `Lock` (D12) lands as a field there and a line here
    /// rather than as a new call site.
    pub fn display(&self, document: &Document) -> DisplayMirror {
        match document.element(self.element) {
            Some(element) => DisplayMirror::from_element(element.display(), DEFAULT_COLOR),
            None => {
                // [`adopt_document_solids`] re-seats this handle from the same
                // scan that decides the entry survives at all, so a dead one
                // means those two disagree — a defect here, not a state the
                // document can present. Drawn, and said out loud: geometry that
                // silently vanishes is the harder half to diagnose.
                log::error!(
                    "aurora: the {} names an element the document does not hold; drawing it shown",
                    self.label
                );
                DisplayMirror::shown(self.color)
            }
        }
    }
}

/// Where a solid sits, in render space.
///
/// **Was a constant identity until `4.1`, and the comment it carried predicted
/// exactly this change**: the mesh carries absolute model coordinates with the
/// render origin already subtracted, so a solid nobody has moved is placed by
/// the identity and there was nothing to store. A gumball drag gives a solid a
/// model-space transform, and this is the one function that narrows it — both
/// consumers call it ([`sync_objects`] writes the object's placement,
/// [`Frame::wireframe`] places the outline), so the wireframe cannot drift from
/// the solid it outlines by one of the two being updated alone.
///
/// [`RenderPlacement::for_render_mesh`] rather than `from_model`, and that
/// distinction is a whole offset: see its own docs. The transform is applied in
/// model space, so it is the same number whatever the render origin currently
/// is, which is what lets [`sync_objects`] re-derive every placement after the
/// origin moves instead of trying to correct the old ones.
pub fn solid_placement(origin: RenderOrigin, transform: DAffine3) -> RenderPlacement {
    RenderPlacement::for_render_mesh(origin, DMat4::from(transform))
}

/// The document's model-space bounds, across every solid it holds.
///
/// Model space, not render space: this is the input
/// [`RenderOrigin::for_bounds`] wants, and feeding it render-space bounds
/// would make the origin chase itself.
pub fn document_bounds(topology: &Topology, solids: &[DocumentSolid]) -> Option<(DVec3, DVec3)> {
    solids
        .iter()
        .filter_map(|entry| solid_bounds(topology, entry.solid))
        .reduce(|(a_min, a_max), (b_min, b_max)| (a_min.min(b_min), a_max.max(b_max)))
}

/// Re-derive the render origin from the document, dropping stale meshes.
///
/// Returns whether cached meshes were dropped — the signal
/// [`TessCache::set_origin`] exists to give, and the reason a derived offset
/// is safe. Without acting on it, the first frame after the origin moves mixes
/// meshes built against two origins, which looks like geometry displaced by a
/// constant with no error anywhere. [`sync_objects`] is the one caller, and it
/// acts on the answer.
pub fn retarget_origin(
    topology: &Topology,
    solids: &[DocumentSolid],
    meshes: &mut TessCache,
) -> bool {
    let Some((min, max)) = document_bounds(topology, solids) else {
        return false;
    };
    let Some(origin) = RenderOrigin::for_bounds(min, max) else {
        // Non-finite bounds mean a solid escaped with a NaN vertex; keeping
        // the old origin draws the rest of the document rather than blanking
        // every frame.
        log::error!("aurora: document bounds are not finite; keeping the render origin");
        return false;
    };
    meshes.set_origin(origin)
}

/// The heightfield grid a solid's top face carries, or `None` for a solid
/// with no heightfield.
///
/// A heightfield-topped solid has exactly one (`validate.rs` caps the carrier
/// at one face), so the first `Surface::Heightfield` found in the outer
/// shell's face list is the grid the display mesh coarsens — and the one
/// `TOOL-147`'s smooth-shaded [`GridMesh`] is built from. Shared by
/// [`sync_stride_meshes`] (which reads it to choose the stride) and
/// [`sync_objects`] (which builds the display mesh from it), so the two
/// cannot disagree about which face is the terrain.
fn solid_heightfield_grid(
    topology: &Topology,
    solid: SolidId,
) -> Option<&crate::kernel::topo::Heightfield> {
    solid_heightfield_face(topology, solid).map(|(grid, _, _)| grid)
}

/// The heightfield carrier, its face's id **and its orientation**
/// (`TOOL-182`; the id since `TOOL-231`): the upload's pick copy needs the
/// face's `flipped` flag so its winding agrees with the mesh the upload
/// draws, and the display [`GridMesh`] needs the `FaceId` to emit the
/// boundary-clipped cells' smooth-shaded appendix — the clip walk lives
/// against the face, not the grid. [`solid_heightfield_grid`] keeps its
/// grid-only answer for the callers (the outline producers, the stride
/// walk) that never wind a triangle or clip a cell.
fn solid_heightfield_face(
    topology: &Topology,
    solid: SolidId,
) -> Option<(
    &crate::kernel::topo::Heightfield,
    crate::kernel::topo::FaceId,
    bool,
)> {
    topology
        .solid(solid)
        .map(|solid| solid.outer())
        .and_then(|shell| topology.shell(shell))
        .and_then(|shell| {
            shell.faces().iter().find_map(|&face_id| {
                let face = topology.face(face_id)?;
                match face.surface() {
                    Surface::Heightfield(grid) => {
                        Some((grid, face_id, face.orientation().is_reversed()))
                    }
                    _ => None,
                }
            })
        })
}

/// Make `solids` name exactly the solids the document's elements reference, and
/// drop the objects of the ones they no longer do.
///
/// This is the second half of the boundary `3.7` closed: a tool writes an
/// `Element` with a [`SolidId`] into the topology, and until this existed
/// nothing joined that to the entry list — so `3.3`'s `Box` built a correct,
/// validated B-rep that never reached the GPU.
///
/// **A scan of the document, not a signal from the tool.** The alternative was
/// for [`Workspace`](crate::command::tools::Workspace) to report what it
/// created, and it was rejected on both counts that matter: it is a change to
/// `command/tools`, and it puts the rule "what is drawn is what the document
/// references" in the tools rather than here, where the only two things that
/// can break it — undo assigning a whole `Snapshot`, and a `Delete` — are
/// already visible. The cost is one pass over the elements per completed
/// *command*, not per frame; if that ever measures badly the answer is a
/// revision stamp on `Document`, not a second list to keep in step.
///
/// **Idempotent, and that is what makes undo work with no extra call.**
/// `History::undo` assigns over the whole `Snapshot`, so the difference between
/// the document before and after is exactly what this recomputes from scratch.
///
/// **It does not tessellate**, and the caller must follow it with
/// [`sync_objects`] — `App::adopt_document_solids` is that caller and also
/// prunes the selection in between, because what is drawn just changed and so
/// did what may be selected (`2.12`). Kept as two calls rather than one so that
/// a host test can watch the entry list agree with the document without a mesh
/// cache in the picture at all.
pub fn adopt_document_solids<M>(
    document: &Document,
    solids: &mut Vec<DocumentSolid>,
    objects: &mut ObjectStore<M>,
) {
    // One entry per *solid*, not per element: nothing stops two elements
    // naming one solid, and keying the other way would draw it twice and
    // then remove it once. When two do, the last in arena order wins — the
    // map is built by insertion — and it wins *both* the label and the
    // display it contributes, which is the point of carrying the two
    // together: a solid drawn with one element's colour and another's name
    // would be a shape no element in the document describes.
    let referenced: BTreeMap<SolidId, (ElementId, &'static str)> = document
        .elements()
        .filter_map(|(id, element)| Some((element.solid()?, (id, element.class().ifc_type()))))
        .collect();

    // Drop first, so a command that replaced one solid with another does not
    // hold both for the width of this function.
    solids.retain_mut(|entry| {
        if let Some(&(element, _)) = referenced.get(&entry.solid) {
            // Re-seated on every scan, not only at creation. An undo assigns
            // a whole `Snapshot`, which restores the element arena's slots
            // *and* its generations, so the element referencing this solid
            // afterwards is a different `ElementId` than the one this entry
            // was pushed with — and a stale handle resolves to nothing, which
            // would strand the display mirror on the last value it happened
            // to hold.
            entry.element = element;
            return true;
        }
        // The object goes with it. Left behind it would be a shape the user
        // can see and nothing in the document can name, so no future
        // selection, edit or delete could reach it.
        if let Some(object) = entry.object {
            objects.remove_object(object);
        }
        // And any mesh work it was waiting on is moot: the entry is gone, so
        // a drain that later finishes that work must find nothing to
        // re-point. `MeshQueue::drain` matches completions against the
        // entries still present, so clearing this here is what makes a
        // dropped solid's queued upload a no-op rather than a stranger's.
        entry.pending = None;
        false
    });

    let drawn: BTreeSet<SolidId> = solids.iter().map(|entry| entry.solid).collect();
    for (solid, (element, label)) in referenced {
        if drawn.contains(&solid) {
            continue;
        }
        solids.push(DocumentSolid {
            solid,
            // Nothing on screen yet and nothing queued: the first upload is
            // `sync_objects`'s build pass, which sets this itself when the
            // byte budget holds the work over (`TOOL-183`).
            pending: None,
            // No object yet, and the first upload is `sync_objects`'s exact
            // mesh — the value the trigger's first comparison wants.
            stride: DisplayStride::EXACT,
            // The IFC entity name, which is the one label for a class that is
            // pinned rather than chosen: this reaches a GPU debug label and a
            // tessellation error, and both want a name that means the same
            // thing next year.
            label: label.to_owned(),
            // A seed, not this entry's colour: `sync_objects` resolves the
            // element's own in the pass below. See [`DocumentSolid::color`].
            color: DEFAULT_COLOR,
            object: None,
            // Authored where it belongs; a drag is what makes this anything
            // else. See [`DocumentSolid::transform`].
            transform: DAffine3::IDENTITY,
            element,
        });
    }
}

// ---------------------------------------------------------------------------
// TOOL-146: camera-driven terrain LOD
//
// TOOL-145 built the stride machinery and left the choice of stride to the
// sync call site; what is here is the whole choice. A pure selection
// function from (camera, grid, threshold) to stride, a hysteresis so an
// orbit hovering at a boundary does not re-mesh every frame, and the
// per-frame hook that pays a re-tessellation only when the choice actually
// changes.
// ---------------------------------------------------------------------------

/// How coarse the terrain display may go, and the oscillation guard around
/// the choice (`TOOL-146`).
///
/// **A value the boundary constructs and owns, passed in per frame.** The
/// pure sync loop must not hold policy — a [`TessCache`] that knew the
/// camera would re-mesh under its exact path's callers (volumes, exports),
/// which is precisely the confusion the exact/display split exists to
/// prevent. The per-solid hysteresis state lives inside for the same reason:
/// it *is* policy, and no other value here survives between frames, so a
/// `(&mut StridePolicy, &mut HeightfieldStrides)` pair would be two arguments
/// one rule reads.
#[derive(Clone, Debug)]
pub struct StridePolicy {
    /// Screen error the choice may not exceed, in **device** pixels.
    threshold_px: f64,
    /// The deadband's width — see [`StridePolicy::band`].
    hysteresis: f64,
    /// The widest stride the choice may take. The band is measured against
    /// this stride's error, so both numbers a re-mesh can cost are pinned by
    /// one worst case.
    max_stride: DisplayStride,
    /// Per-solid hysteresis state. See [`HeightfieldStrides`].
    states: HeightfieldStrides,
}

impl StridePolicy {
    /// The policy the Stockholm-scale ground is tuned for: **2 px** of
    /// allowed silhouette error (the top of the brief's 1–2 px band — a
    /// deviation the eye cannot price), a **×1.5 deadband**, and a cap of
    /// **32** samples.
    ///
    /// The band's size is set against the **measured** cost of the re-mesh
    /// it gates, from the stride probe data captured 2026-08-14
    /// (`.aurora/perf.d/20260814-heightfield-tess-stride.txt`, IDEA-240): a
    /// 2048² window re-read at stride 8 is 139 ms of kernel time, at stride
    /// 64 (two caps down from a coarser policy) 71 ms — call it ~0.1 s per
    /// band crossing at Stockholm scale, worst case ~2.6 s at 8192²/stride 8.
    /// The browser-side counterpart reports as `strideRemeshMs` /
    /// `strideRemeshCount` (`TOOL-134`'s counters, incremented in
    /// `sync_scene`). A ×1.5 band caps that spend at one crossing per
    /// ×1.5² of camera error growth — and 1.5 is the smallest band a zoom
    /// cannot cross in one step, because zoom steps are multiplicative and
    /// the error axis the band sits on is exponential. A real-DEM re-probe
    /// before re-tuning is IDEA-240's, and it stays open for it.
    pub const DEFAULT: Self = Self {
        threshold_px: 2.0,
        hysteresis: 1.5,
        // `DisplayStride::new` is the checked constructor and not lossily
        // const-usable here; 32 is nonzero by inspection.
        //
        // The cap is a **named ceiling** (`TOOL-182`), not a tuning detail:
        // [`TessCache::DISPLAY_BYTE_BUDGET`] is sized against the stride-8
        // live set (the probe-pinned 544 MB), and strides 16/32 of the 8192²
        // Stockholm fixture sit under it — so a policy cap of 32 keeps every
        // per-entry charge the admission guard can be asked to hold a
        // ~2.7× factor inside the budget. The *floor* below the LOD choice
        // is the admission guard itself ([`StridePolicy::fit_stride`]),
        // reached when even the coarsest display does not fit the heap.
        max_stride: match DisplayStride::new(32) {
            Some(stride) => stride,
            None => DisplayStride::EXACT,
        },
        states: HeightfieldStrides::new(),
    };

    /// A policy with the parts named: the tests' constructor, and the shape
    /// a chrome quality knob lands as one day (D12 — a preference arrives as
    /// a different value here, never as a signature change at the sync).
    pub fn new(threshold_px: f64, hysteresis: f64, max_stride: DisplayStride) -> Self {
        Self {
            threshold_px,
            hysteresis,
            max_stride,
            states: HeightfieldStrides::new(),
        }
    }

    /// Forget every per-solid state. The answer to the two events that make
    /// a recorded ratio untrustworthy: a moved render origin rescales the
    /// device-pixel axis every ratio was recorded on, and `resync`'s
    /// wholesale topology replacement makes a recorded [`SolidId`] name
    /// another solid's grid.
    pub fn reset_strides(&mut self) {
        self.states.clear();
    }
}

impl Default for StridePolicy {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The per-solid state [`sync_stride_meshes`]'s hysteresis reads (`TOOL-146`).
///
/// Keyed by [`SolidId`] rather than living on [`DocumentSolid`],
/// deliberately: an adoption re-seats the entry's element handle but keeps
/// the solid, so the state survives it exactly as the mesh does — and a solid
/// the document drops takes its entry here with it, so the map cannot grow
/// over an edit session's churn.
///
/// The map exists so that "the mesh on screen was accepted by this hook" is
/// recorded per solid — the band itself re-prices the drawn mesh at the
/// current camera each frame, so it needs no copy of the view the acceptance
/// happened under (that would be a second camera key beside the overlay's,
/// which `PERF-4` already derives for its own half). A frame where no band
/// breaks costs one [`choose_stride`] per heightfield solid and no key at all.
#[derive(Clone, Debug, Default)]
pub struct HeightfieldStrides {
    states: BTreeMap<SolidId, StrideState>,
}

/// One solid's recorded choice: the stride the mesh on screen was built at.
/// The band itself is camera-relative — see [`sync_stride_meshes`] — so the
/// state is a marker of *what was accepted*, not a copy of the view it was
/// accepted under: that would be a second camera key beside the overlay's.
#[derive(Clone, Copy, Debug)]
struct StrideState {
    #[allow(dead_code)] // the stride is the record; the entry carries the live one
    stride: DisplayStride,
}

impl HeightfieldStrides {
    /// An empty map — what the boundary's `App` starts with.
    pub const fn new() -> Self {
        Self {
            states: BTreeMap::new(),
        }
    }

    /// Drop every state but keep the map's allocation, for a caller about to
    /// refill it on the same frame.
    fn clear(&mut self) {
        self.states.clear();
    }
}

/// The point a stride choice prices `grid` at: the face's own bounds
/// centroid — the grid's middle at the *mean* sample elevation. The samples
/// are **absolute z values** (the `Heightfield` type's contract), so the mean
/// is already the elevation. Lateral bounds are the grid extent by
/// construction; the mean is the vertical centre of the bounds for any grid,
/// and the one point a single-sample depth rule can defend — a heightfield's
/// perspective depth varies least along the view axis through its middle.
fn stride_probe_point(grid: &crate::kernel::topo::Heightfield) -> DVec3 {
    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let elevations = grid.elevations();
    let mean_z = elevations.iter().sum::<f64>() / elevations.len() as f64;
    DVec3::new(
        grid.origin().x + dx * (cols - 1) as f64 * 0.5,
        grid.origin().y + dy * (rows - 1) as f64 * 0.5,
        mean_z,
    )
}

/// The stride whose measured surface error fits `policy`'s pixel threshold at
/// `camera`'s view of `grid` — the pure (camera, grid, threshold) → stride
/// function the brief names (`TOOL-146`).
///
/// **The coarsest stride that still passes.** The walk tries strides in
/// order and stops at the first whose [`heightfield_stride_error_bound`] —
/// converted to pixels at the face's own bounds centroid — fits the
/// threshold, so a flat grid takes `policy`'s cap at any camera and a sharp
/// one holds stride 1 until the camera is far enough away to hide its
/// silhouette. The cap is the band's anchor and the worst case the re-mesh
/// cost is pinned at.
///
/// **The probe point is the heightfield's own bounds centre** — the face's
/// own bounds centroid, in the brief's words. One point per face, not a
/// frustum walk: per-tile selection is `TOOL-149`'s, and it is recorded as
/// the *same* function with a spatial argument, so this takes the **face**
/// rather than a singleton grid constant from the start (D12). A
/// heightfield's perspective depth varies least along the view axis through
/// its middle, which is the point a single-sample rule can defend.
///
/// `None` when the camera cannot price the grid — a degenerate viewport, or
/// the centroid at or behind a perspective eye — which the caller treats as
/// "keep what is on screen": a stride chosen against an unmeasurable view is
/// a re-mesh paid for a guess.
///
/// **The byte ceiling gates the choice** (`TOOL-182`): the answer is
/// clamped to the coarsest stride [`fit_stride`] admits — the LOD never
/// selects a mesh the heap cannot hold, so the cold-adoption transient the
/// amendment priced (an imported 8192² site requesting ~21.5 GiB before any
/// LOD steady state exists) cannot be *chosen into*. When even the cap
/// does not fit, `None` is the refusal the caller logs with the
/// remediation named ([`fit_stride`]'s own contract): the solid keeps its
/// current mesh rather than degrade silently.
pub fn choose_stride(
    policy: &StridePolicy,
    camera: &OrbitCamera,
    grid: &crate::kernel::topo::Heightfield,
    viewport_height_px: f64,
) -> Option<DisplayStride> {
    // An O(n) pass over the samples inside the probe point is the one cost
    // the choice pays per call; the alternative, a cached mean on
    // `Heightfield`, is a carrier edit for a microsecond.
    let centre = stride_probe_point(grid);
    let per_metre = camera.pixels_per_metre_at(centre, viewport_height_px)?;
    let mut chosen = DisplayStride::EXACT;
    // Walk coarse-ward while the error still fits: the choice is the LAST
    // stride that passes, not the first — stride 1 always passes (its error
    // is zero), and a dome's error can dip non-monotonically between
    // strides, so stopping at the first fit pins the choice to the floor.
    for k in 2..=policy.max_stride.get() {
        let stride = DisplayStride::new(k).expect("the range starts at 2");
        if heightfield_stride_error_bound(grid, stride) * per_metre > policy.threshold_px {
            continue;
        }
        chosen = stride;
    }
    // `TOOL-182`'s ceiling: the LOD never chooses what the heap cannot
    // hold. `fit_stride` is the *finest* admissible stride (the charge
    // falls with the stride, so everything coarser admits too), so the
    // answer is the coarser of the two — the error rule's choice, lifted
    // to the floor when even that choice is too fine to fit.
    match fit_stride(policy, grid) {
        Some(floor) => Some(chosen.max(floor)),
        // The refusal, said out loud: nothing up to the policy cap fits the
        // budget beside this grid's elevations. The caller keeps the mesh
        // on screen (a `None` here is "keep what is on screen", the camera
        // rule's own contract), and this is the line that names the route
        // out — a silent hold would be the degradation the brief refuses.
        None => {
            log::error!(
                "aurora: a heightfield's display mesh cannot fit the {} MiB heap budget at any \
                 stride up to the policy cap — pre-stride the data, or import it tiled (TOOL-149)",
                TessCache::DISPLAY_BYTE_BUDGET / (1024 * 1024),
            );
            None
        }
    }
}

/// The **admission guard** (`TOOL-182`): the **finest** stride whose
/// strided display live set — the flat [`MeshData`] plus the retained
/// [`PickMesh`] the upload keeps, the per-entry figure
/// [`TessCache::DISPLAY_BYTE_BUDGET`] cites — fits that budget, with the
/// grid's own elevation buffer already charged against it.
///
/// **A floor, because the charge is monotone in the stride**: a coarser
/// mesh is never larger, so the admissible set is *every stride at or
/// above* the answer. [`choose_stride`] never selects below it — the LOD
/// cannot choose a mesh the heap cannot hold — and a policy whose own
/// error rule already picks coarser is untouched.
///
/// **A REFUSAL with a named route, never a silent degradation** (the
/// brief's own words, and the amendment's "aim the budget there"): this is
/// the floor the LOD choice sits on. [`choose_stride`] selects by screen
/// error and its policy cap keeps every per-entry charge ~2.7× inside the
/// budget, so this guard can bind only when the grid alone is already a
/// substantial share of the heap — where a coarsened display would still
/// serve, but the *document* cannot be carried. `None` — nothing up to
/// the cap fits — names the remediation: pre-stride the data, or
/// `TOOL-149`'s tiled import.
///
/// Priced from the kept walk's vertex and index counts: `V` is
/// `kept_i · kept_j` (the slot table's vertex sharing), `T` the interior
/// cell pairs — the boundary clip's fan adds cells the charge prices at
/// the interior pair, a few-percent over-estimate that keeps the guard
/// honest (fail-closed) without walking the clip.
pub fn fit_stride(
    policy: &StridePolicy,
    grid: &crate::kernel::topo::Heightfield,
) -> Option<DisplayStride> {
    let (cols, rows) = grid.dimensions();
    let budget = TessCache::DISPLAY_BYTE_BUDGET.saturating_sub(grid.elevation_bytes() as u64);
    // The first (finest) stride that fits: the charge falls monotonically
    // with the stride, so every coarser stride fits too.
    for k in 1..=policy.max_stride.get() {
        let stride = DisplayStride::new(k)?;
        // The charge [`TessCache::entry_charge`] would make of this entry,
        // stated from the walk rather than from a built mesh: the guard's
        // whole point is to answer *before* the bytes exist.
        let kept_i = cols.div_ceil(k) + usize::from((cols - 1) % k != 0);
        let kept_j = rows.div_ceil(k) + usize::from((rows - 1) % k != 0);
        let vertices = kept_i * kept_j;
        // Interior cells each emit two triangles; the boundary clip's fan
        // is priced at the same pair per perimeter cell.
        let triangles = 2 * (kept_i.saturating_sub(1)) * (kept_j.saturating_sub(1));
        let charge = (vertices as u64) * 60 + (triangles as u64) * 24;
        if charge <= budget {
            return Some(stride);
        }
    }
    None
}

/// The [`PickMesh`] the upload of `grid` at `stride` retains (`TOOL-182`):
/// the **uploaded** mesh's pickable half, which for a strided heightfield
/// display is the strided grid walk itself — built here, in the same
/// statement the [`GridMesh`] upload happens in, so the retained pick copy
/// and the uploaded vertex buffer are one walk's two halves.
///
/// The flat [`MeshData`] half the upload also carries stays in the
/// [`TessCache`] for the exact volume's consumers — the two agree on the
/// whole cells, and the boundary-clipped cells' cut corners stay exact
/// per-cell (`TOOL-129`) in the flat mesh — but the *retained* copy the
/// WASM heap holds is this one: `24·V + 12·T` over the kept walk, not the
/// flat mesh's, which is where the stride's memory saving becomes real
/// (the brief's second bullet: `GpuMesh` retains from the **uploaded**
/// mesh, and this function is the pure half that upload passes it through).
/// The kernel-seat rule is honoured exactly: the pick set IS the retained
/// render set — every triangle this mesh holds is a triangle on screen,
/// never an independently thinned one.
///
/// `flipped` mirrors the face's orientation the way the flat path's `sign`
/// does, so the pick copy's winding agrees with the uploaded mesh's.
pub fn stride_pick_mesh(
    grid: &crate::kernel::topo::Heightfield,
    stride: DisplayStride,
    flipped: bool,
    origin: RenderOrigin,
) -> crate::pick::PickMesh {
    crate::pick::PickMesh::from_grid(grid, stride, flipped, origin)
}

// ---------------------------------------------------------------------------
// TOOL-183: the byte-budgeted mesh-work quantum
//
// TOOL-146's trigger and the adoption sync both do their re-tessellation and
// upload INLINE: a band change mid-orbit pays the full re-stride inside the
// frame that chose it, and a fresh adopt of an un-tessellated solid pays the
// whole build before its first frame. The 2026-08-14 Performance panel priced
// those two payloads at ~4 ms and 4.18 s respectively (baseline.tsv:16) and
// refused the naive item-count fix with them: one queue, one quantum, two
// wildly different payloads — so the quantum is BYTES. What is here is the
// pure half: the budget, the work queue, and the enqueue/drain halves of the
// two sync passes. The upload closure — the one line a host cannot run — is
// the drain's, exactly as it was the inline passes'.
// ---------------------------------------------------------------------------

/// The per-frame byte budget tessellate+upload work is charged against
/// (`TOOL-183`).
///
/// **A value the boundary constructs and owns, passed in per drain** — the
/// [`StridePolicy`] precedent: the pure sync must not hold policy, so the
/// constant and the accounting live here and the *value* arrives from the
/// caller. Held between drains, because a queue does not forget what it is
/// waiting on when a frame ends.
#[derive(Clone, Debug)]
pub struct SyncBudget {
    /// Work bytes one drain may charge — see [`SyncBudget::FRAME_BYTES`].
    frame_bytes: u64,
    /// Charged against the queue this frame, read back by the boundary's
    /// probe so the number that tunes the constant is the number the
    /// constant produced.
    charged_last_drain: u64,
}

impl SyncBudget {
    /// The production quantum: **1 MiB per frame**.
    ///
    /// Set against the measured payloads the panel priced, with the honest
    /// caveat the brief pins: `PerfProbe.mesh_upload_ms` is CPU queue-submit
    /// time, not GPU completion, so the quantum sizes the hitch the *submit*
    /// pays, and TOOL-176's browser numbers — which did not exist when this
    /// landed — are what re-tune it (the brief's own rule: the constant
    /// cites the probes and is allowed to move when they do).
    ///
    /// The arithmetic: a re-stride of the 8192² Stockholm fixture at
    /// stride 8 builds a 63 MB [`MeshData`] (TOOL-178's table) in ~139 ms of
    /// kernel time — ~450 kB/ms, so 1 MiB of charged work prices at ~2.3 ms,
    /// an eighth of a 16 ms frame. A fresh adopt of the same site at full
    /// resolution charges ~4 GB and spreads over ~65 frames of build — the
    /// solid draws nothing until its drain lands, which the brief allows
    /// exactly: *queued, never wrong* — where the inline path hitched one
    /// frame by the whole 4.18 s. The charge is the bytes built, not the
    /// wall time spent, because the byte count is the figure known before
    /// the work runs (the budget's whole point is deciding *before*
    /// paying); at the measured build rates the two are proportional.
    pub const FRAME_BYTES: u64 = 1024 * 1024;

    /// A budget spending `frame_bytes` of charged work per drain.
    pub const fn new(frame_bytes: u64) -> Self {
        Self {
            frame_bytes,
            charged_last_drain: 0,
        }
    }

    /// The bytes the most recent drain charged — what the boundary's
    /// `mesh_queue_bytes` probe reports.
    pub const fn charged_last_drain(&self) -> u64 {
        self.charged_last_drain
    }
}

impl Default for SyncBudget {
    fn default() -> Self {
        Self::new(Self::FRAME_BYTES)
    }
}

/// The mesh work one entry is waiting on (`TOOL-183`).
///
/// A re-stride, today and by construction the only kind: the camera chose a
/// new stride, the trigger fired, and the replacement mesh is not on screen
/// yet. A fresh adopt is the same record with the entry's recorded stride —
/// [`DisplayStride::EXACT`] — as the goal: the entry has no object at all
/// until its drain lands, so "the goal stride" and "the first mesh" are one
/// fact. `Copy`, because the goal is all the drain needs and the entry
/// already carries everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingMesh {
    /// The stride the queued build tessellates at.
    pub stride: DisplayStride,
}

/// What one [`MeshQueue::drain`] call did, for the boundary's probes.
///
/// `usize` counts rather than the bytes [`SyncBudget::charged_last_drain`]
/// already carries: the probe wants both the work done and the work left,
/// and only the counts are not derivable from the budget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrainReport {
    /// Uploads the drain performed.
    pub uploaded: usize,
    /// Pick-bounds rebuilds the drain performed (`TOOL-183`'s charge against
    /// the same budget — see [`MeshQueue::drain`]).
    pub bounds_synced: usize,
    /// Entries still waiting when the drain returned — the queue's depth
    /// after this frame's spend.
    pub remaining: usize,
}

/// How a deciding pass disposes of one entry's mesh work (`TOOL-183`):
/// everything in line, as the pre-`TOOL-183` passes ran; or gated by a byte
/// budget, with held-over work recorded for the drain.
///
/// A struct rather than a bare `Option<&mut Vec<usize>>` because the gate
/// has two inputs the option collapses into one: the **budget** the
/// decision compares the charge estimate against, and the **indices** a
/// held-over entry pushes. Carrying the budget is what makes a later sync
/// of an already-queued entry a no-op rather than a silent inline build —
/// the defect a `None`-gated prototype exhibited: the entry's `pending`
/// records the work, and the budget being present is what tells the pass
/// to leave it to the drain.
pub struct MeshOutcome<'a> {
    /// The quantum the gate compares against. The production passes read
    /// [`SyncBudget::FRAME_BYTES`]; a test names its own, so the gate's
    /// arithmetic is asserted at the number it uses rather than at a
    /// coincidence of scales.
    pub budget_bytes: u64,
    /// Where a held-over entry's index goes — the drain's scratch, which
    /// the boundary enqueues when the pass returns. The borrow is what
    /// keeps the decision a pure function of the entry: no queue state
    /// reaches the deciders.
    pub queued: &'a mut Vec<usize>,
}

impl MeshOutcome<'_> {
    /// The gate both production passes use: the production quantum, and the
    /// caller's scratch for held-over indices.
    pub fn budgeted(queued: &mut Vec<usize>) -> MeshOutcome<'_> {
        MeshOutcome {
            budget_bytes: SyncBudget::FRAME_BYTES,
            queued,
        }
    }
}

/// The heavy-work queue (`TOOL-183`): the indices of every entry whose mesh
/// work a deciding pass held over, in the order they were held.
///
/// **Indices into the boundary's `solids` list, not handles** — the drain
/// re-reads each entry fresh, which is what makes a dropped solid's queued
/// work a no-op: `adopt_document_solids` clears the entry's
/// [`DocumentSolid::pending`] as it removes it, and the drain only spends on
/// an entry whose `pending` is still set. An index that outlives its list —
/// the list can only shrink between an enqueue and a drain if the document
/// was reloaded, which clears the queue with the rest of the session's mesh
/// state — is skipped the same way.
///
/// **Order is arrival order, and that is a stated policy, not an
/// accident.** The named extension (D12, the brief's own) is a *priority*
/// order — camera-facing tiles first — and it lands when TOOL-148's frustum
/// cull exists to rank them: the queue becomes a comparator over the same
/// entries, and nothing about the budget, the drain or the pending state
/// changes. Until then FIFO is the honest order: it is starvation-free
/// under a steady queue, which a priority order is not.
#[derive(Clone, Debug, Default)]
pub struct MeshQueue {
    indices: Vec<usize>,
}

impl MeshQueue {
    /// An empty queue — what the boundary's `App` starts with.
    pub const fn new() -> Self {
        Self {
            indices: Vec::new(),
        }
    }

    /// Entries still waiting. The probe's `meshQueuePending` reads it.
    pub fn pending_count(&self) -> usize {
        self.indices.len()
    }

    /// Hand the queue every index a decider held over, in the order the
    /// decider walked them. The boundary's two deciders produce their own
    /// scratch vectors (a borrow-rule consequence of walking the same
    /// `solids` list they index into); this is where those vectors land.
    pub fn enqueue(&mut self, indices: impl IntoIterator<Item = usize>) {
        self.indices.extend(indices);
    }

    /// Spend `budget`'s frame quantum: tessellate and upload the queued
    /// entries, front first, until the next entry's charge would exceed the
    /// quantum — always uploading at least the front entry when its charge
    /// fits at all, and stopping *after* it when even an empty budget cannot
    /// pay (the failure the brief prices: a solid larger than the quantum
    /// must still finish, or it never draws).
    ///
    /// **The upload closure is [`sync_objects`]'s own contract** — the one
    /// line a host cannot run — and fires exactly once per uploaded entry.
    /// The drain re-reads each entry's [`DocumentSolid::pending`]; `None`
    /// means the entry was re-seated, dropped or adopted away since it
    /// queued, and its slot is skipped without spending.
    ///
    /// **The pick-bounds rebuild is charged against the same budget**
    /// (the brief's kernel-seat correction): a re-upload leaves the
    /// [`PickBoundsCache`](crate::pick::PickBoundsCache) stale, and its lazy
    /// refill would land the full O(triangles) box build on the next hover
    /// — outside any frame this budget owns. The drain syncs the cache of
    /// every mesh it uploads, charging
    /// [`pick_bounds_sync_charge`](crate::pick::pick_bounds_sync_charge)
    /// (an AABB per triangle, f64 min+max: `12·T` bytes) alongside the mesh
    /// build, so the *first* hover after a re-stride is as cheap as every
    /// later one. TOOL-186's probe is the number that says whether the
    /// build itself needs amortising across frames; until it lands, inside
    /// the budget is where the cost is honest.
    ///
    /// `bounds_sync` is the one other line a host must supply — the same
    /// shape as the upload closure and for the same reason: the drain owns
    /// *when* a pick-bounds rebuild happens (inside the quantum, beside the
    /// upload that makes it stale) but cannot own *how*, because the
    /// retained [`PickMesh`] lives in the boundary's mesh payload
    /// (`GpuMesh`), which the pure kernel must not name. The closure
    /// receives the [`MeshId`] just uploaded and syncs its cache; the pure
    /// side's own tests pass a stub.
    ///
    /// `solids` and `objects` are the sync's own arguments; `meshes`,
    /// `topology`, `tol` likewise. Returns what it did — see
    /// [`DrainReport`].
    #[allow(clippy::too_many_arguments)]
    pub fn drain<M: DrawableMesh>(
        &mut self,
        budget: &mut SyncBudget,
        topology: &Topology,
        tol: &Tolerance,
        meshes: &mut TessCache,
        solids: &mut [DocumentSolid],
        objects: &mut ObjectStore<M>,
        mut upload: impl FnMut(
            &mut ObjectStore<M>,
            &str,
            &MeshData,
            Option<&crate::geometry::GridMesh>,
            Option<crate::pick::PickMesh>,
            Option<crate::pick::GridPick>,
        ) -> MeshId,
        mut bounds_sync: impl FnMut(&mut ObjectStore<M>, MeshId),
    ) -> DrainReport {
        let mut spent = 0u64;
        let mut report = DrainReport::default();
        let mut kept: Vec<usize> = Vec::new();
        // Draining into a fresh list rather than retaining in place: the
        // walk itself decides each slot's fate exactly once, and a
        // `Vec::retain` closure cannot both spend the budget and mutate the
        // entries the budget was spent on (the borrow is the queue's own).
        for index in std::mem::take(&mut self.indices) {
            let entry = match solids.get_mut(index) {
                Some(entry) => entry,
                // The list shrank under the slot — a document reload, which
                // clears this queue with the rest of the session's mesh
                // state; between that and here the slot is simply dead.
                None => continue,
            };
            let Some(pending) = entry.pending else {
                // Re-seated or dropped since it queued: nothing to spend.
                continue;
            };
            // Price the build before paying it: the budget's whole point is
            // deciding *before* the bytes exist, and the [`TessCache`]
            // charge (`60·V + 24·T`, the retained pick copy included) is the
            // honest per-entry figure TOOL-178 prices the heap at. The
            // pick-bounds rebuild is priced with it (`12·T` of AABBs) — both
            // halves land in the same drain.
            let estimate = mesh_charge_estimate(topology, entry.solid, pending.stride);
            let charge = estimate.saturating_add(bounds_sync_charge_estimate(
                topology,
                entry.solid,
                pending.stride,
            ));
            if spent > 0 && spent.saturating_add(charge) > budget.frame_bytes {
                // The quantum is spent and this entry is not the front one
                // any more — keep it, and everything behind it, in order.
                kept.push(index);
                continue;
            }
            // The front entry always runs, even over budget: a solid larger
            // than the quantum must finish some frame or it never draws.
            // `spent > 0` above is what confines the overspend to one entry
            // per drain.
            let origin = meshes.origin();
            let Ok(mesh) = meshes.mesh_with_stride(topology, entry.solid, pending.stride, tol)
            else {
                // Untessellatable: the inline path drops such an entry, and
                // the queue does the same rather than spin on it.
                log::error!(
                    "aurora: {} could not be tessellated; dropping its queued work",
                    entry.label
                );
                entry.pending = None;
                continue;
            };
            let (grid_mesh, pick_mesh, grid_pick) =
                match solid_heightfield_face(topology, entry.solid) {
                    Some((grid, face, flipped)) => {
                        let grid_mesh = crate::geometry::heightfield_grid_mesh(
                            topology,
                            face,
                            pending.stride,
                            false,
                            origin,
                            tol,
                        );
                        // TOOL-226: the pick geometry is the grid itself (shared
                        // with the topology behind its Arc), walked by the DDA —
                        // the strided soup `stride_pick_mesh` built is never
                        // built for a heightfield at all.
                        let pick = crate::pick::GridPick {
                            grid: grid.clone(),
                            stride: pending.stride.get(),
                            flipped,
                        };
                        (Some(grid_mesh), None, Some(pick))
                    }
                    None => (None, Some(crate::pick::PickMesh::from_mesh(mesh)), None),
                };
            let mesh_id = upload(
                objects,
                &entry.label,
                mesh,
                grid_mesh.as_ref(),
                pick_mesh,
                grid_pick,
            );
            spent = spent.saturating_add(charge);
            report.uploaded += 1;
            // Charge the pick-bounds rebuild against the same spend — the
            // lazy refill this preempts is O(triangles) on the pointer
            // path, which no frame budget owns (the brief's kernel seat).
            // The boundary supplies the how: its `GpuMesh` holds the
            // retained copy the cache is built from.
            bounds_sync(objects, mesh_id);
            report.bounds_synced += 1;
            match entry.object {
                Some(object) => {
                    objects.set_object_mesh(object, mesh_id);
                    objects.set_object_placement(object, solid_placement(origin, entry.transform));
                }
                None => {
                    let object = objects.add_object(ObjectDesc {
                        mesh: mesh_id,
                        placement: solid_placement(origin, entry.transform),
                        color: entry.color,
                    });
                    entry.object = Some(object);
                }
            }
            entry.stride = pending.stride;
            entry.pending = None;
        }
        self.indices = kept;
        budget.charged_last_drain = spent;
        report.remaining = self.indices.len();
        report
    }
}

/// The [`TessCache`] charge one entry's build would add — the figure
/// `TOOL-178` prices the heap at (`60·V + 24·T`, the retained pick copy
/// folded in), estimated *before* the mesh exists. For a heightfield the
/// kept walk's own arithmetic ([`fit_stride`]'s, shared with the admission
/// guard); for a flat solid the face-corner counts the topology already
/// knows, which over-price the tessellator's output — fail-closed, the
/// direction a budget must err: it holds work over rather than blow a frame.
fn mesh_charge_estimate(topology: &Topology, solid: SolidId, stride: DisplayStride) -> u64 {
    let (vertices, triangles) = match solid_heightfield_grid(topology, solid) {
        Some(grid) => kept_walk_counts(grid, stride),
        None => flat_face_corner_counts(topology, solid),
    };
    (vertices as u64) * 60 + (triangles as u64) * 24
}

/// The charge the pick-bounds rebuild adds for one entry: one AABB per
/// retained triangle, priced by
/// [`pick_bounds_sync_charge`](crate::pick::pick_bounds_sync_charge). The
/// retained [`PickMesh`] is the strided walk for a heightfield and the flat
/// mesh otherwise — the same two walks [`mesh_charge_estimate`] reads, so a
/// budget never learns the number after paying it.
fn bounds_sync_charge_estimate(topology: &Topology, solid: SolidId, stride: DisplayStride) -> u64 {
    let (_, triangles) = match solid_heightfield_grid(topology, solid) {
        Some(grid) => kept_walk_counts(grid, stride),
        None => flat_face_corner_counts(topology, solid),
    };
    crate::pick::pick_bounds_sync_charge(triangles as u64)
}

/// The stride walk's vertex and triangle counts for `grid` at `stride` —
/// [`fit_stride`]'s own arithmetic, factored so the admission guard, the
/// mesh charge and the bounds charge all price the same walk.
fn kept_walk_counts(
    grid: &crate::kernel::topo::Heightfield,
    stride: DisplayStride,
) -> (usize, usize) {
    let (cols, rows) = grid.dimensions();
    let k = stride.get();
    let kept_i = cols.div_ceil(k) + usize::from((cols - 1) % k != 0);
    let kept_j = rows.div_ceil(k) + usize::from((rows - 1) % k != 0);
    let vertices = kept_i * kept_j;
    // Interior cells each emit two triangles; the boundary clip's fan is
    // priced at the same pair per perimeter cell — `fit_stride`'s
    // few-percent over-estimate, kept here so every consumer of the walk
    // prices it identically.
    let triangles = 2 * kept_i.saturating_sub(1) * kept_j.saturating_sub(1);
    (vertices, triangles)
}

/// A flat solid's vertex/triangle over-count, read from the topology
/// without tessellating: every loop corner of every face. A fan
/// triangulation emits `corners − 2` triangles per loop and the tessellator
/// welds shared corners back together, so both figures are upper bounds —
/// the direction a budget must err.
fn flat_face_corner_counts(topology: &Topology, solid: SolidId) -> (usize, usize) {
    let mut vertices = 0usize;
    let mut triangles = 0usize;
    let Some(solid_ref) = topology.solid(solid) else {
        return (0, 0);
    };
    let Some(shell) = topology.shell(solid_ref.outer()) else {
        return (0, 0);
    };
    for &face in shell.faces() {
        let Some(face_ref) = topology.face(face) else {
            continue;
        };
        for lp in face_ref.loops() {
            let corners = topology.edge_loop(lp).map(|l| l.len()).unwrap_or(0);
            vertices += corners;
            triangles += corners.saturating_sub(2);
        }
    }
    (vertices, triangles)
}

/// Re-tessellate the display mesh of every drawn solid whose camera-chosen
/// stride changed since the mesh on screen was built — the frame hook
/// `TOOL-146` adds, called from the boundary's `sync_scene` before the sync.
///
/// **The trigger is the stride *changing*, and nothing else pays.**
/// Document edits are gated by the stamps the boundary's overlay keys already
/// read (`PERF-1`'s `topology_revision`; an invalidating edit drops the cache
/// entry, which is the stronger signal); camera motion needs no key — a frame
/// whose choices stand still costs one [`choose_stride`] per heightfield
/// solid and no mesh work at all.
///
/// **The per-solid early-out is the brief's O(1).** A solid whose surface
/// set holds no heightfield never pays the error walk: one scan of its
/// shells' face carriers per frame, the drawn list's own data, never a
/// per-triangle topology walk. A document with no heightfield pays that scan
/// and nothing else.
///
/// **The re-tessellation is the heightfield-only path.**
/// [`TessCache::mesh_with_stride`] is a grid re-read against a cache key, not
/// a topology change — `validate_solid`'s callers are untouched, and the
/// exact mesh volumes and exports read is neither seen nor replaced.
///
/// `upload` is [`sync_objects`]'s own contract — the one line a host cannot
/// run — and fires at most once per solid whose stride changed.
///
/// **`outcome` is `TOOL-183`'s quantum gate, `&mut None` to run inline** as
/// the pre-`TOOL-183` hook ran everything. With `Some(indices)` inside, a
/// fired trigger whose charge estimate exceeds
/// [`SyncBudget::FRAME_BYTES`] is held over instead: the entry's
/// [`DocumentSolid::pending`] records the goal stride, its index joins the
/// drain's walk through `indices`, and the mesh on screen — the previous
/// stride's — stays until [`MeshQueue::drain`] replaces it. A change the
/// budget can pay runs inline as before, which is the whole of what a
/// stride-8 re-stride (~4 ms, ~168 MB at the fixture's scale… see
/// [`SyncBudget::FRAME_BYTES`] for why the constant is what it is) is not —
/// the gate is for the adopt-scale payloads.
#[allow(clippy::too_many_arguments)]
pub fn sync_stride_meshes<M: DrawableMesh>(
    policy: &mut StridePolicy,
    topology: &Topology,
    camera: &OrbitCamera,
    viewport_height_px: f64,
    tol: &Tolerance,
    meshes: &mut TessCache,
    solids: &mut [DocumentSolid],
    objects: &mut ObjectStore<M>,
    outcome: &mut Option<MeshOutcome>,
    mut upload: impl FnMut(
        &mut ObjectStore<M>,
        &str,
        &MeshData,
        Option<&crate::geometry::GridMesh>,
        Option<crate::pick::PickMesh>,
        Option<crate::pick::GridPick>,
    ) -> MeshId,
) {
    // A moved origin rescales the device-pixel axis every recorded ratio was
    // measured against, so the states go with the meshes. The entries keep
    // their recorded stride: the sync's rebuild draws exactly that.
    if retarget_origin(topology, solids, meshes) {
        policy.reset_strides();
    }

    let origin = meshes.origin();
    for (entry_index, entry) in solids.iter_mut().enumerate() {
        // The O(1) early-out: the first heightfield carrier in the solid's
        // own face list, or none — asked of the drawn list's own data once
        // per solid per frame. A heightfield-topped solid has exactly one
        // (`validate.rs` caps the carrier at one face), so the first is the
        // grid the display mesh coarsens.
        let Some((grid, face, flipped)) = solid_heightfield_face(topology, entry.solid) else {
            continue;
        };

        // Held over from an earlier trigger: the drain owns this entry's
        // re-mesh now, and the hook must not second-guess it — a fresh
        // `choose_stride` here would compare against a stride the entry is
        // not drawn at and queue a second, contradicting goal.
        if entry.pending.is_some() {
            continue;
        }

        let Some(chosen) = choose_stride(policy, camera, grid, viewport_height_px) else {
            continue;
        };
        let drawn = entry.stride;
        if chosen == drawn {
            continue;
        }

        // The band. Both directions compare the *current* ratio — the drawn
        // mesh's error re-priced at this frame's camera, at the same probe
        // point the choice used — which is what makes the deadband
        // camera-relative: a mesh accepted at one ratio is re-judged at the
        // ratio the camera has moved to, not at the one it was accepted
        // under, so the two transitions can never both be armed by the same
        // frame.
        let per_metre = camera.pixels_per_metre_at(stride_probe_point(grid), viewport_height_px);
        let current_ratio = per_metre
            .map(|ppm| heightfield_stride_error_bound(grid, drawn) * ppm)
            .unwrap_or(0.0);
        let fires = if chosen < drawn {
            // Refining: pay when what is on screen is visibly wrong — its
            // error breaks the band. The error axis is exponential, so this
            // direction needs no further guard: re-reaching the choice below
            // takes a camera move a full `hysteresis` wide in pixels, and a
            // zoom's multiplicative steps are smaller than that.
            current_ratio > policy.threshold_px * policy.hysteresis
        } else {
            // Coarsening: pay only once the drawn mesh's error has fallen a
            // full `hysteresis` *below* the threshold — a refine fires the
            // moment the error crosses `threshold × hysteresis` upward, and
            // this fires only under `threshold / hysteresis`, so between the
            // two sits a ×`hysteresis²` band of ratios where the mesh on
            // screen simply stays: the deadband the ping-pong test pins.
            current_ratio * policy.hysteresis < policy.threshold_px
        };
        if !fires {
            continue;
        }

        // `TOOL-183`'s gate, before any byte is built: a fired trigger whose
        // estimated charge exceeds the frame quantum is held over rather
        // than paid in line. The estimate prices *before* the bytes exist —
        // the budget's whole point — from the same kept-walk arithmetic the
        // drain will charge against. The recorded state moves with the
        // decision, so a held-over change cannot re-fire every frame while
        // it waits; the drain is what re-points the object, and the entry's
        // `stride` moves only there, so what is on screen and what the entry
        // records never disagree.
        if let Some(outcome) = outcome.as_mut() {
            let charge = mesh_charge_estimate(topology, entry.solid, chosen)
                .saturating_add(bounds_sync_charge_estimate(topology, entry.solid, chosen));
            if charge > outcome.budget_bytes {
                entry.pending = Some(PendingMesh { stride: chosen });
                outcome.queued.push(entry_index);
                policy
                    .states
                    .states
                    .insert(entry.solid, StrideState { stride: chosen });
                continue;
            }
        }

        // The trigger fired: re-tessellate at the new stride, re-point the
        // object, and record the choice in the same statement — a mesh
        // uploaded with the state not updated is a re-mesh every frame; a
        // state updated with no mesh is a solid drawn at the wrong stride
        // forever.
        let Ok(mesh) = meshes.mesh_with_stride(topology, entry.solid, chosen, tol) else {
            continue;
        };
        // `TOOL-147`: the smooth-shaded display mesh the object re-points at.
        // `grid` is the same carrier the stride was chosen from, and `chosen`
        // is the walk it re-tessellated at — so the [`GridMesh`] is the same
        // walk's samples, one vertex each, plus `TOOL-231`'s boundary
        // appendix of the cells the loop clips. The flat `mesh` is built only
        // to keep the [`TessCache`] key warm for the exact volume.
        let grid_mesh = Some(crate::geometry::heightfield_grid_mesh(
            topology, face, chosen, false, origin, tol,
        ));
        // `TOOL-226`: the pick geometry is the grid itself — the re-stride
        // replaces both halves of what the object draws and what the pick
        // walks, in the same statement, and the strided soup `TOOL-182`
        // built is never built at all.
        let grid_pick = Some(crate::pick::GridPick {
            grid: grid.clone(),
            stride: chosen.get(),
            flipped,
        });
        let mesh_id = upload(
            objects,
            &entry.label,
            mesh,
            grid_mesh.as_ref(),
            None,
            grid_pick,
        );
        let Some(object) = entry.object else {
            // The first upload is `sync_objects`'s, which runs after this
            // hook and draws the exact mesh the entry records — so a stride
            // change against an entry with no object is adoption ordering,
            // and leaving both untouched keeps one writer per fact.
            continue;
        };
        objects.set_object_mesh(object, mesh_id);
        objects.set_object_placement(object, solid_placement(origin, entry.transform));
        entry.stride = chosen;
        policy
            .states
            .states
            .insert(entry.solid, StrideState { stride: chosen });
    }
    // A solid the document dropped takes its state with it — otherwise an
    // edit session's churn grows the map by one entry per deleted terrain.
    let drawn: BTreeSet<SolidId> = solids.iter().map(|entry| entry.solid).collect();
    policy
        .states
        .states
        .retain(|solid, _| drawn.contains(solid));
}

/// Make the object store match `solids`, re-deriving the render origin first.
///
/// **Meshes are rebuilt; objects are not.** Every uploaded vertex buffer was
/// built against the old origin, so when the origin moves they all go — but
/// *which objects exist* has not changed, and dropping them would invalidate
/// every [`ObjectId`] already handed to JavaScript. So the origin move clears
/// [`ObjectStore::clear_meshes`] only, each surviving object is re-pointed at
/// its new mesh, and the ids outlive the rebuild by construction.
///
/// **The mesh it uploads is the display mesh at the stride the entry records
/// (`TOOL-146`).** [`StridePolicy`] starts every entry at
/// [`DisplayStride::EXACT`], so this is the exact path's own call until
/// [`sync_stride_meshes`] has re-tessellated the solid at a chosen stride and
/// recorded the choice — from then on a rebuild here (a moved origin, a fresh
/// document load) draws the stride the camera chose rather than silently
/// reverting the terrain to full resolution. The wireframe and the pick read
/// the same key, so what is outlined and clickable is what is shaded.
///
/// The loop is therefore over *solids missing a drawable object*, which covers
/// both jobs at once: a freshly pushed solid has no object yet, and a rebuilt
/// one has an object whose mesh went away.
///
/// **`upload` is the one line of this that a host cannot run**, and it is a
/// parameter for exactly that reason (`TOOL-56`): the boundary passes
/// `Scene::upload_mesh` closed over the wgpu device, a test passes one that inserts
/// a stub. Its contract is exactly that method's — *insert one mesh and return
/// its id* — and it is called at most once per solid per sync, never per frame.
/// The store is an argument rather than something the closure captures because
/// this function holds it mutably for the width of the walk; handing it in is
/// what lets the boundary keep using the one method that knows how to upload.
///
/// **The display mirror is refreshed afterwards, over every entry** (`2.3a`).
/// That is a second pass and not a line inside the loop above, because the two
/// answer different questions: the loop asks *does this solid have geometry on
/// the GPU*, and hiding an element changes neither the mesh nor the object nor
/// the [`ObjectId`]. Folded into the loop, a hide would reach the frame only
/// when something unrelated re-tessellated the solid — which is the shape of bug
/// where the model is right and the screen is not.
///
/// **`outcome` is `TOOL-183`'s quantum gate, `&mut None` to run inline** as
/// this pass ran before it. With `Some(indices)` inside, a build whose
/// estimated charge exceeds [`SyncBudget::FRAME_BYTES`] is held over: the
/// entry's [`DocumentSolid::pending`] records the goal, its index joins the
/// drain's walk, and the entry draws **nothing** until [`MeshQueue::drain`]
/// lands it — never a wrong mesh, and the queued state is the explicit
/// `pending` rather than a silent skip (the brief's own rule). Work the
/// budget can pay — every box-scale build — runs inline as before.
#[allow(clippy::too_many_arguments)]
pub fn sync_objects<M: DrawableMesh>(
    topology: &Topology,
    document: &Document,
    tol: &Tolerance,
    meshes: &mut TessCache,
    solids: &mut Vec<DocumentSolid>,
    objects: &mut ObjectStore<M>,
    outcome: &mut Option<MeshOutcome>,
    mut upload: impl FnMut(
        &mut ObjectStore<M>,
        &str,
        &MeshData,
        Option<&crate::geometry::GridMesh>,
        Option<crate::pick::PickMesh>,
        Option<crate::pick::GridPick>,
    ) -> MeshId,
) {
    if retarget_origin(topology, solids, meshes) {
        objects.clear_meshes();
    }
    let mut index = 0;
    while index < solids.len() {
        let entry = solids[index].clone();
        if entry
            .object
            .is_some_and(|object| objects.object_is_drawable(object))
        {
            index += 1;
            continue;
        }
        // Held over from an earlier pass: the drain owns this entry's build
        // now, and this pass must neither build it in line nor queue it a
        // second time. It still falls through to the mirror refresh below,
        // so its visibility and colour track the document while it waits.
        if entry.pending.is_some() {
            index += 1;
            continue;
        }
        // `TOOL-183`'s gate, before any byte is built — the same decision
        // the stride hook makes, at the adopt/rebuild scale: an entry whose
        // estimated charge exceeds the quantum is queued rather than paid
        // inside this call, which is what keeps a 4 s fresh adopt out of
        // the command path the brief measured it on. The quantum compared
        // against is the *gate's own*, so a drain budget the caller sized
        // and this test agree on what "heavy" means.
        if let Some(outcome) = outcome.as_mut() {
            let charge = mesh_charge_estimate(topology, entry.solid, entry.stride).saturating_add(
                bounds_sync_charge_estimate(topology, entry.solid, entry.stride),
            );
            if charge > outcome.budget_bytes {
                solids[index].pending = Some(PendingMesh {
                    stride: entry.stride,
                });
                outcome.queued.push(index);
                index += 1;
                continue;
            }
        }
        // The render origin, read before the cache borrow below: a `Copy`
        // scalar pair the mesh build cannot change.
        let origin = meshes.origin();
        match meshes.mesh_with_stride(topology, entry.solid, entry.stride, tol) {
            Ok(mesh) => {
                // `TOOL-147`: a heightfield solid's display mesh is uploaded
                // as a smooth-shaded [`GridMesh`] — one vertex per kept sample
                // of the stride walk, the shared index buffer keyed by grid
                // shape. The object draws *it* (~3x less upload than the flat
                // `mesh`): the grid covers the whole strided surface, and the
                // flat `mesh` is the pick's and the exact volume's — the two
                // agree on the whole cells, and the boundary-clipped cells'
                // cut corners stay exact per-cell (`TOOL-129`) in the flat
                // mesh the pick reads. `None` for a solid with no heightfield,
                // which is the box case.
                let (grid_mesh, pick_mesh, grid_pick) =
                    match solid_heightfield_face(topology, entry.solid) {
                        Some((grid, face, flipped)) => {
                            // `TOOL-226`: the pick geometry is the grid itself,
                            // shared with the topology behind its Arc and walked
                            // by the DDA — the strided soup `TOOL-182` retained
                            // (`24·V + 12·T` over the kept samples, 8.1 GB at
                            // terrain scale) is never built at all, and neither
                            // is the 6.4 GB bounds cache over it.
                            let grid_mesh = crate::geometry::heightfield_grid_mesh(
                                topology,
                                face,
                                entry.stride,
                                false,
                                origin,
                                tol,
                            );
                            let pick = crate::pick::GridPick {
                                grid: grid.clone(),
                                stride: entry.stride.get(),
                                flipped,
                            };
                            (Some(grid_mesh), None, Some(pick))
                        }
                        // The flat path: the pick copy is the flat mesh itself,
                        // exactly as `GpuMesh::upload` always built it.
                        None => (None, Some(crate::pick::PickMesh::from_mesh(mesh)), None),
                    };
                let mesh_id = upload(
                    objects,
                    &entry.label,
                    mesh,
                    grid_mesh.as_ref(),
                    pick_mesh,
                    grid_pick,
                );
                match entry.object {
                    // Re-point, never re-create: this is the rebuild path and
                    // the handle is the thing being preserved.
                    Some(object) => {
                        objects.set_object_mesh(object, mesh_id);
                    }
                    None => {
                        let object = objects.add_object(ObjectDesc {
                            mesh: mesh_id,
                            placement: solid_placement(meshes.origin(), entry.transform),
                            color: entry.color,
                        });
                        solids[index].object = Some(object);
                    }
                }
                index += 1;
            }
            Err(err) => {
                // Unreachable for anything `extrude` can build — it refuses
                // curved profile edges — so this is a kernel disagreement,
                // not user input. Drop the solid rather than spin on it.
                log::error!(
                    "aurora: {} could not be tessellated: {err}; dropping it",
                    entry.label
                );
                if let Some(object) = entry.object {
                    objects.remove_object(object);
                }
                solids.remove(index);
            }
        }
    }

    // Every entry that has an object, including the ones just created: an
    // object is born [`DisplayMirror::shown`] in [`DEFAULT_COLOR`], and this
    // is what makes a hidden element's object hidden — and an overridden
    // colour its own — before the first frame that could show it otherwise.
    //
    // The placement is refreshed in the same pass, and for a reason the
    // display half does not have: it is *derived from the render origin*
    // ([`solid_placement`]), which the `retarget_origin` above may just have
    // moved. A dragged object whose placement was written once would be
    // correct until the document grew past the origin's threshold and then
    // shift by the whole offset — the failure [`RenderPlacement`] exists to
    // make impossible, arriving through the one door that is not a
    // constructor. Re-deriving from the model-space transform costs a matrix
    // multiply per object per sync, which is per completed command.
    let origin = meshes.origin();
    for entry in solids.iter() {
        let Some(object) = entry.object else {
            continue;
        };
        objects.set_object_display(object, entry.display(document));
        objects.set_object_placement(object, solid_placement(origin, entry.transform));
    }
}

/// Everything the solid overlay producers read, borrowed for the width of one
/// producer call.
///
/// A struct rather than seven parameters repeated twice, and it earns its place
/// twice over: [`Frame::wireframe`] and [`Frame::selection`] take *exactly* the
/// same inputs and differ only in which entries they keep and what colour they
/// use, so the struct is what lets both be one private walk
/// ([`Frame::outline`]) with a predicate — which is in turn what makes "a
/// selected solid's edges belong to one producer" a fact about one loop rather
/// than an agreement between two.
///
/// Borrowed, never owned: it is built from the boundary's `App` fields inside a
/// destructure and dropped at the end of the statement, so nothing here can be
/// a second copy of state that goes stale.
pub struct Frame<'a, M> {
    pub topology: &'a Topology,
    pub tol: &'a Tolerance,
    pub meshes: &'a mut TessCache,
    pub solids: &'a [DocumentSolid],
    pub objects: &'a ObjectStore<M>,
}

impl<M: DrawableMesh> Frame<'_, M> {
    /// Outline every drawn solid with its face-boundary edges — **except the
    /// selected ones, which [`Frame::selection`] owns** (`2.10`). Does not
    /// clear the overlay: the per-frame clear belongs to the composition, so a
    /// producer that returns early cannot leave its last frame on screen.
    ///
    /// The view-mode toggle is the caller's: a producer that consulted a flag
    /// would be a producer that cannot be tested without one.
    pub fn wireframe(&mut self, overlay: &mut OverlayLines, selected: &HashSet<ObjectId>) {
        // A selected solid's edges are [`Frame::selection`]'s, and this skip is
        // the whole of what makes that true (`2.10`). Both producers draw the
        // same lines from the same mesh through the same placement, and the
        // overlay pipelines do not write depth — so drawing them twice is not a
        // z-fight but a blend, and the colour the user sees would be decided by
        // which call the composition happens to make last. One owner, stated
        // here, is a rule that survives a fifth producer being inserted between
        // them.
        //
        // A *set* since `2.12`, which is the widened test `2.10` said this loop
        // would take rather than a second producer. `TOOL-184` made the
        // membership test a set lookup: the slice scan it replaced was O(the
        // selection) per drawn entry per rebuild, so a marquee selecting 1000
        // of 1000 objects was 10⁶ comparisons. The caller builds the set once
        // from the slice it already collects, and the walk below is O(1) per
        // entry.
        self.outline(overlay, WIREFRAME_COLOR, |object| {
            !selected.contains(&object)
        });
    }

    /// Outline every selected solid's edges in [`SELECTION_COLOR`] (`2.10`).
    ///
    /// **The overlay's promised fourth producer, and the answer to "which
    /// object did my click take?"** Before this, a click's only feedback was a
    /// gumball at the object's pivot — which says where the widget is, not what
    /// it is attached to, and in a dense scene those are different questions.
    ///
    /// **[`Frame::wireframe`] filtered to the selection, deliberately** — the
    /// same [`OverlayLines::wireframe`] call over the same cached [`MeshData`],
    /// placed through the same [`solid_placement`], so a selected solid mid-drag
    /// is outlined where its faces are for the reason that function exists. Not
    /// a new pipeline and not a new geometry pass: the mesh is the one
    /// [`sync_objects`] already built this frame.
    ///
    /// **No toggle, unlike the wireframe.** Selection is not a view mode: an
    /// outline that appeared only in wireframe mode would leave the shaded view
    /// — the default one — with no answer at all.
    ///
    /// **Depth-tested, with the wireframe rather than with the gumball.** The
    /// highlight describes model geometry, so a wall in front of it hides it,
    /// exactly as it hides the object itself; `OnTop` is for UI the user aims a
    /// pointer at, and would draw a selected object's silhouette through the
    /// wall standing in front of it.
    ///
    /// The walk is over the entries rather than over the selection so that the
    /// outline is drawn in arena order, exactly once per entry, whatever order
    /// the user clicked in. The selected *curves* are highlighted in
    /// [`draw_curves`] instead of here, and that is not an inconsistency: a
    /// curve's highlight replaces the line it would have drawn anyway rather
    /// than adding one — see there.
    pub fn selection(&mut self, overlay: &mut OverlayLines, selected: &HashSet<ObjectId>) {
        if selected.is_empty() {
            return;
        }
        self.outline(overlay, SELECTION_COLOR, |object| {
            selected.contains(&object)
        });
    }

    /// The one walk both outline producers are: every entry whose object the
    /// frame is actually drawing and `keep` accepts, through the placement
    /// [`sync_objects`] wrote.
    fn outline(
        &mut self,
        overlay: &mut OverlayLines,
        color: [f32; 4],
        keep: impl Fn(ObjectId) -> bool,
    ) {
        // Read before the loop: `meshes.mesh` borrows the cache for as long as
        // the `&MeshData` it returns is alive, and the origin is a `Copy` scalar
        // pair that the loop cannot change.
        let origin = self.meshes.origin();
        for entry in self.solids {
            // Only what the frame is actually drawing, asked through the one
            // predicate that answers that question: `object_is_drawn` is false
            // for the window between `clear_meshes` and the re-upload *and* for
            // an element the document hides, and it agrees with `draw_order` by
            // construction rather than by repeating its condition.
            //
            // This asked `object_is_drawable` until `2.3a`, under a comment
            // claiming that was "the same test `draw_order` applies". True when
            // `0.8b` wrote it, false the moment `2.3` made `draw_order`
            // visibility-aware: a hidden solid was then shaded by nothing and
            // outlined here, a wireframe ghost of an object that is not on
            // screen. `object_is_drawable` is deliberately *not* visibility-aware
            // — it is `sync_objects`' "already set up" test, and inverting that
            // would re-upload a hidden mesh every sync — so the fix belongs to
            // this caller, not to it.
            let Some(object) = entry
                .object
                .filter(|&object| self.objects.object_is_drawn(object))
            else {
                continue;
            };
            if !keep(object) {
                continue;
            }
            // A cache hit for every solid that reached here: `sync_objects`
            // built this mesh and dropped the solid outright if it could not.
            // Skipped rather than logged because this runs once a frame, and a
            // producer that fills the console at 60 Hz costs more than the
            // missing lines.
            //
            // `TOOL-181`: fetched by the entry's DISPLAY key — the stride the
            // frame is actually drawing, which `sync_objects` uploaded this
            // mesh under — not the exact key. Asking for the exact mesh here
            // built the full terrain mesh (4.03 GB at the 8192² Stockholm
            // fixture) on the single most frequent architect interaction — a
            // click selecting the ground — even while the display path drew
            // the strided one. For a solid whose recorded stride is
            // [`DisplayStride::EXACT`] this call is the exact fetch it always
            // was (the two keys are one), and the outline draws over the
            // displayed geometry either way — which is what the user sees.
            let Ok(mesh) =
                self.meshes
                    .mesh_with_stride(self.topology, entry.solid, entry.stride, self.tol)
            else {
                continue;
            };
            // `TOOL-180`: a heightfield-topped solid's wireframe is its
            // kept-sample walk's, not `MeshData::edges()`'s — the walk's
            // perimeter is O(kept) and carries no HashMap over three keys per
            // triangle, whose transient is ~10 GB on an exact terrain mesh
            // for a ~131 k-segment output. The pair names the walk the flat
            // mesh was built from: the grid the carrier holds and
            // `entry.stride`, the stride the entry is drawn at — the display
            // key the fetch above (`TOOL-181`) fetched this same mesh by.
            // `None` keeps the general path for every other solid.
            let heightfield =
                solid_heightfield_grid(self.topology, entry.solid).map(|grid| (grid, entry.stride));
            overlay.wireframe(
                mesh,
                heightfield,
                // The same derivation `sync_objects` wrote into the object, from
                // the same model-space transform: a dragged solid's outline
                // moves with its shaded faces, and there is one place that knows
                // how ([`solid_placement`]).
                solid_placement(origin, entry.transform),
                color,
                // Occluded by the solids in front of it: a wireframe that shows
                // through walls reads as an x-ray of the model rather than as an
                // outline of it.
                OverlayDepth::Tested,
            );
        }
    }
}

/// The curves the scene walks may show: every drawn curve **minus the ones a
/// recipe holds as its profile** (`TOOL-266`).
///
/// `7.0`'s only [`ProfileSource`](crate::model::ProfileSource) names a drawn
/// curve, and `boxes.rs` spends one deliberately — the footprint stays in the
/// document, which is where `7.2`'s codec finds it and where the recipe's
/// profile resolves. But the recipe's solid is already the shape the curve
/// traces, so drawing the curve alongside it is a ghost outline under its own
/// solid — linework the user never drew — and a pick or marquee that reaches
/// it offers a `Delete` that strands the recipe against
/// [`RegenError::MissingCurve`](crate::model::RegenError::MissingCurve).
///
/// **This is the second half of the one predicate `curve_is_drawn` is.** The
/// draw, pick, marquee and Delete walks do not read it directly: the pick and
/// marquee live in `wasm_api`, which this crate cannot filter from (invariant
/// 1), so the agreement is kept the way `curve_is_drawn` keeps it — every
/// walk filters `document.curves()` through the same predicate, and this
/// helper is the one thing added to that predicate's `&&`. `TOOL-272`'s
/// `curve_is_stale` is the third: same `&&`, same walks, hidden the same way
/// — a contour the Site's terrain moved out from under is unreachable
/// exactly where the new terrain is drawn. The recipe side stays in the model
/// by design, exactly like the Site-parentage half: skipping here rather than
/// deleting is what lets `replace_recipe` re-sweep and `7.2` round-trip.
///
/// An id-set rather than a `curve_is_scene_drawn(id)` predicate on
/// `Document` because the walks want the filtered **list**: collecting the
/// held ids once turns each walk into one pass over the curves minus a set
/// lookup, where a per-id predicate would re-walk the element arena per
/// curve. One scan per frame, not per curve per walk — the recipe set of a
/// whole document is a handful of ids, and `BTreeSet::contains` prices it.
///
/// **D12 — the extension is a *shown* recipe-held curve.** A "show the
/// recipe's footprint" toggle (the day the ObjectPanel edits the profile
/// itself) lands as a second walk over this same set with a style of its
/// own, not as a change to this filter: the set is the fact "a recipe holds
/// this curve", and which walks hide behind it is the caller's choice.
pub fn scene_curves(document: &Document) -> impl Iterator<Item = (DrawnCurveId, &DrawnCurve)> {
    let held: BTreeSet<DrawnCurveId> = document
        .elements()
        .filter_map(|(_, element)| {
            element
                .recipe()
                .map(|recipe| recipe.profile())
                .map(|crate::model::ProfileSource::Curve { outer }| outer)
        })
        .collect();
    document.curves().filter(move |(id, _)| !held.contains(id))
}

/// Draw every curve the scene shows, as its segments (`3.8`), the selected
/// ones in [`SELECTION_COLOR`] (`2.10`).
///
/// **Read from the document every frame, which is what makes undo work here.**
/// A drawn curve has been a document object since `3.5`, so it is in the
/// `Snapshot` the ring restores; a producer that read it once and cached would
/// have to be told about undo, load and `newDocument` separately. There is no
/// toggle either, unlike the wireframe: a curve is not a view mode, it is a
/// thing the user drew and can save.
///
/// Depth-**tested**, with the wireframe rather than with the preview: a curve is
/// model geometry, so a wall in front of it hides it. An overlay that showed
/// through would read as an x-ray of the model — the reason [`Frame::wireframe`]
/// gives — and the exception `OnTop` exists for is UI a user has to be able to
/// grab.
///
/// **The selected curve is the same loop with one comparison in it** (`2.10`),
/// not a producer of its own, and the difference is one line per segment against
/// two: a curve highlighted elsewhere would be drawn twice at identical
/// coordinates, in a pipeline that does not write depth, so both copies survive
/// and the visible colour becomes an artefact of submission order. Replacing the
/// colour is the only form of this that cannot double-draw. It is also the more
/// urgent half of the row: a selected solid at least shows a gumball, while
/// before this a selected curve looked exactly like an unselected one — the
/// click landed, `Delete` removed it, and nothing on screen had said which.
///
/// The walk is [`scene_curves`], not `Document::curves` (`TOOL-266`): a curve
/// a recipe holds as its profile is already drawn, as the solid the recipe
/// sweeps — a second copy of it here is a ghost outline under its own solid,
/// and the pick and marquee walks read the same list so no click can reach it.
pub fn draw_curves(
    overlay: &mut OverlayLines,
    document: &Document,
    origin: RenderOrigin,
    selected: &[DrawnCurveId],
) {
    // The contour index settings (`TOOL-175`), read once: a contour whose
    // level is a multiple of `every · interval` is an index contour and draws
    // heavier. The weight is derived from each curve's own z at draw time —
    // contours are minted level-constant by construction
    // (`contour.rs`'s seam), so the level is read off any corner.
    let (index_every, index_interval) = document.contour_index();
    let index_band = index_every as f64 * index_interval;
    for (id, curve) in scene_curves(document) {
        // A contour parented to a hidden Site is not drawn (`TOOL-142`):
        // `curve_is_drawn` is the one predicate the draw, pick, marquee and
        // frame walks share, so a hidden Site's contours vanish exactly where
        // the Site's own solid does. Skipping here rather than deleting is
        // what lets `Show` bring them back.
        if !document.curve_is_drawn(id) {
            continue;
        }
        // Nor is a contour the Site's terrain has moved out from under
        // (`TOOL-272`): the treatment decision this row records is **hide
        // outright**, the same shape `TOOL-142` gave a hidden Site's contours
        // — the pick and marquee walks take the same list through the same
        // predicate (the `wasm_api` half this crate cannot filter from), so a
        // contour the user cannot see is one no click can mean. `validate`
        // still reports it (`TOOL-196`'s `StaleContour`), which is where the
        // information a plain hide would lose lives; the dimmed-badge
        // alternative was rejected on the brief's own consistency rule — a
        // contour visible *as stale* must not silently frame, and a
        // frame-excluded badge over a Site the user is looking at reads as
        // linework that lost its bounds. Skipping here rather than deleting
        // is what lets a re-minted contour come back: derived data is never
        // swept on read.
        if document.curve_is_stale(id) {
            continue;
        }
        // Irrefutable today, and deliberately written so that the day
        // `DrawnCurve::Arc` is minted this stops compiling: an arc drawn as
        // its defining polygon is the silent wrongness the enum exists to
        // prevent, and chording one belongs to whoever adds the variant.
        let DrawnCurve::Polyline(polyline) = curve;

        // The whole of the selection half here (`2.10`), over the set `2.12`
        // widened it to. Membership by id, so a stale handle — one held across
        // an undo or a load — highlights nothing rather than whichever curve
        // took the slot (invariant 7). Per curve rather than per segment: every
        // segment of one curve is one selection.
        let color = if selected.contains(&id) {
            SELECTION_COLOR
        } else {
            CURVE_COLOR
        };

        // Index contour (`TOOL-175`): heavier, drawn as the segment plus a
        // second stroke offset perpendicular to it in plan. `LineList` has no
        // line width (WebGPU), so weight is a parallel stroke, not a GPU knob.
        // The read is from the curve's own level: every corner of one contour
        // is at one level, so the first corner answers for the chain. An
        // authored polyline that happens to be level-constant at a multiple of
        // the band reads heavy too — the same honesty `sections` accepts: the
        // draw is a *view* of level-constant curves, not a per-curve mark.
        let index = index_band > 0.0 && !polyline.points().is_empty() && {
            let level = polyline.points()[0].z;
            // A multiple of the band, tested by the distance to the
            // nearest multiple — robust to the wrap-around at fract == 1
            // (a level a hair under the next multiple reads as that
            // multiple), and scaled so a 1e4 m site elevation still reads
            // right where an absolute epsilon would not.
            level.is_finite()
                && (level / index_band)
                    .round()
                    .mul_add(index_band, -level)
                    .abs()
                    < 1.0e-6 * index_band
        };
        // The perpendicular offset, in plan, that makes the second stroke read
        // as one heavier line rather than a double line: a fraction of a
        // millimetre, far under the tolerance and far under a pixel at any
        // readable zoom, so the two strokes fuse on screen. Along the curve's
        // own plane normal projected into plan; `None` for a vertical chain,
        // which has no plan direction and draws a single stroke.
        let offset = index.then(|| contour_index_offset(polyline)).flatten();

        // A plain loop over the one definition of the curve's segments,
        // closing side included (`2.4`, folding `IDEA-164`). The wrap-around
        // used to be restated here, in a wasm-gated body no runner compiles
        // (D40), where dropping it would have drawn three sides of every
        // rectangle on a green board; `Polyline::segments` states it once, and
        // `a_closed_polyline_draws_its_closing_side` below is the frame-level
        // pin `TOOL-56` owed that idea row.
        for (start, end) in polyline.segments() {
            // Model space to render space, subtracted exactly once and by the
            // caller: `OverlayLines` takes render coordinates and never offsets
            // them itself (invariant 3, and `geometry/mod.rs` says so at
            // length). A curve is stored in absolute model coordinates, so
            // unlike a mesh straight from `kernel::tess` it has not been through
            // this yet.
            overlay.line(
                origin.to_render(start),
                origin.to_render(end),
                color,
                OverlayDepth::Tested,
            );
            // The heavier second stroke, offset in model space before the
            // render conversion so the offset is a model distance, not a
            // render-space one (invariant 3: only the conversion is applied
            // here, and it is linear).
            if let Some(step) = offset {
                overlay.line(
                    origin.to_render(start + step),
                    origin.to_render(end + step),
                    color,
                    OverlayDepth::Tested,
                );
            }
        }
    }
}

/// The plan-projected perpendicular offset for an index contour's second
/// stroke (`TOOL-175`). Derived from the curve's own segments: the average
/// plan direction of the polyline, turned 90° in plan and scaled to the
/// sub-millimetre weight. `None` for a degenerate curve with no plan
/// direction (a perfectly vertical chain), which draws a single stroke.
fn contour_index_offset(polyline: &crate::model::Polyline) -> Option<DVec3> {
    // The weight: a quarter of a millimetre — readable as a heavier line at
    // architectural zoom, and far under `Tolerance::linear` (a tenth of a
    // millimetre) is *not* the argument here, because this is a screen
    // gesture, not a measurement: the two strokes must sit close enough to
    // read as one line, not far enough apart to be two.
    const WEIGHT: f64 = 2.5e-4;
    let mut direction = DVec3::ZERO;
    for (start, end) in polyline.segments() {
        let d = end - start;
        // Only the plan component decides the perpendicular; a vertical
        // segment has no plan direction to turn.
        let plan = DVec3::new(d.x, d.y, 0.0);
        if plan.length_squared() > 0.0 {
            direction += plan;
        }
    }
    let length = direction.length();
    if length <= 0.0 {
        return None;
    }
    let direction = direction / length;
    // 90° anticlockwise in plan (Z-up, right-handed): (-dy, dx, 0).
    let perpendicular = DVec3::new(-direction.y, direction.x, 0.0);
    Some(perpendicular * WEIGHT)
}

// ---------------------------------------------------------------------------
// Contour labels (`TOOL-175`): elevation text as vector strokes.
//
// There is no text pipeline: WebGPU's `LineList` draws lines, and the chrome
// is thin by invariant 6, so elevation text is minted as line segments from a
// tiny vector stroke-font, in the same overlay as the contours it labels.
// This is the brief's "the app's existing text/path producer": the only path
// producer is the overlay, and a label is a path that happens to read as a
// number. A label is *not* a new curve type — nothing here enters the
// document or the `DrawnCurve` enum; it is drawn text, placed in plan beside
// a picked contour.
// ---------------------------------------------------------------------------

/// The stroke definition of one glyph: unit-space line segments in a 1×2 box
/// (x right, y up), which `stroke_text` places at the text size.
///
/// A deliberately tiny face — digits, a minus, a point and a space, the whole
/// of an elevation number — kept small so the honest reading of a label is
/// "drawn text", not "a font". Each segment is `(x0, y0, x1, y1)` in the
/// glyph box; the alphabet is the digits and the two signs an elevation
/// needs, nothing more.
type Glyph = &'static [(f64, f64, f64, f64)];

/// The glyph for one character, or `None` for one the face does not carry
/// (which `stroke_text` skips rather than drawing wrong).
fn glyph(c: char) -> Option<Glyph> {
    // Unit box: x in [0, 1], y in [0, 2]. A digit is drawn in the lower half
    // plus ascender, reading like a simplex/single-stroke engineering digit.
    let strokes: Glyph = match c {
        '0' => &[
            (0.0, 0.0, 1.0, 0.0),
            (1.0, 0.0, 1.0, 2.0),
            (1.0, 2.0, 0.0, 2.0),
            (0.0, 2.0, 0.0, 0.0),
        ],
        '1' => &[(0.5, 0.0, 0.5, 2.0)],
        '2' => &[
            (0.0, 2.0, 1.0, 2.0),
            (1.0, 2.0, 1.0, 1.0),
            (1.0, 1.0, 0.0, 1.0),
            (0.0, 1.0, 0.0, 0.0),
            (0.0, 0.0, 1.0, 0.0),
        ],
        '3' => &[
            (0.0, 2.0, 1.0, 2.0),
            (1.0, 2.0, 1.0, 1.0),
            (1.0, 1.0, 0.4, 1.0),
            (1.0, 1.0, 1.0, 0.0),
            (1.0, 0.0, 0.0, 0.0),
        ],
        '4' => &[
            (0.0, 2.0, 0.0, 1.0),
            (0.0, 1.0, 1.0, 1.0),
            (1.0, 2.0, 1.0, 0.0),
        ],
        '5' => &[
            (1.0, 2.0, 0.0, 2.0),
            (0.0, 2.0, 0.0, 1.0),
            (0.0, 1.0, 1.0, 1.0),
            (1.0, 1.0, 1.0, 0.0),
            (1.0, 0.0, 0.0, 0.0),
        ],
        '6' => &[
            (1.0, 2.0, 0.0, 2.0),
            (0.0, 2.0, 0.0, 0.0),
            (0.0, 0.0, 1.0, 0.0),
            (1.0, 0.0, 1.0, 1.0),
            (1.0, 1.0, 0.0, 1.0),
        ],
        '7' => &[(0.0, 2.0, 1.0, 2.0), (1.0, 2.0, 0.0, 0.0)],
        '8' => &[
            (0.0, 0.0, 1.0, 0.0),
            (1.0, 0.0, 1.0, 2.0),
            (1.0, 2.0, 0.0, 2.0),
            (0.0, 2.0, 0.0, 0.0),
            (0.0, 1.0, 1.0, 1.0),
        ],
        '9' => &[
            (1.0, 1.0, 0.0, 1.0),
            (0.0, 1.0, 0.0, 2.0),
            (0.0, 2.0, 1.0, 2.0),
            (1.0, 2.0, 1.0, 0.0),
        ],
        '-' => &[(0.0, 1.0, 1.0, 1.0)],
        '.' => &[(0.4, 0.0, 0.6, 0.0)],
        '+' => &[(0.0, 1.0, 1.0, 1.0), (0.5, 0.5, 0.5, 1.5)],
        ' ' => &[],
        _ => return None,
    };
    Some(strokes)
}

/// Lay `text` out as line segments in plan at `height` metres, its baseline
/// starting at `at` (model space, the z of which is kept), reading along +X.
/// The strokes are appended to `overlay` in `color`, depth-tested like the
/// contour they label.
///
/// This is the label producer the brief names: elevation text minted beside a
/// picked contour polyline, reading the level off the chain
/// ([`crate::kernel::ops::contour::ContourChain::level`]), placed in plan.
/// The text is a number — the elevation in the document's display unit — and
/// the face carries exactly what a number needs, no more.
pub fn draw_contour_label(
    overlay: &mut OverlayLines,
    origin: RenderOrigin,
    at: DVec3,
    height: f64,
    text: &str,
    color: [f32; 4],
) {
    // The advance per glyph: the unit box is 1 wide, and a half-box of
    // tracking keeps digits from touching. The height is the glyph box's 2
    // units, so the scale is height / 2.
    let scale = height / 2.0;
    let advance = 1.5 * scale;
    let mut pen = at;
    for c in text.chars() {
        let Some(strokes) = glyph(c) else {
            // A character the face does not carry is skipped: the elevation
            // digits and signs always land, and anything else is not part of
            // the number.
            pen.x += advance;
            continue;
        };
        for &(x0, y0, x1, y1) in strokes {
            let a = DVec3::new(pen.x + x0 * scale, pen.y + y0 * scale, pen.z);
            let b = DVec3::new(pen.x + x1 * scale, pen.y + y1 * scale, pen.z);
            overlay.line(
                origin.to_render(a),
                origin.to_render(b),
                color,
                OverlayDepth::Tested,
            );
        }
        pen.x += advance;
    }
}

/// The label one `ContourLabel` run minted (`TOOL-262`): where it is drawn and
/// what it says, carried from the tool that resolved the pick to the app's
/// overlay and its report.
///
/// **A struct the tool hands over and nothing more** — it carries no document
/// handle, because it is *drawn annotation*, minted fresh per run and never a
/// saved entity (the brief: not a `DrawnCurve::Text` variant, not a document
/// object). The document's undo ring therefore never sees it, which is `D48`'s
/// rule read at the label: a label is not in the ring for the same reason the
/// contour index settings are not in the ring as geometry — it is a view
/// artefact of a pick, not model state.
#[derive(Clone, Debug, PartialEq)]
pub struct ContourLabel {
    /// Where the text's baseline starts, in model space — the picked point on
    /// the contour. Kept in f64 model space (invariant 2); the render-origin
    /// conversion happens at the draw, once.
    pub at: DVec3,
    /// The glyph-box height in metres.
    pub height: f64,
    /// The elevation, formatted in the document's display unit (digits, signs,
    /// a point — exactly what the stroke face carries).
    pub text: String,
}

/// The text one label prints: the level in the display unit, formatted the way
/// `format_length` already formats a typed elevation (`commands.rs#fn
/// format_length`), minus the unit suffix the stroke face cannot draw — and to
/// `decimals` decimal places, the document's label style (`TOOL-264`).
///
/// **Composed here rather than by the tool**, for the seam's own reason: the
/// tool knows the level and the unit, and the *string* is the producer's
/// contract — the face carries digits and signs and nothing else, so a label
/// composed anywhere else could smuggle a character the face skips into the
/// middle of a number. Trailing zeros trimmed is `format_length`'s rule and
/// reads the same beside a typed `Level` answer; `decimals` 3 is what it used
/// before the setting existed, and 0 is a whole-number elevation.
pub fn contour_label_format(level: f64, unit: crate::model::Unit, decimals: u8) -> String {
    let value = unit.convert_from_metres(level, 1);
    // Negative zero reads as the datum, not a sign (`format_length`'s rule).
    let value = if value == 0.0 { 0.0 } else { value };
    let decimals = usize::from(decimals);
    let text = format!("{value:.decimals$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The entry an [`ObjectId`] names, or `None` when the handle no longer names a
/// drawn solid.
///
/// **The one resolution every selection read goes through**, which is what makes
/// a stale selection harmless: an `ObjectId` is generational (invariant 7), so a
/// handle held across a `clearObjects`, an undo or a load resolves to nothing
/// here rather than to whatever took its slot. A search rather than a map,
/// because a selection is a handful of objects while the entry list is a
/// document's worth: the cost is linear in the thing that is small.
pub fn entry_for(solids: &[DocumentSolid], object: ObjectId) -> Option<&DocumentSolid> {
    solids.iter().find(|entry| entry.object == Some(object))
}

/// Whether any entry is drawn by `object` — the liveness test
/// `App::prune_selection` applies to every selected handle.
///
/// **Liveness, not visibility**, and the distinction is load-bearing:
/// `object_is_drawn` is false for the window between `clear_meshes` and the
/// re-upload, which is exactly where a resync prunes from, so pruning on
/// visibility would empty the selection on every undo.
pub fn holds_object(solids: &[DocumentSolid], object: ObjectId) -> bool {
    entry_for(solids, object).is_some()
}

/// The eight corners of one entry's bounds in **model** space, its drag
/// transform applied. `None` for a solid the topology cannot bound.
///
/// Shared by the gumball's pivot (`App::selection_bounds`) and the marquee walk
/// so that the widget and the rectangle agree about where an object is while a
/// drag is previewing it.
///
/// **Eight corners through the transform, not two.** Transforming `min` and
/// `max` alone is right only for a translation: a rotated box's extremes are not
/// the images of the old extremes, so the two-corner shortcut puts the widget
/// off-centre the moment anything is turned, and does it silently.
pub fn entry_corners(topology: &Topology, entry: &DocumentSolid) -> Option<[DVec3; 8]> {
    let (min, max) = solid_bounds(topology, entry.solid)?;
    let corners = [
        DVec3::new(min.x, min.y, min.z),
        DVec3::new(max.x, min.y, min.z),
        DVec3::new(min.x, max.y, min.z),
        DVec3::new(max.x, max.y, min.z),
        DVec3::new(min.x, min.y, max.z),
        DVec3::new(max.x, min.y, max.z),
        DVec3::new(min.x, max.y, max.z),
        DVec3::new(max.x, max.y, max.z),
    ];
    Some(corners.map(|corner| entry.transform.transform_point3(corner)))
}

#[cfg(test)]
mod tests {
    use super::*;

    use glam::Vec3;

    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::model::ElementClass;

    /// A mesh the host can hold: the two questions [`DrawableMesh`] asks,
    /// answered from the [`MeshData`] the tessellator produced.
    ///
    /// `scene.rs`'s `GpuMesh` answers the same two from an uploaded buffer, so
    /// every store predicate below behaves exactly as it does at the boundary —
    /// which is what makes these tests about the producers rather than about the
    /// stub.
    #[derive(Clone, Debug)]
    struct StubMesh {
        indices: u32,
        min: Vec3,
        max: Vec3,
    }

    impl DrawableMesh for StubMesh {
        fn index_count(&self) -> u32 {
            self.indices
        }

        fn bounds(&self) -> (Vec3, Vec3) {
            (self.min, self.max)
        }
    }

    /// The upload closure [`sync_objects`] takes, with the GPU left out: it
    /// records exactly what the real one would have uploaded, and inserts it
    /// where `Scene::upload_mesh` inserts the real thing. The [`GridMesh`] half
    /// (`TOOL-147`) rides the same insert on the real path; the stub answers
    /// [`DrawableMesh`] from the flat mesh alone, which is the half every
    /// predicate below reads — and it records the [`PickMesh`] it was handed,
    /// which is the half `TOOL-182`'s assertions read.
    fn upload(
        objects: &mut Store,
        _label: &str,
        mesh: &MeshData,
        _grid: Option<&crate::geometry::GridMesh>,
        pick: Option<crate::pick::PickMesh>,
        grid_pick: Option<crate::pick::GridPick>,
    ) -> MeshId {
        let (min, max) = mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO));
        LAST_PICK.with(|slot| slot.replace(Some((pick, grid_pick))));
        objects.insert_mesh(StubMesh {
            indices: u32::try_from(mesh.indices.len()).expect("a fixture mesh is small"),
            min,
            max,
        })
    }

    thread_local! {
        /// The pick geometry the last [`upload`] was handed — the stub's
        /// record of what would have been retained: the soup, the grid pick,
        /// or (`TOOL-226`, for a heightfield) **no soup and the grid**.
        static LAST_PICK: std::cell::RefCell<
            Option<(Option<crate::pick::PickMesh>, Option<crate::pick::GridPick>)>,
        > = const { std::cell::RefCell::new(None) };
    }

    /// The pick geometry the last stub upload retained, taken (leaving `None`).
    fn take_pick() -> Option<(Option<crate::pick::PickMesh>, Option<crate::pick::GridPick>)> {
        LAST_PICK.with(|slot| slot.take())
    }

    type Store = ObjectStore<StubMesh>;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A box `size` metres on a side with its lower corner at `at`, built by the
    /// real extrusion so a failing producer test cannot be blamed on a
    /// hand-assembled shell.
    fn box_at(topology: &mut Topology, at: DVec3, size: f64, feature: u32) -> SolidId {
        let ring = [
            at,
            at + DVec3::X * size,
            at + DVec3::new(size, size, 0.0),
            at + DVec3::Y * size,
        ];
        extrude(
            topology,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * size,
            FeatureId::new(feature),
            &tol(),
        )
        .expect("a closed square footprint extrudes")
    }

    /// A document holding one wall element over one box, and the topology that
    /// box lives in — the smallest state every function here is about.
    fn one_wall() -> (Topology, Document, SolidId, ElementId) {
        let mut topology = Topology::new();
        let solid = box_at(&mut topology, DVec3::ZERO, 2.0, 1);
        let mut document = Document::new();
        let element = document.add_element(ElementClass::Wall);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("a wall may carry a solid");
        (topology, document, solid, element)
    }

    /// Adopt and sync in the order `App::adopt_document_solids` does, so a test
    /// that is about the drawn state gets the drawn state.
    fn adopt_and_sync(
        topology: &Topology,
        document: &Document,
        solids: &mut Vec<DocumentSolid>,
        objects: &mut Store,
        meshes: &mut TessCache,
    ) {
        adopt_document_solids(document, solids, objects);
        sync_objects(
            topology,
            document,
            &tol(),
            meshes,
            solids,
            objects,
            &mut None,
            upload,
        );
    }

    fn cache() -> TessCache {
        TessCache::new(RenderOrigin::ZERO)
    }

    // --- the adoption scan --------------------------------------------------

    #[test]
    fn an_element_with_a_solid_becomes_exactly_one_entry() {
        let (_topology, document, solid, element) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();

        adopt_document_solids(&document, &mut solids, &mut objects);

        assert_eq!(solids.len(), 1, "one element referencing one solid");
        assert_eq!(solids[0].solid, solid);
        assert_eq!(solids[0].element, element);
        assert_eq!(
            solids[0].object, None,
            "the scan does not tessellate, so nothing is drawn yet"
        );
    }

    #[test]
    fn two_elements_over_one_solid_are_drawn_once() {
        let (_topology, mut document, solid, _) = one_wall();
        let second = document.add_element(ElementClass::Slab);
        document
            .element_mut(second)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("a slab may carry a solid");

        let mut solids = Vec::new();
        let mut objects = Store::new();
        adopt_document_solids(&document, &mut solids, &mut objects);

        assert_eq!(
            solids.len(),
            1,
            "keying by solid is what stops one shape being drawn twice"
        );
        assert_eq!(
            solids[0].element, second,
            "the last element in arena order wins the entry, label and display together"
        );
    }

    #[test]
    fn the_scan_is_idempotent() {
        let (_topology, document, _, _) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();

        adopt_document_solids(&document, &mut solids, &mut objects);
        let first = solids.clone();
        adopt_document_solids(&document, &mut solids, &mut objects);

        assert_eq!(solids.len(), first.len());
        assert_eq!(solids[0].solid, first[0].solid);
        assert_eq!(solids[0].element, first[0].element);
    }

    #[test]
    fn an_element_that_stops_referencing_its_solid_takes_its_object_with_it() {
        let (topology, mut document, _, element) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);
        let object = solids[0].object.expect("the sync drew it");
        assert_eq!(objects.object_count(), 1);

        document
            .element_mut(element)
            .expect("still there")
            .set_solid(None)
            .expect("clearing a solid is allowed");
        adopt_document_solids(&document, &mut solids, &mut objects);

        assert!(solids.is_empty(), "nothing in the document names it");
        assert_eq!(
            objects.object_count(),
            0,
            "an object nothing can name is a shape no edit could ever reach"
        );
        assert!(!objects.object_is_drawable(object));
    }

    #[test]
    fn a_re_seated_element_handle_follows_the_document() {
        // The `2.3a` case: the entry survives, but the element it names is a
        // different handle than the one it was pushed with.
        let (_topology, mut document, solid, first) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        adopt_document_solids(&document, &mut solids, &mut objects);
        assert_eq!(solids[0].element, first);

        let second = document.add_element(ElementClass::Column);
        document
            .element_mut(second)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("a column may carry a solid");
        adopt_document_solids(&document, &mut solids, &mut objects);

        assert_eq!(
            solids[0].element, second,
            "the scan re-seats the handle rather than trusting the one it stored"
        );
    }

    // --- the display mirror -------------------------------------------------

    #[test]
    fn a_hidden_element_is_not_drawn_and_a_shown_one_is() {
        let (topology, mut document, _, element) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);
        let object = solids[0].object.expect("the sync drew it");
        assert!(objects.object_is_drawn(object));

        document
            .element_mut(element)
            .expect("still there")
            .set_visible(false);
        sync_objects(
            &topology,
            &document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            upload,
        );

        assert!(
            !objects.object_is_drawn(object),
            "hiding an element must reach the frame without re-tessellating it"
        );
        assert!(
            objects.object_is_drawable(object),
            "and without dropping the mesh, or the next unhide re-uploads"
        );
    }

    #[test]
    fn an_entry_naming_a_dead_element_is_drawn_shown_in_its_seed_colour() {
        let (_topology, document, solid, _) = one_wall();
        let orphan = DocumentSolid {
            pending: None,
            solid,
            stride: DisplayStride::EXACT,
            label: "IfcWall".to_owned(),
            color: DEFAULT_COLOR,
            object: None,
            transform: DAffine3::IDENTITY,
            element: Document::new().add_element(ElementClass::Wall),
        };
        // A handle from another document resolves to nothing here — the defect
        // the fallback exists to make visible rather than silent.
        assert_eq!(
            orphan.display(&document),
            DisplayMirror::shown(DEFAULT_COLOR)
        );
    }

    // --- the sync -----------------------------------------------------------

    #[test]
    fn a_synced_entry_gets_one_object_and_keeps_it_across_a_resync() {
        let (topology, document, _, _) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);
        let object = solids[0].object.expect("the sync drew it");

        sync_objects(
            &topology,
            &document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            upload,
        );

        assert_eq!(objects.object_count(), 1, "a second sync uploads nothing");
        assert_eq!(
            solids[0].object,
            Some(object),
            "the handle JavaScript holds must outlive every rebuild"
        );
    }

    #[test]
    fn a_moved_render_origin_rebuilds_meshes_and_preserves_object_ids() {
        // The rebuild `2.1` exists for: the document grows past a
        // `RenderOrigin::GRID` cell, every uploaded vertex buffer is stale, and
        // the `ObjectId` JavaScript already holds must survive it anyway.
        let (mut topology, mut document, _, _) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);
        let first = solids[0].object.expect("the sync drew it");
        assert_eq!(
            meshes.origin(),
            RenderOrigin::ZERO,
            "a document at the origin"
        );

        let far = DVec3::new(8000.0, 8000.0, 0.0);
        let solid = box_at(&mut topology, far, 2.0, 2);
        let element = document.add_element(ElementClass::Wall);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("a wall may carry a solid");
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);

        assert_ne!(
            meshes.origin(),
            RenderOrigin::ZERO,
            "the second solid is far enough out to move the render origin"
        );
        assert_eq!(objects.object_count(), 2);
        let survivor = entry_for(&solids, first).expect("the first entry is still drawn");
        assert_eq!(
            survivor.object,
            Some(first),
            "the rebuild re-points objects at new meshes; it does not re-create them"
        );
        for entry in &solids {
            let object = entry.object.expect("both are drawn");
            assert!(
                objects.object_is_drawable(object),
                "every object was re-pointed at a mesh built against the new origin"
            );
        }
    }

    // --- the outline producers ---------------------------------------------

    /// Two boxes, adopted and synced, with the entry list and store to draw
    /// them from.
    fn two_boxes() -> (Topology, Document, Vec<DocumentSolid>, Store, TessCache) {
        let mut topology = Topology::new();
        let mut document = Document::new();
        for (index, at) in [DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            let solid = box_at(
                &mut topology,
                at,
                2.0,
                u32::try_from(index + 1).expect("two fixtures"),
            );
            let element = document.add_element(ElementClass::Wall);
            document
                .element_mut(element)
                .expect("just added")
                .set_solid(Some(solid))
                .expect("a wall may carry a solid");
        }
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);
        assert_eq!(solids.len(), 2, "the fixture draws two boxes");
        (topology, document, solids, objects, meshes)
    }

    fn frame<'a>(
        topology: &'a Topology,
        solids: &'a [DocumentSolid],
        objects: &'a Store,
        meshes: &'a mut TessCache,
        tol: &'a Tolerance,
    ) -> Frame<'a, StubMesh> {
        Frame {
            topology,
            tol,
            meshes,
            solids,
            objects,
        }
    }

    /// How many overlay vertices carry `color`, which is how a test asks "did
    /// this producer draw that solid?" without depending on an edge count.
    fn vertices_in(overlay: &OverlayLines, color: [f32; 4]) -> usize {
        overlay
            .depth_tested()
            .iter()
            .filter(|v| v.color == color)
            .count()
    }

    // -- TOOL-146: camera-driven terrain LOD --------------------------------

    use crate::camera::OrbitCamera;
    use crate::kernel::topo::{Heightfield, Surface};

    /// The terrain the stride tests run against: a 312 m dome over 65 × 65
    /// samples at 100 m cells — the amplitude whose
    /// measured stride errors put every boundary the tests walk at a
    /// reachable camera distance: stride 2 crosses the 2 px threshold near
    /// 200 m, stride 32 near 50 km (measured on the function itself: the
    /// bilinear deviation of a dome scales ~amplitude·(k/32)², so the
    /// boundaries spread geometrically — which is exactly the LOD axis the
    /// hysteresis test bisects on).
    fn sharp_terrain_grid() -> Heightfield {
        let (cols, rows) = (65, 65);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let x = (i as f64 - 32.0) * 100.0;
                    let y = (j as f64 - 32.0) * 100.0;
                    (312.0 * (1.0 - (x * x + y * y) / 10_240_000.0)).max(0.0)
                })
            })
            .collect();
        Heightfield::new(DVec3::ZERO, 100.0, 100.0, cols, rows, z).expect("a valid grid")
    }

    /// The stride-test fixture: a document holding one Site element over a
    /// heightfield-topped solid built on `sharp_terrain_grid`, adopted and synced
    /// so the entry's object is on screen at [`DisplayStride::EXACT`].
    ///
    /// The solid comes from the kernel's own `Topology` builder calls, with
    /// the pcurve-carrying top face a heightfield — copied in miniature from
    /// `tess.rs`'s fixture block, which is not importable (a `#[cfg(test)]`
    /// item of another module) and not owned by this row (a fifth file).
    /// What is asserted of it here is the *stride behaviour*, not the
    /// topology: the kernel's tests pin the shape.
    fn terrain_entry() -> (Topology, Document, Vec<DocumentSolid>, Store, TessCache) {
        use crate::kernel::geom::{Line2, Line3, Plane};
        use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
        use crate::kernel::topo::{EdgeUse, Orientation, PCurve};

        let t = tol();
        let feature = FeatureId::new(7);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let wall = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let top_role = FaceRole::Cap(CapEnd::End);
        let base_role = FaceRole::Cap(CapEnd::Start);

        // The solid's top face is `sharp_terrain_grid` *laterally* scaled
        // into the unit square (the fixture's vertex arithmetic is literal),
        // with the elevations **unscaled**: the stride errors are the sharp
        // dome's own numbers, so `test_policy` reads them unchanged and every
        // boundary sits at the same camera distance as the pure tests. The
        // mean-elevation probe rides ~120 m up with the eye kilometres past
        // the pivot at the base — a view only a fixture would build, and
        // exactly the one the trigger tests want: a stride already chosen.
        let (cols, rows) = (65, 65);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let x = (i as f64 - 32.0) * 100.0;
                    let y = (j as f64 - 32.0) * 100.0;
                    (312.0 * (1.0 - (x * x + y * y) / 10_240_000.0)).max(0.0)
                })
            })
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0 / 64.0, 1.0 / 64.0, cols, rows, z)
            .expect("a valid grid");

        let corner = |j: usize| {
            let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)][j];
            DVec3::new(x, y, 0.0)
        };
        let ground = |j: usize| DVec3::new(corner(j).x, corner(j).y, -1.0);

        let mut topo = Topology::new();
        let top_v: Vec<_> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), top_role).expect("distinct faces");
                topo.add_vertex(corner(j), name(role))
            })
            .collect();
        let base_v: Vec<_> = (0..4)
            .map(|j| {
                let role = NameRole::vertex(wall((j + 3) % 4), wall(j), base_role)
                    .expect("distinct faces");
                topo.add_vertex(ground(j), name(role))
            })
            .collect();
        let straight = |topo: &Topology, a, b| {
            crate::kernel::topo::Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };
        let mut top_e = Vec::with_capacity(4);
        let mut base_e = Vec::with_capacity(4);
        let mut side_e = Vec::with_capacity(4);
        for j in 0..4 {
            let next = (j + 1) % 4;
            let curve = straight(&topo, top_v[j], top_v[next]);
            top_e.push(
                topo.add_edge(
                    top_v[j],
                    top_v[next],
                    curve,
                    name(NameRole::edge(wall(j), top_role).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
            let curve = straight(&topo, base_v[j], base_v[next]);
            base_e.push(
                topo.add_edge(
                    base_v[j],
                    base_v[next],
                    curve,
                    name(NameRole::edge(wall(j), base_role).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
            let curve = straight(&topo, top_v[j], base_v[j]);
            side_e.push(
                topo.add_edge(
                    top_v[j],
                    base_v[j],
                    curve,
                    name(NameRole::edge(wall((j + 3) % 4), wall(j)).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
        }
        let pcurve = |topo: &Topology, edge: crate::kernel::topo::EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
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
                name(NameRole::Face(top_role)),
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
                name(NameRole::Face(base_role)),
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

        let mut document = Document::new();
        let element = document.add_element(ElementClass::Site);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("a site may carry a solid");
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topo, &document, &mut solids, &mut objects, &mut meshes);
        (topo, document, solids, objects, meshes)
    }

    /// A camera looking straight down at the terrain's centre from
    /// `distance` metres, in a 1000 px viewport — the one view every stride
    /// test prices against, parameterised so the ping-pong test can walk it.
    /// The pivot is the grid's own centre, so the dome tests and the
    /// unit-square entry fixture each frame their own terrain.
    fn overhead_camera_at(centre: DVec3, distance: f64) -> OrbitCamera {
        OrbitCamera {
            target: centre,
            yaw: -std::f64::consts::FRAC_PI_2,
            pitch: std::f64::consts::FRAC_PI_2 * 0.99,
            distance,
            ..OrbitCamera::default()
        }
    }

    /// `overhead_camera_at` pivoted on the **summit** of the sharp dome — so
    /// the eye is above the mean-elevation probe point at every test
    /// distance (pivoting on the grid's z=0 plane, an eye at 20 km sits
    /// *below* a tall dome's mean probe, and `pixels_per_metre_at` rightly
    /// refuses the view).
    fn overhead_camera(distance: f64) -> OrbitCamera {
        overhead_camera_at(DVec3::new(3200.0, 3200.0, 312.0), distance)
    }

    /// The policy the stride tests run: threshold and hysteresis named, so a
    /// ratio the test computes is the band's own arithmetic and not
    /// `DEFAULT`'s. The cap stays 32.
    fn test_policy() -> StridePolicy {
        StridePolicy::new(
            2.0,
            1.5,
            crate::kernel::tess::DisplayStride::new(32).expect("non-zero"),
        )
    }

    /// Run the frame hook over the fixture at `camera`, returning how many
    /// meshes were uploaded — the observable a trigger assertion wants.
    fn run_stride_hook(
        policy: &mut StridePolicy,
        topology: &Topology,
        camera: &OrbitCamera,
        solids: &mut [DocumentSolid],
        objects: &mut Store,
        meshes: &mut TessCache,
    ) -> usize {
        let mut uploads = 0;
        sync_stride_meshes(
            policy,
            topology,
            camera,
            1000.0,
            &tol(),
            meshes,
            solids,
            objects,
            &mut None,
            |objects, label, mesh, grid, pick, grid_pick| {
                uploads += 1;
                upload(objects, label, mesh, grid, pick, grid_pick)
            },
        );
        uploads
    }

    // -- TOOL-147: the smooth-shaded grid mesh the upload carries ------------

    /// The upload a heightfield solid's sync performs carries a [`GridMesh`]
    /// whose vertex count is exactly the stride walk's kept samples — the
    /// brief's "vertex count == kept samples exactly", asserted at the seam
    /// the GPU reads.
    #[test]
    fn a_heightfield_sync_uploads_a_grid_mesh_of_the_kept_samples() {
        let (topology, document, mut solids, mut objects, mut meshes) = terrain_entry();
        let mut captured: Option<(usize, usize, usize)> = None;
        sync_objects(
            &topology,
            &document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            |objects, label, mesh, grid, pick, grid_pick| {
                if let Some(grid) = grid {
                    captured = Some((grid.vertices.len(), grid.cols, grid.rows));
                }
                upload(objects, label, mesh, grid, pick, grid_pick)
            },
        );
        // The terrain fixture's solid is already drawn at EXACT from
        // `adopt_and_sync`, so a plain sync uploads nothing; force the
        // rebuild by clearing the store's meshes, which is the origin-move
        // path `sync_objects` rebuilds on.
        if captured.is_none() {
            objects.clear_meshes();
            sync_objects(
                &topology,
                &document,
                &tol(),
                &mut meshes,
                &mut solids,
                &mut objects,
                &mut None,
                |objects, label, mesh, grid, pick, grid_pick| {
                    if let Some(grid) = grid {
                        captured = Some((grid.vertices.len(), grid.cols, grid.rows));
                    }
                    upload(objects, label, mesh, grid, pick, grid_pick)
                },
            );
        }
        let (vertices, cols, rows) =
            captured.expect("a heightfield solid's upload carries a GridMesh");
        assert_eq!(vertices, 65 * 65, "one vertex per kept sample at EXACT");
        assert_eq!((cols, rows), (65, 65));
    }

    /// A solid with no heightfield — the box case — uploads no grid mesh at
    /// all, which is what keeps the flat-shaded contract untouched for
    /// everything that is not terrain.
    #[test]
    fn a_box_sync_uploads_no_grid_mesh() {
        let (topology, document, _solid, _element) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_document_solids(&document, &mut solids, &mut objects);
        let mut saw_grid = false;
        sync_objects(
            &topology,
            &document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            |objects, label, mesh, grid, pick, grid_pick| {
                saw_grid |= grid.is_some();
                upload(objects, label, mesh, grid, pick, grid_pick)
            },
        );
        assert!(!saw_grid, "a box has no heightfield, so no GridMesh");
    }

    #[test]
    fn the_chosen_stride_is_monotonically_non_decreasing_with_distance() {
        let grid = sharp_terrain_grid();
        let policy = test_policy();
        let mut previous = crate::kernel::tess::DisplayStride::EXACT;
        // Doubling distances across the whole LOD range: from metres away,
        // where only stride 1 is honest, to kilometres, where the cap binds.
        for distance in [
            64.0, 128.0, 256.0, 512.0, 1024.0, 2048.0, 4096.0, 8192.0, 16_384.0, 65_536.0,
        ] {
            let chosen = choose_stride(&policy, &overhead_camera(distance), &grid, 1000.0)
                .expect("an overhead view prices the grid");
            assert!(
                chosen >= previous,
                "distance {distance}: {chosen:?} regressed below {previous:?}"
            );
            previous = chosen;
        }
    }

    #[test]
    fn the_chosen_stride_never_exceeds_the_cap() {
        let grid = sharp_terrain_grid();
        let policy = test_policy();
        // 64 km — past the camera's own clamp, which is the *caller's* axis:
        // the rule itself must cap, whatever distance it is handed.
        let chosen = choose_stride(&policy, &overhead_camera(64_000.0), &grid, 1000.0)
            .expect("an overhead view prices the grid");
        assert_eq!(
            chosen,
            crate::kernel::tess::DisplayStride::new(32).expect("non-zero"),
            "at any distance the choice is the cap, never past it"
        );
    }

    #[test]
    fn a_flat_grid_takes_the_cap_at_any_distance() {
        let flat = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 65, 65, vec![2.0; 65 * 65])
            .expect("a valid grid");
        let policy = test_policy();
        let chosen = choose_stride(
            &policy,
            &overhead_camera_at(DVec3::new(32.0, 32.0, 2.0), 64.0),
            &flat,
            1000.0,
        )
        .expect("an overhead view prices the grid");
        assert_eq!(
            chosen,
            crate::kernel::tess::DisplayStride::new(32).expect("non-zero"),
            "zero measured error fits the threshold at the widest stride"
        );
    }

    #[test]
    fn a_document_with_no_heightfield_never_enters_the_path() {
        // The O(1) early-out, observed the only way a host can: the upload
        // closure fires exactly when the hook re-tessellates, and two boxes
        // must give it no reason to.
        let (topology, _document, mut solids, mut objects, mut meshes) = two_boxes();
        let mut policy = test_policy();
        for distance in [2.0, 200.0, 20_000.0] {
            let uploads = run_stride_hook(
                &mut policy,
                &topology,
                &overhead_camera(distance),
                &mut solids,
                &mut objects,
                &mut meshes,
            );
            assert_eq!(uploads, 0, "boxes at distance {distance} touched the hook");
            assert!(
                solids
                    .iter()
                    .all(|entry| entry.stride == crate::kernel::tess::DisplayStride::EXACT),
                "a box's recorded stride never leaves EXACT"
            );
        }
    }

    #[test]
    fn the_hysteresis_suppresses_oscillation_on_a_camera_ping_pong() {
        let (topology, _document, mut solids, mut objects, mut meshes) = terrain_entry();
        let mut policy = test_policy();

        // Park the camera where a stride boundary sits, then ping-pong ±2%
        // around it for twenty frames: with no band each crossing would
        // re-mesh both ways; with the band the mesh changes at most once —
        // the first frame that actually breaks it.
        //
        // The boundary distance is found by bisection on the *choice* over
        // the entry's own grid — the sharp dome, whose boundaries spread
        // geometrically, so a ±2% ping-pong sits well inside the band.
        let grid = sharp_terrain_grid();
        let cap = crate::kernel::tess::DisplayStride::new(32).expect("non-zero");
        let camera_at = |distance: f64| overhead_camera_at(DVec3::new(0.5, 0.5, 0.0), distance);
        let (mut lo, mut hi) = (2.0_f64, 64_000.0_f64);
        for _ in 0..40 {
            let mid = (lo * hi).sqrt();
            let chosen = choose_stride(&policy, &camera_at(mid), &grid, 1000.0)
                .expect("an overhead view prices the grid");
            if chosen < cap {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let boundary = lo;

        // Warm up just inside the boundary: the first accepted stride is
        // recorded there.
        let near = boundary * 0.98;
        run_stride_hook(
            &mut policy,
            &topology,
            &camera_at(near),
            &mut solids,
            &mut objects,
            &mut meshes,
        );
        let settled = solids[0].stride;

        let mut re_meshes = 0;
        for frame in 0..20 {
            let distance = if frame % 2 == 0 {
                boundary * 0.98
            } else {
                boundary * 1.02
            };
            re_meshes += run_stride_hook(
                &mut policy,
                &topology,
                &camera_at(distance),
                &mut solids,
                &mut objects,
                &mut meshes,
            );
        }
        assert!(
            re_meshes <= 1,
            "a ±2% ping-pong across the boundary re-meshed {re_meshes} times (settled at {settled:?})"
        );
    }

    #[test]
    fn the_trigger_is_the_stride_changing_and_a_still_camera_pays_nothing() {
        let (topology, _document, mut solids, mut objects, mut meshes) = terrain_entry();
        let mut policy = test_policy();

        // Far enough that the choice leaves EXACT: the first hook call pays
        // one re-mesh, and every later call at the same camera pays none.
        let camera = overhead_camera_at(DVec3::new(0.5, 0.5, 0.0), 8192.0);
        let first = run_stride_hook(
            &mut policy,
            &topology,
            &camera,
            &mut solids,
            &mut objects,
            &mut meshes,
        );
        assert_eq!(first, 1, "the first crossing re-meshes the terrain");
        let stride = solids[0].stride;
        assert!(
            stride > crate::kernel::tess::DisplayStride::EXACT,
            "the recorded stride is the chosen one"
        );

        for _ in 0..10 {
            let uploads = run_stride_hook(
                &mut policy,
                &topology,
                &camera,
                &mut solids,
                &mut objects,
                &mut meshes,
            );
            assert_eq!(uploads, 0, "an unchanged camera re-meshes nothing");
            assert_eq!(solids[0].stride, stride, "and the record stands still");
        }
    }

    #[test]
    fn a_sync_rebuild_draws_the_recorded_stride_not_the_exact_mesh() {
        let (topology, _document, mut solids, mut objects, mut meshes) = terrain_entry();
        let mut policy = test_policy();

        // Choose a stride, then move the origin so the sync rebuilds: what
        // lands on the object must be the strided mesh, measured by index
        // count against the cache's own two keys.
        run_stride_hook(
            &mut policy,
            &topology,
            &overhead_camera_at(DVec3::new(0.5, 0.5, 0.0), 8192.0),
            &mut solids,
            &mut objects,
            &mut meshes,
        );
        let stride = solids[0].stride;
        assert!(
            stride > crate::kernel::tess::DisplayStride::EXACT,
            "the fixture chose a stride"
        );
        let strided_indices = meshes
            .mesh_with_stride(&topology, solids[0].solid, stride, &tol())
            .expect("the strided mesh is cached")
            .indices
            .len();
        let exact_indices = meshes
            .mesh(&topology, solids[0].solid, &tol())
            .expect("the exact mesh is cached")
            .indices
            .len();
        assert!(
            strided_indices < exact_indices,
            "the stride visibly coarsens the fixture"
        );

        // Grow the document past the origin's grid cell: the rebuild path
        // uploads every mesh again, and the entry must come back at the
        // recorded stride. The far box is topology-only — no element — so the
        // adoption list is untouched and only the origin moves.
        let mut topology = topology;
        box_at(&mut topology, DVec3::new(50_000.0, 0.0, 0.0), 2.0, 99);
        sync_objects(
            &topology,
            &_document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            upload,
        );
        let object = solids[0].object.expect("still drawn");
        let drawn = objects
            .draw_order()
            .find(|(id, _, _)| *id == object)
            .map(|(_, _, mesh)| mesh.index_count())
            .expect("the object's mesh is on the draw walk");
        assert_eq!(
            drawn as usize, strided_indices,
            "the rebuild drew the recorded stride, not the exact mesh"
        );
        assert_eq!(solids[0].stride, stride, "and the record survived it");
    }

    #[test]
    fn the_wireframe_outlines_every_unselected_solid() {
        let (topology, _document, solids, objects, mut meshes) = two_boxes();
        let mut overlay = OverlayLines::new();
        let tol = tol();

        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut overlay, &HashSet::new());

        let all = vertices_in(&overlay, WIREFRAME_COLOR);
        assert!(all > 0, "two drawn solids contribute edges");
        assert!(
            overlay.on_top().is_empty(),
            "a wireframe is model geometry and must be occluded by the model"
        );

        // Half the lines, because the two fixtures are congruent.
        overlay.clear();
        let selected = HashSet::from([solids[0].object.expect("drawn")]);
        frame(&topology, &solids, &objects, &mut meshes, &tol).wireframe(&mut overlay, &selected);
        assert_eq!(
            vertices_in(&overlay, WIREFRAME_COLOR),
            all / 2,
            "a selected solid's edges belong to the selection producer alone"
        );
    }

    #[test]
    fn the_selection_outline_draws_the_selected_solids_and_only_those() {
        let (topology, _document, solids, objects, mut meshes) = two_boxes();
        let mut overlay = OverlayLines::new();
        let tol = tol();

        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .selection(&mut overlay, &HashSet::new());
        assert!(
            overlay.is_empty(),
            "an empty selection is not a producer that draws everything"
        );

        let selected = HashSet::from([solids[1].object.expect("drawn")]);
        frame(&topology, &solids, &objects, &mut meshes, &tol).selection(&mut overlay, &selected);
        let one = vertices_in(&overlay, SELECTION_COLOR);
        assert!(one > 0, "the selected solid is outlined");
        assert_eq!(
            vertices_in(&overlay, WIREFRAME_COLOR),
            0,
            "the highlight replaces the wireframe's colour rather than adding to it"
        );

        overlay.clear();
        let both = HashSet::from([
            solids[0].object.expect("drawn"),
            solids[1].object.expect("drawn"),
        ]);
        frame(&topology, &solids, &objects, &mut meshes, &tol).selection(&mut overlay, &both);
        assert_eq!(
            vertices_in(&overlay, SELECTION_COLOR),
            one * 2,
            "every member of the set is outlined, not just the anchor"
        );
    }

    // -- TOOL-184: the keep-test is a set lookup, not a slice scan ----------

    /// **The brief's equivalence assertion**: with every drawn solid selected
    /// (the marquee case that made the slice scan quadratic), the set-based
    /// keep-test draws exactly what the slice drew — every selected solid
    /// outlined by [`Frame::selection`], nothing left for [`Frame::wireframe`],
    /// each exactly once.
    #[test]
    fn a_fully_selected_scene_is_outlined_exactly_once() {
        const OBJECTS: u32 = 128;
        let (topology, _document, solids, objects, mut meshes) = a_scene_of(OBJECTS, 0);
        let tol = tol();
        assert_eq!(
            solids.len(),
            OBJECTS as usize,
            "the fixture drew every object it built"
        );

        let selected: HashSet<ObjectId> = solids.iter().filter_map(|entry| entry.object).collect();

        // The empty set leaves the whole scene to the wireframe; the full set
        // moves every line to the selection producer. The two totals must
        // agree — the highlight replaces the wireframe's lines rather than
        // adding to them — and the full-set wireframe must be empty.
        let mut wireframe_only = OverlayLines::new();
        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut wireframe_only, &HashSet::new());
        let unselected = wireframe_only.vertex_count();

        let mut overlay = OverlayLines::new();
        frame(&topology, &solids, &objects, &mut meshes, &tol).selection(&mut overlay, &selected);
        let outlined = overlay.vertex_count();
        assert_eq!(
            outlined, unselected,
            "every selected solid is outlined, in arena order, exactly once"
        );
        assert_eq!(
            outlined,
            vertices_in(&overlay, SELECTION_COLOR),
            "and every line the full-set frame drew is the highlight's"
        );

        frame(&topology, &solids, &objects, &mut meshes, &tol).wireframe(&mut overlay, &selected);
        assert_eq!(
            vertices_in(&overlay, WIREFRAME_COLOR),
            0,
            "with the whole scene selected, the wireframe owns no solid's edges"
        );
    }

    #[test]
    fn a_hidden_solid_is_outlined_by_neither_producer() {
        let (topology, mut document, mut solids, mut objects, mut meshes) = two_boxes();
        let tol = tol();
        let every: Vec<ElementId> = document.elements().map(|(id, _)| id).collect();
        for element in every {
            document
                .element_mut(element)
                .expect("live")
                .set_visible(false);
        }
        sync_objects(
            &topology,
            &document,
            &tol,
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            upload,
        );

        let mut overlay = OverlayLines::new();
        let selected: HashSet<ObjectId> = solids.iter().filter_map(|entry| entry.object).collect();
        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut overlay, &HashSet::new());
        frame(&topology, &solids, &objects, &mut meshes, &tol).selection(&mut overlay, &selected);

        assert!(
            overlay.is_empty(),
            "a hidden element must not leave a wireframe ghost or a magenta one"
        );
    }

    #[test]
    fn a_dragged_solid_is_outlined_where_its_faces_are() {
        let (topology, _document, mut solids, objects, mut meshes) = two_boxes();
        let tol = tol();
        let mut before = OverlayLines::new();
        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut before, &HashSet::new());

        let shift = DVec3::new(0.0, 0.0, 5.0);
        solids[0].transform = DAffine3::from_translation(shift);
        let mut after = OverlayLines::new();
        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut after, &HashSet::new());

        assert_eq!(before.vertex_count(), after.vertex_count());
        let lifted = after
            .depth_tested()
            .iter()
            .zip(before.depth_tested())
            .filter(|(a, b)| (a.position[2] - b.position[2] - 5.0).abs() < 1e-4)
            .count();
        assert_eq!(
            lifted,
            before.vertex_count() / 2,
            "exactly the dragged solid's vertices moved, and by the drag"
        );
    }

    // -- TOOL-181: the outline fetches the display key, never the exact one --

    /// **The brief's keep-test**: a terrain solid the camera has coarsened is
    /// outlined off the mesh on screen — selecting it builds no exact mesh.
    ///
    /// The evidence is the cache's own key set: `adopt_and_sync` leaves the
    /// exact entry warm, `run_stride_hook` moves the display to a chosen
    /// stride, and then the outline producers run for real (the stub store
    /// holds the upload, so a fetched key is the only observable). After both
    /// producers have run, the exact key's *absence* from the cache is the
    /// assertion: one `meshes.mesh(...)` left on the outline path re-inserts
    /// it, a 4 GB build at Stockholm scale, and no vertex count sees that.
    #[test]
    fn an_outlined_strided_solid_is_fetched_by_its_display_key() {
        let (topology, _document, mut solids, mut objects, mut meshes) = terrain_entry();
        let tol = tol();
        let mut policy = test_policy();
        let uploads = run_stride_hook(
            &mut policy,
            &topology,
            &overhead_camera_at(DVec3::new(0.5, 0.5, 0.0), 8192.0),
            &mut solids,
            &mut objects,
            &mut meshes,
        );
        assert_eq!(uploads, 1, "the fixture's camera chose a stride");
        let stride = solids[0].stride;
        assert!(stride > DisplayStride::EXACT);

        // The premise: the exact mesh starts warm (the adoption sync built
        // it), so the eviction below is what makes an exact-key fetch
        // observable — without it the test would pass over a warm exact
        // entry and assert nothing.
        assert!(
            meshes.is_cached(solids[0].solid),
            "the exact entry starts warm"
        );
        meshes.drop_exact(solids[0].solid);

        let selected = HashSet::from([solids[0].object.expect("drawn")]);
        let mut overlay = OverlayLines::new();
        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut overlay, &HashSet::new());
        overlay.clear();
        frame(&topology, &solids, &objects, &mut meshes, &tol).selection(&mut overlay, &selected);

        assert!(
            !meshes.is_cached(solids[0].solid),
            "neither outline producer fetched the exact key"
        );
        assert!(
            overlay.vertex_count() > 0,
            "and the selection outline still drew — over the displayed mesh"
        );
    }

    /// The regression guard for the EXACT-display case: a solid whose display
    /// stride never left [`DisplayStride::EXACT`] is outlined off the exact
    /// mesh — for it the display key IS the exact key, and the outline must
    /// not go looking for a stride story the solid does not have.
    #[test]
    fn an_outlined_exact_solid_is_fetched_by_the_exact_key() {
        let (topology, _document, solids, objects, mut meshes) = terrain_entry();
        let tol = tol();
        assert_eq!(
            solids[0].stride,
            DisplayStride::EXACT,
            "no hook ran, so the display is the exact mesh"
        );
        meshes.drop_exact(solids[0].solid);

        let mut overlay = OverlayLines::new();
        frame(&topology, &solids, &objects, &mut meshes, &tol)
            .wireframe(&mut overlay, &HashSet::new());

        assert!(
            meshes.is_cached(solids[0].solid),
            "an exact-displayed solid's outline fetched the exact key"
        );
    }

    // -- TOOL-182: the pick copy is the uploaded mesh's own geometry ---------

    /// **The flat-path regression guard** (the brief's first test): a box's
    /// upload retains the flat mesh as its pick copy — stride 1 of the flat
    /// path is *not* a stride story, and the pick set there is the rendered
    /// set it always was, bit-identical.
    #[test]
    fn a_box_upload_retains_the_flat_mesh_as_its_pick_copy() {
        let (topology, document, _solid, _element) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_document_solids(&document, &mut solids, &mut objects);
        take_pick(); // the adoption's own record; the sync below is the act
        sync_objects(
            &topology,
            &document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut None,
            upload,
        );
        let (pick, grid_pick) = take_pick().expect("the box's sync uploaded a pick copy");
        assert!(grid_pick.is_none(), "a box is not a heightfield");
        let pick = pick.expect("a flat mesh retains its soup");

        let flat = meshes
            .mesh(&topology, solids[0].solid, &tol())
            .expect("the exact mesh is cached");
        assert_eq!(
            pick.triangle_count() * 3,
            flat.indices.len(),
            "the pick copy holds the flat mesh's triangles"
        );
    }

    /// **The brief's second test, re-read by TOOL-226**: a terrain solid
    /// coarsened by the camera retains **no soup at all** — its pick
    /// geometry is the grid itself (the [`GridPick`] the upload records),
    /// walked by the DDA at the chosen stride. The retained set IS the
    /// rendered set by construction: the grid the upload walked is the one
    /// the pick reads, and the 24·V + 12·T copy `TOOL-182` kept is never
    /// built.
    #[test]
    fn a_strided_display_upload_retains_a_strided_pick_copy() {
        let (topology, _document, mut solids, mut objects, mut meshes) = terrain_entry();
        let mut policy = test_policy();
        let uploads = run_stride_hook(
            &mut policy,
            &topology,
            &overhead_camera_at(DVec3::new(0.5, 0.5, 0.0), 8192.0),
            &mut solids,
            &mut objects,
            &mut meshes,
        );
        assert_eq!(uploads, 1, "the fixture's camera chose a stride");
        let stride = solids[0].stride;
        assert!(stride > DisplayStride::EXACT);
        let (pick, grid_pick) = take_pick().expect("the stride re-mesh uploaded a pick geometry");

        // TOOL-226: no soup — and the grid pick carries the upload's own
        // stride and winding, which is what the DDA walks.
        assert!(
            pick.is_none(),
            "a heightfield retains no triangle soup at all (TOOL-226)"
        );
        let grid_pick = grid_pick.expect("a heightfield's pick is its grid");
        assert_eq!(
            grid_pick.stride,
            stride.get(),
            "the pick walks the upload's stride"
        );
        assert_eq!(
            grid_pick.grid.dimensions(),
            (65, 65),
            "the pick grid is the terrain's own"
        );
    }

    /// **The admission guard's refusal names its route** (the brief's third
    /// test): [`fit_stride`] answers `None` — pre-stride, or `TOOL-149`'s
    /// tiled import — only when nothing up to the cap fits; at any realistic
    /// grid the floor sits at or below the policy's own choice, and the LOD
    /// is lifted to the floor only when its error rule picks finer.
    #[test]
    fn the_admission_guard_refuses_only_a_grid_that_is_the_heap() {
        let policy = test_policy();
        let terrain = sharp_terrain_grid();
        // The fixture is small: stride 1 fits, so the floor is the floor.
        assert_eq!(
            fit_stride(&policy, &terrain),
            Some(DisplayStride::EXACT),
            "a small grid admits stride 1 — the floor is EXACT"
        );

        // The guard can bind only where a fine stride's charge overflows
        // the budget beside the grid's own elevations. A 6000² grid is
        // 288 MB of f64 — under the 384 MiB budget — but an exact mesh of
        // it would not fit beside them; the floor sits coarser, and every
        // stride above it is admitted.
        let big = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 6000, 6000, vec![0.0; 6000 * 6000])
            .expect("a valid grid");
        let floor = fit_stride(&policy, &big).expect("a grid under the budget admits some stride");
        assert!(
            floor > DisplayStride::EXACT,
            "an exact mesh of the 6000² grid does not fit beside its elevations"
        );
        // And `choose_stride` honours it: lifted to at least the floor.
        let chosen = choose_stride(
            &policy,
            &overhead_camera_at(DVec3::new(3000.0, 3000.0, 0.0), 8192.0),
            &big,
            1000.0,
        )
        .expect("an overhead view prices the grid");
        assert!(chosen >= floor, "the LOD never chooses below the floor");

        // Past the budget in elevations alone: the refusal. This is the only
        // shape the guard's `None` takes — the budget's own citation says
        // the per-entry charge stays ~2.7× inside it at the policy cap, so
        // nothing smaller can exhaust it.
        let huge = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 9000, 9000, vec![0.0; 9000 * 9000])
            .expect("a valid grid");
        assert!(
            (huge.elevation_bytes() as u64) > TessCache::DISPLAY_BYTE_BUDGET,
            "the fixture's premise: the grid alone exceeds the budget"
        );
        assert_eq!(
            fit_stride(&policy, &huge),
            None,
            "the refusal: pre-stride, or TOOL-149's tiled import"
        );
    }

    // --- the curve producer -------------------------------------------------

    fn closed_square() -> DrawnCurve {
        DrawnCurve::closed_polyline(
            vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y],
            &tol(),
        )
        .expect("four distinct corners close")
    }

    #[test]
    fn a_closed_polyline_draws_its_closing_side() {
        // `IDEA-164`: the wrap-around used to be restated in a wasm-gated body
        // no runner compiled, where dropping it drew three sides of every
        // rectangle. Four corners must produce four segments, not three.
        let mut document = Document::new();
        document.add_curve(closed_square());
        let mut overlay = OverlayLines::new();

        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);

        assert_eq!(
            overlay.depth_tested().len(),
            8,
            "four segments, two vertices each — the fourth is the closing side"
        );
        assert!(overlay.on_top().is_empty(), "a curve is model geometry");
    }

    #[test]
    fn a_selected_curve_is_drawn_in_the_selection_colour_and_drawn_once() {
        let mut document = Document::new();
        let selected = document.add_curve(closed_square());
        let plain = document.add_curve(closed_square());
        let mut overlay = OverlayLines::new();

        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[selected]);

        assert_eq!(vertices_in(&overlay, SELECTION_COLOR), 8);
        assert_eq!(vertices_in(&overlay, CURVE_COLOR), 8);
        assert_eq!(
            overlay.depth_tested().len(),
            16,
            "the highlight replaces the curve's line rather than adding a second copy"
        );
        assert!(document.curve(plain).is_some());
    }

    #[test]
    fn a_curve_is_drawn_in_render_space() {
        let mut document = Document::new();
        document.add_curve(closed_square());
        let origin = RenderOrigin::new(DVec3::new(1000.0, 0.0, 0.0)).expect("a finite offset");
        let mut overlay = OverlayLines::new();

        draw_curves(&mut overlay, &document, origin, &[]);

        let x = overlay.depth_tested()[0].position[0];
        assert!(
            (f64::from(x) + 1000.0).abs() < 1e-3,
            "the origin is subtracted exactly once, by the producer: x was {x}"
        );
    }

    // --- `TOOL-266`: a recipe-held curve is not scene linework ---------------

    /// Mint the derived pair `boxes.rs`'s parametric path mints: the footprint
    /// as a closed drawn curve, and a derived element whose recipe's profile
    /// names it. Returns the curve and the free-standing witness beside it.
    fn document_with_a_recipe_held_curve() -> (Document, DrawnCurveId, DrawnCurveId) {
        let mut document = Document::new();
        let held = document.add_curve(closed_square());
        let free = document.add_curve(closed_square());
        document.add_derived_element(
            ElementClass::Slab,
            crate::model::Recipe::extrusion(
                FeatureId::new(41),
                crate::model::ProfileSource::Curve { outer: held },
                DVec3::Z * 3.0,
            ),
        );
        (document, held, free)
    }

    #[test]
    fn scene_curves_skips_a_recipe_held_curve_and_keeps_the_rest() {
        let (document, held, free) = document_with_a_recipe_held_curve();

        let shown: Vec<DrawnCurveId> = scene_curves(&document).map(|(id, _)| id).collect();

        assert_eq!(
            shown,
            vec![free],
            "the recipe's profile is not scene linework"
        );
        // The model still holds it, which is the whole point of skipping
        // rather than deleting: `regen`'s profile resolves, and `7.2`'s codec
        // finds the curve to round-trip.
        assert!(document.curve(held).is_some());
    }

    #[test]
    fn a_recipe_held_curve_draws_no_ghost_outline_and_offers_no_selection() {
        let (document, held, free) = document_with_a_recipe_held_curve();
        let mut overlay = OverlayLines::new();

        // The selection carries the held curve — the state a click could never
        // produce, asserted here so the filter is what keeps it off screen,
        // not the pick walk being the only door.
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[held]);

        assert_eq!(
            overlay.depth_tested().len(),
            8,
            "only the free curve draws: four segments, two vertices each"
        );
        assert_eq!(
            vertices_in(&overlay, SELECTION_COLOR),
            0,
            "a recipe-held curve cannot be highlighted — no walk can select it"
        );
        assert_eq!(vertices_in(&overlay, CURVE_COLOR), 8);
        assert!(document.curve(free).is_some());
    }

    // --- `TOOL-272`: a stale contour is unreachable on every walk ------------

    /// Mint a Site with a contour parented to it — the state TOOL-196's stamp
    /// seam then moves the terrain out from under.
    fn site_with_a_contour() -> (Document, ElementId, DrawnCurveId) {
        let mut document = Document::new();
        let site = document.add_element(ElementClass::Site);
        let contour = document.add_curve(closed_square());
        assert!(document.set_curve_site(contour, Some(site)));
        (document, site, contour)
    }

    /// The draw walk's half: a contour drawn before the bump is **absent**
    /// after it — hidden outright, the treatment this row records — while a
    /// free-standing curve beside it keeps drawing, and re-minting against
    /// the new terrain brings the contour back to full treatment.
    #[test]
    fn a_stale_contour_draws_nothing_and_a_re_minted_one_draws_again() {
        let (mut document, site, contour) = site_with_a_contour();
        let free = document.add_curve(closed_square());

        let mut overlay = OverlayLines::new();
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);
        assert_eq!(
            overlay.depth_tested().len(),
            16,
            "before the bump: both curves draw — four segments each, two vertices each"
        );

        // The re-import's model half (`TOOL-196`): the terrain moved, and
        // every contour minted from the old grid is stale from this call on.
        assert!(document.bump_heightfield_generation(site));
        let mut overlay = OverlayLines::new();
        // The selection carries the stale contour — the state a click can no
        // longer produce, asserted here so the filter is what keeps it off
        // screen rather than the pick walk being the only door.
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[contour]);
        assert_eq!(
            overlay.depth_tested().len(),
            8,
            "after the bump: only the free-standing curve draws"
        );
        assert_eq!(
            vertices_in(&overlay, SELECTION_COLOR),
            0,
            "a contour the user cannot see is not highlighted either"
        );
        assert!(document.curve(free).is_some());
        // Nothing was swept: the contour is still the document's, which is
        // what `validate` reports and a re-run regenerates from.
        assert!(document.curve(contour).is_some());

        // The regenerate route: a second `Contour` run mints at the new
        // generation, and re-parenting the old curve claims currency with it.
        assert!(document.set_curve_site(contour, Some(site)));
        assert!(!document.curve_is_stale(contour));
        let mut overlay = OverlayLines::new();
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);
        assert_eq!(
            overlay.depth_tested().len(),
            16,
            "a re-minted contour is back to full treatment"
        );
    }

    /// The frame walk's half, asserted at the seam this row owns: the
    /// predicate the frame walk's filter reads. `curve_bounds` is
    /// `document.rs`'s — its filter line is the document's own, and this
    /// row's files end at the walks — so what is pinned here is the
    /// *agreement contract* the four walks keep: after a bump the contour is
    /// stale (which is what the frame walk's filter, once it reads the same
    /// predicate, hides), and a re-mint restores full treatment everywhere.
    /// The re-mint half is exercised through the walk this file owns.
    #[test]
    fn a_re_minted_contour_is_fresh_on_every_walks_predicate() {
        let (mut document, site, contour) = site_with_a_contour();

        assert!(document.bump_heightfield_generation(site));
        assert!(
            document.curve_is_stale(contour),
            "the stamp the walks' filters read"
        );

        // The regenerate route: re-parenting claims currency against the
        // terrain the document holds now, and the draw walk — this row's own
        // — shows the contour again.
        assert!(document.set_curve_site(contour, Some(site)));
        assert!(!document.curve_is_stale(contour));
        let mut overlay = OverlayLines::new();
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);
        assert_eq!(
            overlay.depth_tested().len(),
            8,
            "a re-minted contour draws its four segments again"
        );
    }

    // --- `TOOL-175`: index contours and labels -------------------------------

    /// A level-constant contour at elevation `z`, minted the way `Contour`
    /// mints it: an open polyline whose corners all sit at that one level.
    fn contour_at(z: f64) -> DrawnCurve {
        DrawnCurve::polyline(
            vec![
                DVec3::new(0.0, 0.0, z),
                DVec3::new(4.0, 0.0, z),
                DVec3::new(4.0, 3.0, z),
            ],
            &tol(),
        )
        .expect("a contour")
    }

    #[test]
    fn an_index_contour_draws_a_heavier_stroke_and_an_intermediate_one_plain() {
        // Interval 1, index every 5: the band is 5, so the level-5 contour is
        // index and the level-1 and level-3 contours are intermediates.
        let mut document = Document::new();
        document.set_contour_index(5, 1.0);
        document.add_curve(contour_at(5.0)); // index
        document.add_curve(contour_at(1.0)); // intermediate
        document.add_curve(contour_at(3.0)); // intermediate
        let mut overlay = OverlayLines::new();

        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);

        // The two intermediates draw one stroke per segment (2 segments each,
        // 4 vertices), the index draws two (the stroke plus its offset pair):
        // 4 + 4 + 8 = 16 vertices.
        assert_eq!(
            overlay.depth_tested().len(),
            16,
            "the index contour carries a second, offset stroke"
        );
    }

    #[test]
    fn the_index_marks_every_nth_level_and_zero_switches_it_off() {
        let mut document = Document::new();
        document.set_contour_index(5, 1.0);
        document.add_curve(contour_at(10.0)); // index: 2·5
        document.add_curve(contour_at(7.0)); // not a multiple of 5
        let mut overlay = OverlayLines::new();
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);
        // Index (2 segments × 2 strokes × 2 vertices) + plain (2 × 1 × 2).
        assert_eq!(overlay.depth_tested().len(), 8 + 4);

        // Index=0 switches the marking off: every chain is intermediate.
        let mut document = Document::new();
        document.set_contour_index(0, 1.0);
        document.add_curve(contour_at(10.0));
        let mut overlay = OverlayLines::new();
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);
        assert_eq!(
            overlay.depth_tested().len(),
            4,
            "a 0 cadence is every chain intermediate"
        );
    }

    #[test]
    fn the_index_weight_reads_a_large_site_elevation() {
        // A Stockholm-scale elevation, where an absolute-epsilon multiple test
        // would lose to the f64 ulp: level 1000 m at band 5 is exactly the
        // 200th multiple, and must still read index.
        let mut document = Document::new();
        document.set_contour_index(5, 1.0);
        document.add_curve(contour_at(1000.0));
        let mut overlay = OverlayLines::new();
        draw_curves(&mut overlay, &document, RenderOrigin::ZERO, &[]);
        assert_eq!(
            overlay.depth_tested().len(),
            8,
            "a 1 km contour at the band's multiple is heavier, not lost to ulp"
        );
    }

    #[test]
    fn a_contour_label_is_laid_out_as_strokes_in_plan() {
        let mut overlay = OverlayLines::new();
        draw_contour_label(
            &mut overlay,
            RenderOrigin::ZERO,
            DVec3::new(1.0, 2.0, 5.0),
            2.0,
            "125",
            CURVE_COLOR,
        );
        // Three digits, each a handful of segments, two vertices apiece.
        assert!(
            overlay.depth_tested().len() >= 3 * 2,
            "elevation text is drawn, not dropped"
        );
        // And it sits in plan at the anchor's z: every vertex at render z = 5.
        for v in overlay.depth_tested() {
            assert!((f64::from(v.position[2]) - 5.0).abs() < 1e-3);
        }
    }

    /// `TOOL-264`'s done: the height is the document's setting read through
    /// the label record, not a call-site constant — a changed height changes
    /// the strokes' extent in plan.
    #[test]
    fn a_changed_height_changes_the_label_stroke_extent() {
        let extent = |height: f64| {
            let mut overlay = OverlayLines::new();
            draw_contour_label(
                &mut overlay,
                RenderOrigin::ZERO,
                DVec3::ZERO,
                height,
                "125",
                CURVE_COLOR,
            );
            overlay.depth_tested().iter().fold(0.0_f64, |widest, v| {
                widest
                    .max(f64::from(v.position[0]).abs())
                    .max(f64::from(v.position[1]).abs())
            })
        };
        let small = extent(0.5);
        let large = extent(2.0);
        assert!(
            (large / small - 4.0).abs() < 1e-9,
            "the extent scales with the height: {small} vs {large}"
        );
    }

    #[test]
    fn a_label_text_is_the_level_in_the_display_unit() {
        // The face carries digits and signs; the unit suffix is not drawable,
        // so the text is the number alone, `format_length`'s decimals rule at
        // the document's 3-decimal default.
        assert_eq!(
            contour_label_format(125.0, crate::model::Unit::Metre, 3),
            "125"
        );
        assert_eq!(
            contour_label_format(12.5, crate::model::Unit::Metre, 3),
            "12.5"
        );
        // A millimetre document reads the same elevation a typed length would.
        assert_eq!(
            contour_label_format(1.0, crate::model::Unit::Millimetre, 3),
            "1000"
        );
        // Negative zero is the datum, not a sign (`format_length`'s rule).
        assert_eq!(contour_label_format(0.0, crate::model::Unit::Metre, 3), "0");
    }

    #[test]
    fn a_label_text_follows_the_decimals_setting() {
        // The decimals half of the style (`TOOL-264`): a changed count changes
        // the formatted text, and trailing zeros still trim — 0 decimals is a
        // whole-number elevation (`format!`'s rounding, the same rule
        // `format_length` prints at), and more decimals keep what the level has.
        assert_eq!(
            contour_label_format(12.5, crate::model::Unit::Metre, 0),
            "12",
            "a whole-number elevation, format!'s half-to-even rounding"
        );
        assert_eq!(
            contour_label_format(12.5, crate::model::Unit::Metre, 1),
            "12.5"
        );
        assert_eq!(
            contour_label_format(12.5, crate::model::Unit::Metre, 6),
            "12.5",
            "trailing zeros trim at any count"
        );
        assert_eq!(
            contour_label_format(12.345678, crate::model::Unit::Metre, 2),
            "12.35"
        );
    }

    #[test]
    fn a_label_skips_characters_the_face_does_not_carry() {
        // The face carries digits and signs only; a letter is skipped (its pen
        // advances) rather than drawn wrong, so an elevation is never garbled.
        let mut overlay = OverlayLines::new();
        draw_contour_label(
            &mut overlay,
            RenderOrigin::ZERO,
            DVec3::ZERO,
            2.0,
            "12A3",
            CURVE_COLOR,
        );
        // The three digits draw; the `A` contributes nothing.
        let with_letter = overlay.depth_tested().len();

        let mut digits_only = OverlayLines::new();
        draw_contour_label(
            &mut digits_only,
            RenderOrigin::ZERO,
            DVec3::ZERO,
            2.0,
            "123",
            CURVE_COLOR,
        );
        assert_eq!(with_letter, digits_only.depth_tested().len());
    }

    // --- selection resolution ------------------------------------------------

    #[test]
    fn a_stale_object_handle_resolves_to_nothing() {
        let (topology, document, _, _) = one_wall();
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut objects, &mut meshes);
        let object = solids[0].object.expect("drawn");
        assert!(holds_object(&solids, object));

        // What an undo or a `clearObjects` leaves behind: the handle survives in
        // a selection, the entry does not.
        solids.clear();
        objects.clear();
        assert!(
            !holds_object(&solids, object),
            "a generational handle must resolve to nothing, never to a survivor"
        );
        assert!(entry_for(&solids, object).is_none());
    }

    #[test]
    fn a_rotated_entry_is_bounded_by_its_transformed_corners() {
        let (topology, _document, solid, element) = one_wall();
        let mut entry = DocumentSolid {
            pending: None,
            solid,
            stride: DisplayStride::EXACT,
            label: "IfcWall".to_owned(),
            color: DEFAULT_COLOR,
            object: None,
            transform: DAffine3::IDENTITY,
            element,
        };

        let plain = entry_corners(&topology, &entry).expect("a box is bounded");
        // A quarter turn about Z: the two-corner shortcut would keep the old
        // extremes, which for this box are not the images of the new ones.
        entry.transform = DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_2);
        let turned = entry_corners(&topology, &entry).expect("still bounded");

        let plain_max_x = plain.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        let turned_min_x = turned.iter().map(|p| p.x).fold(f64::MAX, f64::min);
        assert!(
            (plain_max_x - 2.0).abs() < 1e-9,
            "the fixture is two metres on a side"
        );
        assert!(
            (turned_min_x + 2.0).abs() < 1e-9,
            "a quarter turn about Z puts the far corner at -2 in x, which two \
             transformed corners cannot say"
        );
    }

    // --- what an idle frame costs (`PERF-1`) --------------------------------

    /// A document of `objects` boxes and `curves` drawn polylines, adopted and
    /// synced the way the app does it, with every mesh already in the cache —
    /// the state a frame finds when the user has stopped moving.
    fn a_scene_of(
        objects: u32,
        curves: u32,
    ) -> (Topology, Document, Vec<DocumentSolid>, Store, TessCache) {
        let mut topology = Topology::new();
        let mut document = Document::new();
        for index in 0..objects {
            let side = f64::from(index % 64) * 3.0;
            let row = f64::from(index / 64) * 3.0;
            let solid = box_at(&mut topology, DVec3::new(side, row, 0.0), 2.0, index + 1);
            let element = document.add_element(ElementClass::Wall);
            document
                .element_mut(element)
                .expect("just added")
                .set_solid(Some(solid))
                .expect("a wall may carry a solid");
        }
        let tolerance = *document.tolerance();
        for index in 0..curves {
            let base = f64::from(index);
            let points: Vec<DVec3> = (0..10)
                .map(|step| DVec3::new(base + f64::from(step), base, 0.0))
                .collect();
            document.add_curve(
                crate::model::DrawnCurve::polyline(points, &tolerance).expect("distinct points"),
            );
        }

        let mut solids = Vec::new();
        let mut store = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topology, &document, &mut solids, &mut store, &mut meshes);
        (topology, document, solids, store, meshes)
    }

    /// **`PERF-1`'s measurement, kept so the next agent can re-run it rather
    /// than re-derive it.** Ignored by default because it is a stopwatch, not an
    /// assertion — a timing threshold in the gate is a flaky gate:
    ///
    /// ```text
    /// cargo test --release --manifest-path crate/Cargo.toml --lib \
    ///     -- --ignored --nocapture what_an_idle_frame_costs
    /// ```
    ///
    /// It prints the two costs the row trades against each other at the scale
    /// the brief names: the overlay producers over ~2k objects (what *every*
    /// frame paid) against the key that now decides whether to run them (what an
    /// idle frame pays instead). The uniform-write half of the row cannot be
    /// measured here — `queue.write_buffer` needs a GPU — and is reported as the
    /// call count it removes: one per drawn object per frame, to zero.
    ///
    /// **`PERF-2` moved the third figure.** The key used to fold every drawn
    /// curve's points in, so its cost grew with the document — 10.7 µs at 50
    /// ten-point curves against the 30 ns the two stamps alone reached with no
    /// curves at all. The document's own revision stamp replaced that leg, so
    /// the third measurement below is no longer a hypothetical floor: it is the
    /// same key over a curveless document, and it must now come out at the cost
    /// of the key measured above it. A gap that reopens means something started
    /// reading the model per frame again.
    #[test]
    #[ignore = "a stopwatch, not an assertion: see the doc comment for the command"]
    fn what_an_idle_frame_costs() {
        use std::time::Instant;

        use crate::geometry::overlay::{digest_selection, Digest, OverlayKey};

        const OBJECTS: u32 = 2_000;
        const CURVES: u32 = 50;
        const FRAMES: u32 = 20;
        /// The key's own loops run far more often than the rebuild's, because
        /// `PERF-2` left the key at tens of *nanoseconds*: 20 samples of that is
        /// a reading of [`Instant`]'s resolution rather than of the key, and it
        /// was doubling between runs while the work stayed the same.
        const KEY_SAMPLES: u32 = 200_000;

        let (topology, document, solids, store, mut meshes) = a_scene_of(OBJECTS, CURVES);
        let selected: Vec<ObjectId> = solids
            .iter()
            .filter_map(|entry| entry.object)
            .take(1)
            .collect();
        // The producers take the set (`TOOL-184`); the digest folds the slice,
        // because a key covers an ordered input.
        let selected_set: HashSet<ObjectId> = selected.iter().copied().collect();

        // Before: what `rebuild_overlay` did on every frame, wireframe on.
        let mut overlay = OverlayLines::new();
        let started = Instant::now();
        for _ in 0..FRAMES {
            overlay.clear();
            Frame {
                topology: &topology,
                tol: &tol(),
                meshes: &mut meshes,
                solids: &solids,
                objects: &store,
            }
            .wireframe(&mut overlay, &selected_set);
            draw_curves(&mut overlay, &document, meshes.origin(), &[]);
            Frame {
                topology: &topology,
                tol: &tol(),
                meshes: &mut meshes,
                solids: &solids,
                objects: &store,
            }
            .selection(&mut overlay, &selected_set);
        }
        let rebuild = started.elapsed() / FRAMES;
        let lines = overlay.vertex_count();

        // After: what an idle frame pays to decide it can skip all of that.
        let started = Instant::now();
        let mut last = None;
        let mut skipped = 0;
        for _ in 0..KEY_SAMPLES {
            let mut digest = Digest::new();
            digest_selection(&mut digest, &selected, &[]);
            digest.vec3(meshes.origin().offset());
            let key = OverlayKey::new(
                topology.topology_revision(),
                store.object_revision(),
                document.document_revision(),
                digest,
            );
            if last == Some(key) {
                skipped += 1;
            }
            last = Some(key);
        }
        let key = started.elapsed() / KEY_SAMPLES;

        // The same key over a document with no drawn curves. Before `PERF-2`
        // this was the stamps-only floor the key above could not reach; it is
        // now what that key *is*, and the two figures agreeing is the
        // measurement that the frame no longer reads the model.
        let curveless = Document::new();
        let started = Instant::now();
        for _ in 0..KEY_SAMPLES {
            let mut digest = Digest::new();
            digest_selection(&mut digest, &selected, &[]);
            digest.vec3(meshes.origin().offset());
            let _ = OverlayKey::new(
                topology.topology_revision(),
                store.object_revision(),
                curveless.document_revision(),
                digest,
            );
        }
        let floor = started.elapsed() / KEY_SAMPLES;

        println!(
            "PERF-1/PERF-2 at {OBJECTS} objects / {CURVES} curves ({lines} overlay vertices):\n  \
             rebuild {rebuild:?} per frame\n  \
             key     {key:?} per frame\n  \
             key (no curves: since PERF-2 the same measurement) {floor:?} per frame\n  \
             skipped {skipped}/{} frames after the first",
            KEY_SAMPLES - 1
        );
        assert_eq!(
            skipped,
            KEY_SAMPLES - 1,
            "an untouched scene must produce one key, or the measurement is of \
             a rebuild that would still happen"
        );
    }

    // -- TOOL-183: the byte-budgeted quantum --------------------------------

    /// The stub drain: a queue, a budget and the two closures the pure side
    /// can supply — the upload is the same stub `sync_objects`'s tests use;
    /// the bounds-sync records the [`MeshId`]s it was asked to rebuild.
    struct DrainHarness {
        queue: MeshQueue,
        budget: SyncBudget,
        synced: Vec<MeshId>,
    }

    impl DrainHarness {
        fn new(frame_bytes: u64) -> Self {
            Self {
                queue: MeshQueue::new(),
                budget: SyncBudget::new(frame_bytes),
                synced: Vec::new(),
            }
        }

        /// One drain over the fixture, returning the report. The bounds
        /// closure records rather than rebuilds — a real
        /// [`PickBoundsCache`] wants the retained [`crate::pick::PickMesh`]
        /// the boundary's payload holds, which the stub does not have; what
        /// the assertions read is *that the drain asked*, per upload, inside
        /// the spend.
        fn drain(
            &mut self,
            topology: &Topology,
            meshes: &mut TessCache,
            solids: &mut [DocumentSolid],
            objects: &mut Store,
        ) -> DrainReport {
            let synced = &mut self.synced;
            self.queue.drain(
                &mut self.budget,
                topology,
                &tol(),
                meshes,
                solids,
                objects,
                upload,
                |store, mesh_id| {
                    assert!(
                        store.mesh(mesh_id).is_some(),
                        "the drain must ask about a mesh the store holds"
                    );
                    synced.push(mesh_id);
                },
            )
        }
    }

    /// The heavy fixture: `terrain_entry`'s shape at 513² instead of 65² —
    /// 64× the samples, so the EXACT charge is ~54 MB, decisively over the
    /// production quantum; stride 2 ~13.6 MB, also over; and a coarsened
    /// stride-32 display ~212 kB, under it. Only the stride-hook tests need
    /// the trigger to fire: the adopt-side gate reads `entry.stride`, not
    /// the camera.
    fn heavy_terrain_entry() -> (Topology, Document, Vec<DocumentSolid>, Store, TessCache) {
        use crate::kernel::geom::{Line2, Line3, Plane};
        use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
        use crate::kernel::topo::{EdgeUse, Orientation, PCurve};

        let t = tol();
        let feature = FeatureId::new(7);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let wall = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let top_role = FaceRole::Cap(CapEnd::End);
        let base_role = FaceRole::Cap(CapEnd::Start);

        // The dome's own profile, sampled at 513² over the same 6.4 km
        // span — the sharp dome's geometry so the stride policy's error
        // arithmetic is unchanged; only the *sample count* (and with it the
        // byte charge) grew.
        let (cols, rows) = (513, 513);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let x = (i as f64 - 256.0) * 12.5;
                    let y = (j as f64 - 256.0) * 12.5;
                    (312.0 * (1.0 - (x * x + y * y) / 10_240_000.0)).max(0.0)
                })
            })
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0 / 512.0, 1.0 / 512.0, cols, rows, z)
            .expect("a valid grid");

        let corner = |j: usize| {
            let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)][j];
            DVec3::new(x, y, 0.0)
        };
        let ground = |j: usize| DVec3::new(corner(j).x, corner(j).y, -1.0);

        let mut topo = Topology::new();
        let top_v: Vec<_> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), top_role).expect("distinct faces");
                topo.add_vertex(corner(j), name(role))
            })
            .collect();
        let base_v: Vec<_> = (0..4)
            .map(|j| {
                let role = NameRole::vertex(wall((j + 3) % 4), wall(j), base_role)
                    .expect("distinct faces");
                topo.add_vertex(ground(j), name(role))
            })
            .collect();
        let straight = |topo: &Topology, a, b| {
            crate::kernel::topo::Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };
        let mut top_e = Vec::with_capacity(4);
        let mut base_e = Vec::with_capacity(4);
        let mut side_e = Vec::with_capacity(4);
        for j in 0..4 {
            let next = (j + 1) % 4;
            let curve = straight(&topo, top_v[j], top_v[next]);
            top_e.push(
                topo.add_edge(
                    top_v[j],
                    top_v[next],
                    curve,
                    name(NameRole::edge(wall(j), top_role).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
            let curve = straight(&topo, base_v[j], base_v[next]);
            base_e.push(
                topo.add_edge(
                    base_v[j],
                    base_v[next],
                    curve,
                    name(NameRole::edge(wall(j), base_role).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
            let curve = straight(&topo, top_v[j], base_v[j]);
            side_e.push(
                topo.add_edge(
                    top_v[j],
                    base_v[j],
                    curve,
                    name(NameRole::edge(wall((j + 3) % 4), wall(j)).expect("distinct faces")),
                )
                .expect("live vertices"),
            );
        }
        let pcurve = |topo: &Topology, edge: crate::kernel::topo::EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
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
                name(NameRole::Face(top_role)),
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
                name(NameRole::Face(base_role)),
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

        let mut document = Document::new();
        let element = document.add_element(ElementClass::Site);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("a site may carry a solid");
        let mut solids = Vec::new();
        let mut objects = Store::new();
        let mut meshes = cache();
        adopt_and_sync(&topo, &document, &mut solids, &mut objects, &mut meshes);
        (topo, document, solids, objects, meshes)
    }

    /// The adopt-side decision: a solid whose estimated charge exceeds the
    /// quantum is not built in line — it records `pending`, joins the
    /// queue, and draws nothing yet; a drain with a big-enough budget then
    /// lands it, object, stride and all.
    #[test]
    fn a_heavy_adopt_queues_and_the_drains_land_it() {
        let (topology, document, mut solids, mut objects, mut meshes) = heavy_terrain_entry();
        // Force the entry back to un-built, the state a fresh adopt leaves:
        // no drawable object and no pending work.
        objects.clear_meshes();
        solids[0].pending = None;
        // The 513² dome at EXACT estimates at ~54 MB of charge — decisively
        // over the production quantum the gate compares against.
        let mut harness = DrainHarness::new(SyncBudget::FRAME_BYTES);
        let mut queued: Vec<usize> = Vec::new();
        sync_objects(
            &topology,
            &document,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut Some(MeshOutcome::budgeted(&mut queued)),
            upload,
        );
        assert_eq!(
            solids[0].pending,
            Some(PendingMesh {
                stride: DisplayStride::EXACT
            }),
            "the held-over build is recorded, explicitly — never a silent skip"
        );
        assert_eq!(queued, vec![0]);
        assert!(
            !objects.object_is_drawable(solids[0].object.expect("the object handle survives")),
            "nothing is drawn until the drain lands it — and nothing wrong is drawn"
        );

        // A frame's worth of drains at the same quantum: the front entry
        // always runs, even over budget — the fail-safe that keeps a solid
        // larger than the quantum drawable at all.
        harness.queue.enqueue(queued);
        let report = harness.drain(&topology, &mut meshes, &mut solids, &mut objects);
        assert_eq!(report.uploaded, 1);
        assert_eq!(
            report.bounds_synced, 1,
            "the pick-bounds rebuild rides the same spend"
        );
        assert_eq!(report.remaining, 0);
        assert_eq!(harness.synced.len(), 1);
        assert_eq!(solids[0].pending, None);
        assert!(
            objects.object_is_drawable(solids[0].object.expect("still there")),
            "the drained entry draws exactly the mesh it queued for"
        );
    }

    /// The stride-hook side: a fired trigger whose charge exceeds the
    /// quantum is held over, and the mesh on screen — the previous
    /// stride's — stays until the drain replaces it. Queued, never wrong.
    #[test]
    fn a_held_over_stride_keeps_drawing_the_previous_mesh() {
        let (topology, _document, mut solids, mut objects, mut meshes) = heavy_terrain_entry();
        let object = solids[0].object.expect("the fixture draws the dome");
        let drawn_mesh_before = objects
            .draw_order()
            .find(|(id, _, _)| *id == object)
            .map(|(_, object, _)| object.mesh)
            .expect("drawn");

        // The camera dives close enough that the policy refines — at 513²
        // any refinement past EXACT charges ~13 MB or more, decisively over
        // the quantum, whatever stride the error rule picks. The goal
        // itself is asserted from the recorded `pending`, not assumed.
        let mut policy = test_policy();
        let mut queued: Vec<usize> = Vec::new();
        sync_stride_meshes(
            &mut policy,
            &topology,
            &overhead_camera(1_000.0),
            1000.0,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut Some(MeshOutcome::budgeted(&mut queued)),
            upload,
        );
        assert_eq!(queued, vec![0], "the re-stride is held over, not paid");
        let goal = match solids[0].pending {
            Some(pending) => pending,
            None => panic!("the held-over trigger records its goal"),
        };
        assert!(
            goal.stride > DisplayStride::EXACT,
            "a refinement the error rule genuinely chose: {goal:?}"
        );
        assert_eq!(
            solids[0].stride,
            DisplayStride::EXACT,
            "the recorded stride moves only when the drain lands — so what is on screen and what the entry records never disagree"
        );
        let drawn_mesh_after = objects
            .draw_order()
            .find(|(id, _, _)| *id == object)
            .map(|(_, object, _)| object.mesh)
            .expect("still drawn");
        assert_eq!(
            drawn_mesh_before, drawn_mesh_after,
            "the previous mesh stays on screen while the replacement waits"
        );

        // The drain lands it: the object is re-pointed, the recorded stride
        // moves, and the pending clears — one writer per fact.
        let mut harness = DrainHarness::new(SyncBudget::FRAME_BYTES);
        harness.queue.enqueue(queued);
        let report = harness.drain(&topology, &mut meshes, &mut solids, &mut objects);
        assert_eq!(report.uploaded, 1);
        assert_eq!(solids[0].stride, goal.stride);
        assert_eq!(solids[0].pending, None);
        let drawn_mesh_drained = objects
            .draw_order()
            .find(|(id, _, _)| *id == object)
            .map(|(_, object, _)| object.mesh)
            .expect("still drawn");
        assert_ne!(
            drawn_mesh_before, drawn_mesh_drained,
            "the drain re-points the object at the replacement"
        );
    }

    /// The budget accounting itself: with two entries held over and a
    /// quantum that pays for one, a drain spends at most its byte quantum —
    /// and the second entry waits for the next frame's.
    #[test]
    fn a_drain_never_exceeds_its_byte_quantum() {
        let (topology, _document, mut solids, mut objects, mut meshes) = heavy_terrain_entry();
        // A second drawn entry over a second dome solid: both queue, and
        // the quantum must split them. Built by cloning the document's own
        // route — a second element would reference the *same* solid, so the
        // second fixture is a second topology-built solid adopted fresh.
        let (topology2, _document2, mut solids2, mut _objects2, mut _meshes2) =
            heavy_terrain_entry();
        // Estimate one entry's charge at EXACT, then size the quantum to
        // hold exactly one: mesh + bounds, both from the fixture's own grid.
        let one = mesh_charge_estimate(&topology, solids[0].solid, DisplayStride::EXACT)
            + bounds_sync_charge_estimate(&topology, solids[0].solid, DisplayStride::EXACT);
        let one2 = mesh_charge_estimate(&topology2, solids2[0].solid, DisplayStride::EXACT)
            + bounds_sync_charge_estimate(&topology2, solids2[0].solid, DisplayStride::EXACT);
        assert_eq!(one, one2, "identical fixtures estimate identically");
        assert!(one > 0);
        let mut harness = DrainHarness::new(one); // exactly one entry's worth
                                                  // Hold both over by hand — the deciders' own estimates just ran
                                                  // above, so this is the queue state their `Queued` arms produce.
        solids[0].pending = Some(PendingMesh {
            stride: DisplayStride::EXACT,
        });
        solids2[0].pending = Some(PendingMesh {
            stride: DisplayStride::EXACT,
        });
        harness.queue.enqueue([0usize]);

        // Drain the first fixture's queue: the one entry runs (the front
        // always runs) and the spend is its charge — never above the
        // quantum by more than the one entry the fail-safe admits.
        let report = harness.drain(&topology, &mut meshes, &mut solids, &mut objects);
        assert_eq!(report.uploaded, 1);
        assert!(
            harness.budget.charged_last_drain() <= one,
            "one front entry, never two: {} <= {one}",
            harness.budget.charged_last_drain()
        );

        // Two entries in one queue, same quantum: the drain takes the
        // front, and the second waits — the per-frame amortisation the
        // whole mechanism exists for. One combined fixture: adopt the
        // second solid into the first topology's store is not possible
        // across two topologies, so this half of the assertion runs over a
        // single queue holding the same entry twice — the second slot dead
        // (its `pending` cleared by the first drain), which is exactly the
        // re-seat case the drain must skip without spending.
        solids[0].pending = Some(PendingMesh {
            stride: DisplayStride::EXACT,
        });
        harness.queue.enqueue([0usize, 0usize]);
        let report = harness.drain(&topology, &mut meshes, &mut solids, &mut objects);
        assert_eq!(report.uploaded, 1, "the live slot drains");
        assert_eq!(report.remaining, 0, "the dead slot is skipped, not kept");
        assert!(
            harness.budget.charged_last_drain() <= one,
            "a skipped slot spends nothing"
        );
    }

    /// A re-stride's overlap stays under the ceiling: the drain's upload
    /// replaces the object's mesh in the same frame, and the
    /// [`TessCache`] — whose budget the ceiling is — holds at most one
    /// new display entry for the swap, evicting the coldest. Asserted
    /// through the cache's own accounting: after the stride-2 drain, the
    /// charged total sits under `DISPLAY_BYTE_BUDGET`'s floor for this
    /// fixture's scale, with the old stride's entry either evicted or
    /// colder — never a second hot copy.
    #[test]
    fn a_restride_overlap_stays_under_the_ceiling() {
        let (topology, _document, mut solids, mut objects, mut meshes) = heavy_terrain_entry();
        // The fixture starts at EXACT with the exact mesh cached; queue a
        // stride-2 replacement and drain it.
        solids[0].pending = Some(PendingMesh {
            stride: DisplayStride::new(2).expect("non-zero"),
        });
        let mut harness = DrainHarness::new(SyncBudget::FRAME_BYTES);
        harness.queue.enqueue([0usize]);
        let report = harness.drain(&topology, &mut meshes, &mut solids, &mut objects);
        assert_eq!(report.uploaded, 1);
        // The ceiling is `TessCache`'s own, asserted by its tests; what is
        // pinned here is the *overlap shape* the drain creates: the cache
        // holds the exact mesh (pinned, for volumes) plus at most the new
        // stride's display entry as the hot one — the old display mesh,
        // had the camera drawn one, would be the eviction candidate, and
        // the object's GPU half is already re-pointed, so old + new are
        // never both live in the store.
        let drawn: Vec<_> = objects.draw_order().map(|(_, o, _)| o.mesh).collect();
        assert_eq!(drawn.len(), 1, "one object, one live mesh — the new one");
        assert!(
            meshes.content_bytes() <= TessCache::DISPLAY_BYTE_BUDGET,
            "the cache's own ceiling holds across the swap"
        );
    }

    /// The trigger does not re-fire while a change waits: the recorded
    /// stride state moves at the *decision*, so a second hook call with
    /// the entry still queued fires nothing.
    #[test]
    fn a_held_over_stride_does_not_refire_while_queued() {
        let (topology, _document, mut solids, mut objects, mut meshes) = heavy_terrain_entry();
        let mut policy = test_policy();
        let mut queued: Vec<usize> = Vec::new();
        for _ in 0..2 {
            sync_stride_meshes(
                &mut policy,
                &topology,
                &overhead_camera(1_000.0),
                1000.0,
                &tol(),
                &mut meshes,
                &mut solids,
                &mut objects,
                &mut Some(MeshOutcome::budgeted(&mut queued)),
                upload,
            );
        }
        assert_eq!(
            queued.len(),
            1,
            "the second call found the state already recorded and fired nothing"
        );
    }

    /// Small work the budget admits still runs inline — the re-stride
    /// path's ~4 ms case is not amortised into visibility.
    #[test]
    fn a_small_restride_stays_inline() {
        let (topology, _document, mut solids, mut objects, mut meshes) = terrain_entry();
        let mut policy = test_policy();
        let mut queued: Vec<usize> = Vec::new();
        // Far enough out that the policy coarsens to the cap: stride 32's
        // charge at this grid is ~160 kB, under the production quantum.
        sync_stride_meshes(
            &mut policy,
            &topology,
            &overhead_camera(50_000.0),
            1000.0,
            &tol(),
            &mut meshes,
            &mut solids,
            &mut objects,
            &mut Some(MeshOutcome::budgeted(&mut queued)),
            upload,
        );
        assert!(queued.is_empty(), "nothing joins the queue");
        assert_eq!(solids[0].pending, None);
        assert_eq!(
            solids[0].stride,
            DisplayStride::new(32).expect("the cap"),
            "the change ran inline and recorded itself"
        );
    }
}
