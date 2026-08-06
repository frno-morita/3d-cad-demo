//! Gumball transform widget: procedural handle geometry, [`Gumball::hit_test`],
//! and drag -> transform math. Owned by task `4.0`.
//!
//! Handles hold a constant screen size via [`OrbitCamera::pixels_per_metre_at`],
//! which under perspective depends on the distance to the gumball origin and is
//! constant under orthographic projection. This is the detail most
//! implementations get wrong.
//!
//! **Everything here is f64** (`AGENTS.md` invariant 2). The widget's output is
//! a transform applied to model geometry, so narrowing it would cap the accuracy
//! of every move, rotate and scale at the f32 resolution of the model bound
//! (~1e-3 m at 1e4 m, D8) — a hundred times coarser than
//! `Tolerance::DEFAULT_JOIN`, which is what decides whether the moved geometry
//! still joins.
//!
//! # The widget is one rigid screen-space object
//!
//! Every dimension below is a fraction of a single pixel size (`size_px`, the
//! one knob Rhino also exposes), converted to metres **once**, by the scale at
//! the gumball origin. That single conversion is the whole trick:
//!
//! - Scaling per handle *point* instead would give the near end of an axis a
//!   different scale from the far end, shearing the widget as it turns toward the
//!   viewer — the arrowheads would swell and shrink while the drag axis stayed
//!   put.
//! - Because the geometry is proportional to the origin's depth, changing camera
//!   distance scales the whole configuration about the eye, which is a symmetry
//!   of the perspective projection. The widget's image is therefore *identical*
//!   at every zoom level, not merely similar — and that is asserted, exactly,
//!   rather than within a visual tolerance.
//!
//! The same scale converts the caller's pick radius from pixels to metres, so
//! hit testing measures a screen distance without this module knowing about the
//! camera (the pattern `pick.rs` establishes: the caller converts the click
//! radius, the intersector stays camera-free). It is an approximation only in
//! that it uses the origin's depth for handles that extend toward or away from
//! the viewer — which is not an approximation *of the widget*, since being rigid
//! at the origin's depth is what the widget is defined to be.
//!
//! # Frame, not axes
//!
//! The widget is positioned and oriented by a [`CPlane`], whose constructor
//! already guarantees an orthonormal right-handed frame. That is what makes
//! "align to Object / CPlane / World" (Phase 4) three ways of producing one type
//! rather than three code paths, and it is the extension **D16** was decided to
//! protect: a face-derived CPlane keeps the face's own `u`, so aligning to an
//! object and aligning to a CPlane built from that object's face agree.

use crate::camera::{OrbitCamera, Ray};
use crate::command::parser::Angle;
use crate::cplane::CPlane;
use crate::kernel::tol::Tolerance;
use crate::pick::Aabb;
use glam::{DAffine3, DVec2, DVec3};

/// Handle dimensions as fractions of [`Gumball::size_px`].
///
/// One knob rather than a struct of eleven pixel counts, for the same reason
/// Rhino ships one "gumball size" preference: the proportions are a *design*,
/// and a caller free to set them individually is a caller free to make two
/// handles overlap. `handles_stay_further_apart_than_the_pick_radius` measures
/// exactly that separation, so retuning any constant here is checked rather
/// than eyeballed.
///
/// At the default 88 px: shaft 0..88, arrowhead 74..88, scale marker at 61.6,
/// arc at radius 49.3 spanning 15..75 degrees (so its ends clear the axis lines
/// by 12.8 px), planar quad 12.3..24.6 on both in-plane axes (its far corner
/// clears the arc by 14.5 px).
const SHAFT: f64 = 1.0;
const HEAD_LENGTH: f64 = 0.16;
const HEAD_HALF_WIDTH: f64 = 0.055;
const SCALE_MARKER: f64 = 0.70;
const ARC_RADIUS: f64 = 0.56;
const ARC_START_DEG: f64 = 15.0;
const ARC_SWEEP_DEG: f64 = 60.0;
const PLANAR_NEAR: f64 = 0.14;
const PLANAR_FAR: f64 = 0.28;

/// Chords per rotation arc. At a 60 degree sweep this is 5 degrees per segment,
/// whose sag is 0.05 px at the default size — below one pixel, which is the only
/// budget an overlay curve has. Hit testing runs against these same chords, so
/// what is drawn is what is grabbable.
const ARC_SEGMENTS: usize = 12;

/// Smallest scale factor a drag may produce.
///
/// A factor of zero collapses the object into its own plane and a negative one
/// mirrors it; neither is undoable by continuing the drag, because both have
/// already destroyed the distance the factor is measured from. Rhino refuses to
/// flip a scale handle for the same reason. Clamping — rather than returning
/// `None` — keeps [`Drag::transform`] total and invertible, so a caller cannot
/// receive a singular transform and has nothing to special-case.
const MIN_SCALE_FACTOR: f64 = 1e-4;

/// Pointer tolerance in device pixels, matching the Phase 3 snap budget.
///
/// Not a widget dimension: it describes the input device, not the drawing, which
/// is why [`Gumball::hit_test`] takes it as an argument instead of deriving it
/// from `size_px`.
pub const DEFAULT_PICK_RADIUS_PX: f64 = 10.0;

/// One of the frame's three axes. Not a raw index (invariant 7's reasoning
/// applied to the frame): an index would make `axis + 1` compile.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// The other two axes in cyclic order, so `u.cross(v) == self` in a
    /// right-handed frame. Every plane this module builds — rotation planes,
    /// planar-move quads — is spanned by this pair, which is what keeps their
    /// windings consistently counter-clockwise about the handle axis.
    pub const fn companions(self) -> (Self, Self) {
        match self {
            Self::X => (Self::Y, Self::Z),
            Self::Y => (Self::Z, Self::X),
            Self::Z => (Self::X, Self::Y),
        }
    }
}

/// What a handle does when dragged.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum HandleKind {
    /// Slide along one axis. Drawn as an arrow from the origin.
    Translate,
    /// Slide within the plane perpendicular to the handle axis. Drawn as a
    /// filled quad offset along both in-plane axes.
    PlanarTranslate,
    /// Turn about the handle axis. Drawn as an arc in the perpendicular plane.
    Rotate,
    /// Stretch along the handle axis. Drawn as a marker on the axis.
    Scale,
}

impl HandleKind {
    /// Rank used to break a hit-test tie; lower wins. Documented on
    /// [`Gumball::hit_test`], where the ordering is justified — it is not
    /// arbitrary and it is not the declaration order, so it is written out.
    const fn priority(self) -> u8 {
        match self {
            Self::PlanarTranslate => 0,
            Self::Scale => 1,
            Self::Translate => 2,
            Self::Rotate => 3,
        }
    }
}

/// One grabbable part of the widget: a kind plus the axis it acts on.
///
/// For [`HandleKind::PlanarTranslate`] and [`HandleKind::Rotate`] the axis is
/// the plane's **normal**, so `Handle::new(Rotate, Axis::Z)` turns about Z in
/// the XY plane of the frame.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Handle {
    kind: HandleKind,
    axis: Axis,
}

impl Handle {
    pub const fn new(kind: HandleKind, axis: Axis) -> Self {
        Self { kind, axis }
    }

    pub const fn kind(self) -> HandleKind {
        self.kind
    }

    pub const fn axis(self) -> Axis {
        self.axis
    }
}

/// Every handle the widget has: 3 arrows, 3 planar quads, 3 arcs, 3 scale
/// markers. Listed in hit-test priority order so the iteration in
/// [`Gumball::hit_test`] visits the winner first and the ranking below only ever
/// has to confirm it.
pub const HANDLES: [Handle; 12] = [
    Handle::new(HandleKind::PlanarTranslate, Axis::X),
    Handle::new(HandleKind::PlanarTranslate, Axis::Y),
    Handle::new(HandleKind::PlanarTranslate, Axis::Z),
    Handle::new(HandleKind::Scale, Axis::X),
    Handle::new(HandleKind::Scale, Axis::Y),
    Handle::new(HandleKind::Scale, Axis::Z),
    Handle::new(HandleKind::Translate, Axis::X),
    Handle::new(HandleKind::Translate, Axis::Y),
    Handle::new(HandleKind::Translate, Axis::Z),
    Handle::new(HandleKind::Rotate, Axis::X),
    Handle::new(HandleKind::Rotate, Axis::Y),
    Handle::new(HandleKind::Rotate, Axis::Z),
];

/// The transform widget: a frame plus a screen size.
///
/// Deliberately *stateless with respect to dragging* — a drag is a separate
/// [`Drag`] value holding the frame it started from. A gumball that mutated
/// itself mid-drag would make the anchor it measures against move with the
/// thing being measured, which is the classic accumulating-drift bug in
/// transform widgets.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Gumball {
    frame: CPlane,
    size_px: f64,
}

impl Gumball {
    /// Overall widget size in device pixels: the length of one axis arrow.
    pub const DEFAULT_SIZE_PX: f64 = 88.0;

    pub const fn new(frame: CPlane) -> Self {
        Self {
            frame,
            size_px: Self::DEFAULT_SIZE_PX,
        }
    }

    /// `None` unless `size_px` is finite and positive. A zero-size widget is not
    /// a small widget: it is twelve handles at the same point, all reporting
    /// distance zero.
    pub fn with_size_px(self, size_px: f64) -> Option<Self> {
        (size_px.is_finite() && size_px > 0.0).then_some(Self { size_px, ..self })
    }

    /// Placed at the centre of a selection's bounds and oriented to `frame` —
    /// the Phase 4 placement rule. `bounds` is the selection's world-space box
    /// (`pick::Aabb`, already f64 and already checked).
    pub fn at_bounds_centre(bounds: &Aabb, frame: &CPlane, tol: &Tolerance) -> Option<Self> {
        let centre = (bounds.min() + bounds.max()) * 0.5;
        Some(Self::new(CPlane::new(
            centre,
            frame.x_axis(),
            frame.y_axis(),
            tol,
        )?))
    }

    /// Move the widget without reorienting it (gumball "relocate").
    pub fn relocate(&self, origin: DVec3, tol: &Tolerance) -> Option<Self> {
        let frame = CPlane::new(origin, self.frame.x_axis(), self.frame.y_axis(), tol)?;
        Some(Self { frame, ..*self })
    }

    /// Reorient the widget in place, keeping its own origin ("align to
    /// Object / CPlane / World" — the caller supplies the frame, which is why
    /// all three alignments are one method).
    pub fn align_to(&self, frame: &CPlane, tol: &Tolerance) -> Option<Self> {
        let frame = CPlane::new(self.frame.origin(), frame.x_axis(), frame.y_axis(), tol)?;
        Some(Self { frame, ..*self })
    }

    pub const fn frame(&self) -> &CPlane {
        &self.frame
    }

    pub const fn size_px(&self) -> f64 {
        self.size_px
    }

    pub const fn origin(&self) -> DVec3 {
        self.frame.origin()
    }

    /// Metres per device pixel at the gumball origin: the single conversion the
    /// whole widget is built from (see the module docs).
    ///
    /// `None` when the viewport is degenerate or the origin is at or behind the
    /// perspective eye — the case where a bare `f64` would hand back a mirrored
    /// or infinite scale and draw the widget inside out. The caller's answer is
    /// to draw no gumball at all, which is the same "no hit" path
    /// `pixels_per_metre_at` was made an `Option` for.
    pub fn world_per_pixel(&self, camera: &OrbitCamera, viewport_height_px: f64) -> Option<f64> {
        let per_metre = camera.pixels_per_metre_at(self.origin(), viewport_height_px)?;
        let per_pixel = 1.0 / per_metre;
        (per_pixel.is_finite() && per_pixel > 0.0).then_some(per_pixel)
    }

    /// World-space size of one widget unit: `world_per_pixel * size_px`.
    fn unit(&self, world_per_pixel: f64) -> Option<f64> {
        let unit = world_per_pixel * self.size_px;
        (unit.is_finite() && unit > 0.0).then_some(unit)
    }

    /// Geometry for one handle, in world space.
    pub fn shape(&self, handle: Handle, world_per_pixel: f64) -> Option<HandleShape> {
        let unit = self.unit(world_per_pixel)?;
        let (u, v, n) = basis(&self.frame, handle.axis());
        let origin = self.origin();

        let shape = match handle.kind() {
            HandleKind::Translate => {
                let tip = origin + n * (unit * SHAFT);
                let neck = origin + n * (unit * (SHAFT - HEAD_LENGTH));
                let half = unit * HEAD_HALF_WIDTH;
                // The head is two crossed barbs rather than a cone: the overlay
                // is a line pipeline (`0.8`), and two barbs in the frame's own
                // perpendicular axes read as an arrowhead from any direction
                // that is not exactly down the axis — where the arrow is not
                // grabbable anyway, since `axis_param` refuses that ray.
                HandleShape {
                    handle,
                    strokes: vec![
                        vec![origin, tip],
                        vec![neck + u * half, tip, neck - u * half],
                        vec![neck + v * half, tip, neck - v * half],
                    ],
                    region: None,
                    marker: None,
                }
            }
            HandleKind::Rotate => {
                let radius = unit * ARC_RADIUS;
                let start = ARC_START_DEG.to_radians();
                let sweep = ARC_SWEEP_DEG.to_radians();
                let points = (0..=ARC_SEGMENTS)
                    .map(|i| {
                        let angle = start + sweep * (i as f64) / (ARC_SEGMENTS as f64);
                        origin + (u * angle.cos() + v * angle.sin()) * radius
                    })
                    .collect();
                HandleShape {
                    handle,
                    strokes: vec![points],
                    region: None,
                    marker: None,
                }
            }
            HandleKind::Scale => HandleShape {
                handle,
                strokes: Vec::new(),
                region: None,
                marker: Some(origin + n * (unit * SCALE_MARKER)),
            },
            HandleKind::PlanarTranslate => {
                let (near, far) = (unit * PLANAR_NEAR, unit * PLANAR_FAR);
                // Wound counter-clockwise about `n`, which is what the inside
                // test below and any filled draw both assume.
                let corners = [
                    origin + u * near + v * near,
                    origin + u * far + v * near,
                    origin + u * far + v * far,
                    origin + u * near + v * far,
                ];
                HandleShape {
                    handle,
                    strokes: vec![vec![
                        corners[0], corners[1], corners[2], corners[3], corners[0],
                    ]],
                    region: Some(corners),
                    marker: None,
                }
            }
        };

        shape.is_finite().then_some(shape)
    }

    /// Geometry for every handle, in [`HANDLES`] order.
    ///
    /// Allocates: a widget is redrawn a few dozen times a second at most, and
    /// per-handle vectors keep the strokes addressable by handle so highlighting
    /// the hit one costs no second pass.
    pub fn shapes(&self, world_per_pixel: f64) -> Option<Vec<HandleShape>> {
        HANDLES
            .iter()
            .map(|handle| self.shape(*handle, world_per_pixel))
            .collect()
    }

    /// The handle under a pointer ray, or `None` if the pointer is further than
    /// `pick_radius_px` from every handle.
    ///
    /// Distances are measured in world space against the same geometry
    /// [`Gumball::shape`] draws, then divided by `world_per_pixel` to get
    /// pixels — so what is visible is what is grabbable, arcs included.
    ///
    /// **Candidates are ranked by kind first, then by distance**, mirroring
    /// `3.0`'s "kind priority, then pixel ranking". Strict priority is load
    /// bearing in two places, both of which are tested:
    ///
    /// - The axis arrow's shaft passes straight through its own scale marker,
    ///   so `Scale` must outrank `Translate` or the scale handle could never be
    ///   grabbed.
    /// - `Rotate` ranks **last** because an arc seen edge-on projects onto an
    ///   axis line — in a top view the arcs about X and Y collapse onto the
    ///   drawn Y and X arrows. Ranking rotation above translation would make
    ///   the arrows unusable in exactly the plan and elevation views this
    ///   application is for.
    ///
    /// Two known limitations, neither worth depth-sorting a twelve-handle
    /// widget over: at the origin all three shafts meet, so a click there
    /// resolves to `Axis::X` by list order; and in a view where two frame axes
    /// project onto the same screen line, a near miss on a high-priority
    /// handle beats a dead hit on a low-priority one.
    pub fn hit_test(
        &self,
        ray: &Ray,
        world_per_pixel: f64,
        pick_radius_px: f64,
        tol: &Tolerance,
    ) -> Option<HandleHit> {
        self.unit(world_per_pixel)?;
        if !pick_radius_px.is_finite() || pick_radius_px < 0.0 {
            return None;
        }

        let mut best: Option<HandleHit> = None;
        for handle in HANDLES {
            let Some(shape) = self.shape(handle, world_per_pixel) else {
                continue;
            };
            let Some((distance, point)) = self.nearest(&shape, ray, tol) else {
                continue;
            };
            let distance_px = distance / world_per_pixel;
            if !distance_px.is_finite() || distance_px > pick_radius_px {
                continue;
            }
            let candidate = HandleHit {
                handle,
                distance_px,
                point,
            };
            let better = match &best {
                None => true,
                Some(current) => candidate.rank() < current.rank(),
            };
            if better {
                best = Some(candidate);
            }
        }
        best
    }

    /// Nearest point of one handle's geometry to a ray, and its distance in
    /// metres. `None` only for a handle with no geometry at all, which no kind
    /// currently produces.
    fn nearest(&self, shape: &HandleShape, ray: &Ray, tol: &Tolerance) -> Option<(f64, DVec3)> {
        // A filled quad is a hit anywhere inside it, so it short-circuits at
        // distance zero; its outline is in `strokes` too, which is what answers
        // for a pointer just outside, or for a view where the quad is edge-on
        // and `ray_plane` refuses.
        if let Some(corners) = shape.region {
            let (_, _, normal) = basis(&self.frame, shape.handle.axis());
            if let Some(point) = ray_plane(ray, self.origin(), normal, tol) {
                if inside_convex_quad(&corners, normal, point) {
                    return Some((0.0, point));
                }
            }
        }

        let mut best = shape
            .marker
            .map(|marker| (ray_point_distance(ray, marker), marker));

        for stroke in &shape.strokes {
            for pair in stroke.windows(2) {
                let (distance, point) = ray_segment_distance(ray, pair[0], pair[1]);
                let replace = match best {
                    Some((current, _)) => distance < current,
                    None => true,
                };
                if replace {
                    best = Some((distance, point));
                }
            }
        }
        best
    }

    /// Start a drag on `handle`, anchoring it to where `ray` currently meets the
    /// handle's axis or plane.
    ///
    /// `None` when that meeting is not well defined: the ray runs along the axis
    /// (translate, scale), lies in the rotation or motion plane (rotate, planar
    /// translate), meets it behind the pointer, or — for scale and rotate —
    /// grabs the frame origin itself, where there is no length or angle to
    /// measure a change against. Refused rather than substituted, because every
    /// substitute here is a drag that moves geometry in a direction the user did
    /// not point at.
    pub fn begin_drag(&self, handle: Handle, ray: &Ray, tol: &Tolerance) -> Option<Drag> {
        let axis = handle.axis();
        let anchor = match handle.kind() {
            HandleKind::Translate => Anchor::Along(axis_param(ray, &self.frame, axis, tol)?),
            HandleKind::Scale => {
                let along = axis_param(ray, &self.frame, axis, tol)?;
                if along <= tol.linear() {
                    return None;
                }
                Anchor::Along(along)
            }
            HandleKind::PlanarTranslate => Anchor::InPlane(plane_uv(ray, &self.frame, axis, tol)?),
            HandleKind::Rotate => {
                let uv = plane_uv(ray, &self.frame, axis, tol)?;
                if uv.length() <= tol.linear() {
                    return None;
                }
                Anchor::Turn {
                    last: uv.y.atan2(uv.x),
                    total: 0.0,
                }
            }
        };
        Some(Drag {
            handle,
            frame: self.frame,
            anchor,
        })
    }
}

/// Drawable geometry for one handle, in world space.
///
/// Three primitives because the overlay has three: polylines, one filled convex
/// quad, and a point the overlay draws as a screen-space marker. Fields are read
/// through accessors so a later task can add one (a colour, a highlight flag)
/// without touching the construction site, of which there is exactly one.
#[derive(Clone, Debug, PartialEq)]
pub struct HandleShape {
    handle: Handle,
    strokes: Vec<Vec<DVec3>>,
    region: Option<[DVec3; 4]>,
    marker: Option<DVec3>,
}

impl HandleShape {
    pub const fn handle(&self) -> Handle {
        self.handle
    }

    /// Open polylines, each with at least two points.
    pub fn strokes(&self) -> &[Vec<DVec3>] {
        &self.strokes
    }

    /// The filled quad, wound counter-clockwise about the handle axis. Only
    /// [`HandleKind::PlanarTranslate`] has one; its outline is also in
    /// [`HandleShape::strokes`], so a caller that draws only lines still draws
    /// the handle.
    pub const fn region(&self) -> Option<[DVec3; 4]> {
        self.region
    }

    /// A point to draw as a screen-space marker. Only [`HandleKind::Scale`] has
    /// one.
    pub const fn marker(&self) -> Option<DVec3> {
        self.marker
    }

    fn is_finite(&self) -> bool {
        self.strokes
            .iter()
            .flatten()
            .chain(self.region.iter().flatten())
            .chain(self.marker.iter())
            .all(|p| p.is_finite())
    }
}

/// Which handle a pointer ray found, and how close it came.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct HandleHit {
    handle: Handle,
    distance_px: f64,
    point: DVec3,
}

impl HandleHit {
    pub const fn handle(&self) -> Handle {
        self.handle
    }

    /// Distance from the pointer to the handle, in device pixels.
    pub const fn distance_px(&self) -> f64 {
        self.distance_px
    }

    /// The point on the handle nearest the ray — where a snap marker or drag
    /// readout goes.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// Sort key: kind first, then pixel distance. See [`Gumball::hit_test`].
    fn rank(&self) -> (u8, f64) {
        (self.handle.kind().priority(), self.distance_px)
    }
}

/// How far a drag has moved, in the units the dragged handle measures.
///
/// Separating the delta from the transform is what leaves room for the Phase 4
/// "numeric entry mid-drag": typing `3.5` builds a `DragDelta` directly and
/// hands it to the same [`Drag::transform`] the pointer feeds, with no second
/// code path to keep in agreement. The rotation delta is an
/// [`Angle`](crate::command::parser::Angle) rather than a bare `f64` for the
/// same reason the parser's is — the command line types degrees, everything
/// downstream wants radians, and a field name is not a unit.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum DragDelta {
    /// Metres along the handle axis.
    Along(f64),
    /// Metres in the handle plane, as `(u, v)` components of the frame's two
    /// in-plane axes.
    InPlane(DVec2),
    /// Rotation about the handle axis, accumulated across the whole drag, so it
    /// passes a half turn instead of wrapping back.
    Turn(Angle),
    /// Dimensionless stretch along the handle axis, `1.0` being unchanged.
    Factor(f64),
}

impl DragDelta {
    fn turn(radians: f64) -> Option<Self> {
        Angle::from_radians(radians).map(Self::Turn)
    }
}

/// What a drag remembers between pointer moves.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Anchor {
    /// Parameter along the handle axis where the drag started, in metres from
    /// the frame origin.
    Along(f64),
    /// In-plane coordinates where the drag started, in metres.
    InPlane(DVec2),
    /// Rotation needs two numbers: the last angle seen, to measure a step
    /// against, and the running total, because a step is only meaningful modulo
    /// a turn.
    Turn { last: f64, total: f64 },
}

/// One drag in progress: the handle, the frame as it was when the drag started,
/// and the anchor the delta is measured from.
///
/// **Deliberately not `Copy`.** A rotation drag accumulates turns, and a `Copy`
/// value would let `let mut d = drag;` fork that accumulator silently — the
/// copy's total would stop advancing while the original's kept going, and the
/// widget would jump the moment the caller used the wrong one.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    handle: Handle,
    frame: CPlane,
    anchor: Anchor,
}

impl Drag {
    pub const fn handle(&self) -> Handle {
        self.handle
    }

    /// The frame as it was when the drag began. Transforms are built about this
    /// origin, so a caller that moves the gumball mid-drag cannot make the
    /// transform chase it.
    pub const fn frame(&self) -> &CPlane {
        &self.frame
    }

    pub const fn origin(&self) -> DVec3 {
        self.frame.origin()
    }

    /// Measure the drag at a new pointer ray.
    ///
    /// Takes `&mut self` because rotation is path dependent: the pointer angle
    /// only ever reports a position modulo a full turn, so the total is
    /// accumulated from wrapped steps. That is what lets a drag wind past 180
    /// degrees — a rotation widget that reports `atan2` directly snaps back at
    /// the half turn, which is the second most common gumball bug after
    /// per-point screen scaling.
    ///
    /// `None` for the degenerate configurations [`Gumball::begin_drag`] lists.
    /// A caller should hold the last good delta rather than treating `None` as
    /// zero, which would snap the object back to its start.
    pub fn delta_from_ray(&mut self, ray: &Ray, tol: &Tolerance) -> Option<DragDelta> {
        let (frame, axis) = (self.frame, self.handle.axis());
        match (self.handle.kind(), &mut self.anchor) {
            (HandleKind::Translate, Anchor::Along(start)) => {
                let now = axis_param(ray, &frame, axis, tol)?;
                Some(DragDelta::Along(now - *start))
            }
            (HandleKind::Scale, Anchor::Along(start)) => {
                let now = axis_param(ray, &frame, axis, tol)?;
                let factor = now / *start;
                factor.is_finite().then_some(DragDelta::Factor(factor))
            }
            (HandleKind::PlanarTranslate, Anchor::InPlane(start)) => {
                let now = plane_uv(ray, &frame, axis, tol)?;
                Some(DragDelta::InPlane(now - *start))
            }
            (HandleKind::Rotate, Anchor::Turn { last, total }) => {
                let uv = plane_uv(ray, &frame, axis, tol)?;
                if uv.length() <= tol.linear() {
                    return None;
                }
                let now = uv.y.atan2(uv.x);
                *total += wrap_to_pi(now - *last);
                *last = now;
                DragDelta::turn(*total)
            }
            // Unreachable: `begin_drag` is the only constructor and pairs every
            // kind with its own anchor. Refused rather than asserted, because a
            // mismatched numeric entry reaching here is a caller bug, not a
            // reason to panic mid-drag.
            _ => None,
        }
    }

    /// The world transform for a delta: what to apply to the dragged geometry's
    /// placement.
    ///
    /// A [`DAffine3`] rather than a `DMat4` because none of these four
    /// operations is projective, and an affine cannot represent a perspective
    /// row that would silently ruin the geometry it multiplied. Callers holding
    /// `DMat4` placements convert with `DMat4::from`.
    ///
    /// Rotation and scale are built about the frame origin, so the frame origin
    /// is a fixed point. Every returned transform is finite and invertible:
    /// translations and rotations always are, and the scale factor is clamped
    /// to [`MIN_SCALE_FACTOR`].
    ///
    /// `None` when the delta does not match the handle's kind, or is not finite.
    pub fn transform(&self, delta: DragDelta) -> Option<DAffine3> {
        let (u, v, n) = basis(&self.frame, self.handle.axis());
        let origin = self.origin();

        let affine = match (self.handle.kind(), delta) {
            (HandleKind::Translate, DragDelta::Along(distance)) => {
                if !distance.is_finite() {
                    return None;
                }
                DAffine3::from_translation(n * distance)
            }
            (HandleKind::PlanarTranslate, DragDelta::InPlane(offset)) => {
                if !offset.is_finite() {
                    return None;
                }
                DAffine3::from_translation(u * offset.x + v * offset.y)
            }
            (HandleKind::Rotate, DragDelta::Turn(angle)) => {
                DAffine3::from_translation(origin)
                    * DAffine3::from_axis_angle(n, angle.radians())
                    * DAffine3::from_translation(-origin)
            }
            (HandleKind::Scale, DragDelta::Factor(factor)) => {
                if !factor.is_finite() {
                    return None;
                }
                let factor = factor.max(MIN_SCALE_FACTOR);
                let scale = match self.handle.axis() {
                    Axis::X => DVec3::new(factor, 1.0, 1.0),
                    Axis::Y => DVec3::new(1.0, factor, 1.0),
                    Axis::Z => DVec3::new(1.0, 1.0, factor),
                };
                // Conjugated by the frame, so the stretch is along the handle
                // axis rather than along world X/Y/Z. `CPlane` supplies both
                // halves, and its inverse is a transpose rather than a general
                // inversion.
                self.frame.to_world_transform()
                    * DAffine3::from_scale(scale)
                    * self.frame.from_world_transform()
            }
            _ => return None,
        };

        affine.is_finite().then_some(affine)
    }
}

/// One of the frame's axes as a world-space unit vector.
fn frame_axis(frame: &CPlane, axis: Axis) -> DVec3 {
    match axis {
        Axis::X => frame.x_axis(),
        Axis::Y => frame.y_axis(),
        Axis::Z => frame.z_axis(),
    }
}

/// `(u, v, n)` for a handle axis: the two in-plane directions and the axis
/// itself, with `u.cross(v) == n`.
fn basis(frame: &CPlane, axis: Axis) -> (DVec3, DVec3, DVec3) {
    let (u, v) = axis.companions();
    (
        frame_axis(frame, u),
        frame_axis(frame, v),
        frame_axis(frame, axis),
    )
}

/// Where the ray comes closest to the frame's `axis` line, as a signed distance
/// from the frame origin in metres.
///
/// `None` when the ray is within `tol.angular()` of parallel to the axis. That
/// test is `|d x a|`, the *sine* of the angle between two unit vectors, for the
/// same reason `ray_triangle`'s edge-on test is: it is dimensionless and
/// scale-free, so it does not drift with the widget's size on screen.
fn axis_param(ray: &Ray, frame: &CPlane, axis: Axis, tol: &Tolerance) -> Option<f64> {
    let direction = ray.direction();
    let axis_dir = frame_axis(frame, axis);
    let sine = direction.cross(axis_dir).length();
    if !sine.is_finite() || sine <= tol.angular() {
        return None;
    }
    let offset = ray.origin() - frame.origin();
    let cosine = direction.dot(axis_dir);
    let t = (offset.dot(axis_dir) * cosine - offset.dot(direction)) / (sine * sine);
    let param = offset.dot(axis_dir) + t * cosine;
    param.is_finite().then_some(param)
}

/// Where the ray meets the plane through the frame origin perpendicular to
/// `axis`, in that plane's `(u, v)` coordinates in metres.
fn plane_uv(ray: &Ray, frame: &CPlane, axis: Axis, tol: &Tolerance) -> Option<DVec2> {
    let (u, v, normal) = basis(frame, axis);
    let point = ray_plane(ray, frame.origin(), normal, tol)?;
    let offset = point - frame.origin();
    let uv = DVec2::new(offset.dot(u), offset.dot(v));
    uv.is_finite().then_some(uv)
}

/// Ray/plane intersection. `normal` must be unit length, which makes
/// `direction . normal` the sine of the angle between ray and plane — the same
/// scale-free edge-on test as [`axis_param`].
///
/// `None` for an edge-on ray and for an intersection behind the pointer: under
/// perspective the far side of the vanishing line maps to negative `t`, and
/// accepting it would mirror the drag.
fn ray_plane(ray: &Ray, origin: DVec3, normal: DVec3, tol: &Tolerance) -> Option<DVec3> {
    let denominator = ray.direction().dot(normal);
    if !denominator.is_finite() || denominator.abs() <= tol.angular() {
        return None;
    }
    let t = (origin - ray.origin()).dot(normal) / denominator;
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    let point = ray.at(t);
    point.is_finite().then_some(point)
}

/// Inclusive inside test for a convex quad wound counter-clockwise about
/// `normal`, for a `point` already known to be in its plane.
fn inside_convex_quad(corners: &[DVec3; 4], normal: DVec3, point: DVec3) -> bool {
    (0..4).all(|i| {
        let edge = corners[(i + 1) % 4] - corners[i];
        edge.cross(point - corners[i]).dot(normal) >= 0.0
    })
}

/// Distance from a ray to a point, in metres. The ray is a half-line, so a
/// point behind the origin is measured from the origin.
fn ray_point_distance(ray: &Ray, point: DVec3) -> f64 {
    let t = (point - ray.origin()).dot(ray.direction()).max(0.0);
    (ray.at(t) - point).length()
}

/// Distance from a point to a segment, and the closest point on it.
fn point_segment_distance(point: DVec3, a: DVec3, b: DVec3) -> (f64, DVec3) {
    let edge = b - a;
    let length_squared = edge.length_squared();
    let s = if length_squared > 0.0 {
        ((point - a).dot(edge) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = a + edge * s;
    ((point - closest).length(), closest)
}

/// Distance between a ray (half-line) and a segment, and the closest point on
/// the *segment* — which is what a hit reports, since that is the point on the
/// drawn handle.
///
/// Exact, not sampled. The objective is a convex quadratic over
/// `{t >= 0} x {s in [0, 1]}`, so either the unconstrained solution is feasible
/// or the minimum lies on the boundary, whose three edges each reduce to a 1D
/// clamped projection. Skew segments make the closest pair interior to both, so
/// the endpoint-only shortcut a `min` over vertices would take is wrong here —
/// and it is wrong in the direction that makes a handle silently unpickable.
fn ray_segment_distance(ray: &Ray, a: DVec3, b: DVec3) -> (f64, DVec3) {
    let (origin, direction) = (ray.origin(), ray.direction());
    let edge = b - a;
    let edge_squared = edge.length_squared();
    let along = direction.dot(edge);
    // |edge|^2 - (d . edge)^2 == |edge|^2 sin^2(d, edge): zero when the segment
    // is parallel to the ray or has collapsed to a point.
    let denominator = edge_squared - along * along;
    let offset = origin - a;

    if denominator > 0.0 {
        let s = (offset.dot(edge) - offset.dot(direction) * along) / denominator;
        let t = s * along - offset.dot(direction);
        if (0.0..=1.0).contains(&s) && t >= 0.0 {
            let closest = a + edge * s;
            return ((ray.at(t) - closest).length(), closest);
        }
    }

    // Boundary: the ray against each endpoint, and the ray's own origin against
    // the segment.
    let mut best = (ray_point_distance(ray, a), a);
    for candidate in [
        (ray_point_distance(ray, b), b),
        point_segment_distance(origin, a, b),
    ] {
        if candidate.0 < best.0 {
            best = candidate;
        }
    }
    best
}

/// Wrap an angle into `(-pi, pi]`, so a rotation step across the seam reads as
/// the short way round rather than as a full turn backwards.
fn wrap_to_pi(radians: f64) -> f64 {
    let wrapped = radians.rem_euclid(std::f64::consts::TAU);
    if wrapped > std::f64::consts::PI {
        wrapped - std::f64::consts::TAU
    } else {
        wrapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{OrbitCamera, Projection};
    use glam::{DMat3, DMat4};
    use std::f64::consts::{PI, TAU};

    const TIGHT: f64 = 1e-12;
    const LOOSE: f64 = 1e-9;
    /// Viewport height and aspect used by the projection tests.
    const HEIGHT_PX: f64 = 1000.0;
    const ASPECT: f64 = 1.6;
    /// Metres per pixel for the tests that do not involve a camera: 1 px = 1 cm,
    /// so one widget unit is 0.88 m and a pixel figure in the constants above
    /// reads as centimetres.
    const WPP: f64 = 0.01;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Pixels as a world length at [`WPP`].
    fn metres(pixels: f64) -> f64 {
        pixels * WPP
    }

    fn ray(origin: DVec3, direction: DVec3) -> Ray {
        Ray::new(origin, direction).expect("test ray has a usable direction")
    }

    /// The deltas are compared with a tolerance, never with `==`: they come out
    /// of a division by a squared sine, so 1.25 arrives as 1.2499999999999996
    /// and an exact comparison would be testing the rounding, not the geometry.
    fn along(delta: DragDelta) -> f64 {
        match delta {
            DragDelta::Along(distance) => distance,
            other => panic!("expected a distance, got {other:?}"),
        }
    }

    fn in_plane(delta: DragDelta) -> DVec2 {
        match delta {
            DragDelta::InPlane(offset) => offset,
            other => panic!("expected an in-plane offset, got {other:?}"),
        }
    }

    fn factor(delta: DragDelta) -> f64 {
        match delta {
            DragDelta::Factor(factor) => factor,
            other => panic!("expected a factor, got {other:?}"),
        }
    }

    /// A ray arriving at `target` from `distance` metres away, so `target` is on
    /// the ray.
    fn ray_at(target: DVec3, direction: DVec3, distance: f64) -> Ray {
        let unit = direction.normalize();
        ray(target - unit * distance, unit)
    }

    /// A frame that is neither the world frame nor axis aligned, at an origin
    /// away from the world origin: everything here must be expressed in the
    /// frame, and a hardcoded world axis or a forgotten origin offset shows up
    /// here and nowhere else.
    fn tilted_frame() -> CPlane {
        CPlane::new(
            DVec3::new(3.0, -2.0, 1.5),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(-1.0, 1.0, 2.0),
            &tol(),
        )
        .expect("independent axes")
    }

    fn frames() -> [CPlane; 2] {
        [CPlane::world(), tilted_frame()]
    }

    /// Every point of a handle's geometry, in one list.
    fn shape_points(shape: &HandleShape) -> Vec<DVec3> {
        shape
            .strokes()
            .iter()
            .flatten()
            .copied()
            .chain(shape.region().into_iter().flatten())
            .chain(shape.marker())
            .collect()
    }

    // --- the widget ---------------------------------------------------------

    #[test]
    fn there_are_twelve_distinct_handles() {
        // 3 arrows, 3 planar quads, 3 arcs, 3 scale markers.
        for (i, a) in HANDLES.iter().enumerate() {
            for b in &HANDLES[i + 1..] {
                assert_ne!(a, b, "duplicate handle {a:?}");
            }
        }
        for kind in [
            HandleKind::Translate,
            HandleKind::PlanarTranslate,
            HandleKind::Rotate,
            HandleKind::Scale,
        ] {
            for axis in Axis::ALL {
                assert!(
                    HANDLES.contains(&Handle::new(kind, axis)),
                    "{kind:?} {axis:?} missing"
                );
            }
        }
    }

    #[test]
    fn the_frame_basis_is_orthonormal_and_right_handed() {
        // Every plane in this module is spanned by `companions`, so a swapped
        // pair would flip a quad's winding and reverse a rotation's sign.
        for frame in frames() {
            for axis in Axis::ALL {
                let (u, v, n) = basis(&frame, axis);
                assert!((u.cross(v) - n).length() < LOOSE, "{axis:?} not u x v");
                assert!(u.dot(v).abs() < LOOSE && u.dot(n).abs() < LOOSE);
                assert!((u.length() - 1.0).abs() < LOOSE);
            }
        }
    }

    #[test]
    fn handle_geometry_scales_linearly_with_the_pixel_scale() {
        // The widget is one rigid object: doubling metres-per-pixel doubles
        // every extent, and moves nothing relative to the origin otherwise.
        let gumball = Gumball::new(tilted_frame());
        let origin = gumball.origin();
        for handle in HANDLES {
            let single = gumball.shape(handle, WPP).expect("valid scale");
            let double = gumball.shape(handle, WPP * 2.0).expect("valid scale");
            let a = shape_points(&single);
            let b = shape_points(&double);
            assert_eq!(a.len(), b.len(), "{handle:?} changed shape with scale");
            for (p, q) in a.iter().zip(&b) {
                let drift = ((*q - origin) - (*p - origin) * 2.0).length();
                assert!(drift < LOOSE, "{handle:?} not proportional: {drift}");
            }
        }
    }

    #[test]
    fn the_arc_lies_in_its_plane_at_a_constant_radius() {
        let gumball = Gumball::new(tilted_frame());
        let unit = WPP * gumball.size_px();
        for axis in Axis::ALL {
            let (u, v, n) = basis(gumball.frame(), axis);
            let shape = gumball
                .shape(Handle::new(HandleKind::Rotate, axis), WPP)
                .expect("valid scale");
            let points = shape_points(&shape);
            assert_eq!(points.len(), ARC_SEGMENTS + 1);
            for p in &points {
                let offset = *p - gumball.origin();
                assert!(offset.dot(n).abs() < LOOSE, "arc left its plane");
                assert!(
                    (offset.length() - unit * ARC_RADIUS).abs() < LOOSE,
                    "arc radius drifted"
                );
            }
            // Swept from `u` toward `v`, which is the direction a positive
            // rotation about `n` turns.
            let first = *points.first().expect("non-empty");
            let last = *points.last().expect("non-empty");
            assert!((first - gumball.origin()).dot(u) > (last - gumball.origin()).dot(u));
            assert!((last - gumball.origin()).dot(v) > (first - gumball.origin()).dot(v));
        }
    }

    #[test]
    fn a_degenerate_screen_scale_produces_no_geometry() {
        let gumball = Gumball::new(CPlane::world());
        for bad in [0.0, -0.01, f64::NAN, f64::INFINITY] {
            assert!(
                gumball.shapes(bad).is_none(),
                "{bad} should not produce a widget"
            );
        }
        assert!(Gumball::new(CPlane::world()).with_size_px(0.0).is_none());
        assert!(Gumball::new(CPlane::world())
            .with_size_px(f64::NAN)
            .is_none());
        assert!(Gumball::new(CPlane::world()).with_size_px(120.0).is_some());
    }

    // --- constant screen size ----------------------------------------------

    /// Device pixels from the projected NDC, relative to the projected origin.
    fn pixels(camera: &OrbitCamera, point: DVec3, origin_ndc: DVec3) -> DVec2 {
        let ndc = camera
            .world_to_ndc(point, ASPECT)
            .expect("widget is in front of the eye");
        DVec2::new(
            (ndc.x - origin_ndc.x) * 0.5 * HEIGHT_PX * ASPECT,
            (ndc.y - origin_ndc.y) * 0.5 * HEIGHT_PX,
        )
    }

    #[test]
    fn the_widget_image_is_identical_at_every_camera_distance() {
        // The reason this task exists. Because the geometry is proportional to
        // the depth of the *origin*, changing camera distance scales the whole
        // configuration about the eye — a symmetry of the perspective
        // projection — so the image is not merely similar, it is the same to
        // float error. Scaling per handle point, or by euclidean distance to
        // the eye, breaks this.
        for projection in [Projection::Perspective, Projection::Orthographic] {
            let mut reference: Option<Vec<DVec2>> = None;
            for distance in [2.0, 25.0, 400.0, 5_000.0] {
                let mut camera = OrbitCamera {
                    distance,
                    ..Default::default()
                };
                camera.set_projection(projection);
                // The widget sits at the pivot, which is what the scaling
                // argument above is about.
                let gumball = Gumball::new(CPlane::world());
                let wpp = gumball
                    .world_per_pixel(&camera, HEIGHT_PX)
                    .expect("pivot is visible");
                let origin_ndc = camera
                    .world_to_ndc(gumball.origin(), ASPECT)
                    .expect("visible");
                let image: Vec<DVec2> = gumball
                    .shapes(wpp)
                    .expect("valid scale")
                    .iter()
                    .flat_map(|shape| {
                        shape_points(shape)
                            .into_iter()
                            .map(|p| pixels(&camera, p, origin_ndc))
                            .collect::<Vec<_>>()
                    })
                    .collect();

                // The image must also be the size it says it is: the X arrow's
                // tip is `size_px` from the origin in world units, so under an
                // axis-aligned projection its pixel offset is that number.
                match &reference {
                    None => reference = Some(image),
                    Some(first) => {
                        assert_eq!(first.len(), image.len());
                        for (a, b) in first.iter().zip(&image) {
                            let drift = (*a - *b).length();
                            assert!(
                                drift < 1e-6,
                                "{projection:?} widget moved {drift} px at distance {distance}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_projected_widget_is_the_pixel_size_it_claims() {
        // Cross-check against the projection: viewed square-on, one axis arrow
        // spans `size_px` pixels. This is what fails if the scale is inverted
        // (pixels per metre used where metres per pixel is meant) — the image
        // would still be self-consistent and still constant, but wrong by
        // orders of magnitude.
        let mut camera = OrbitCamera::default();
        camera.set_standard_view(crate::camera::StandardView::Front);
        let gumball = Gumball::new(CPlane::world());
        let wpp = gumball
            .world_per_pixel(&camera, HEIGHT_PX)
            .expect("visible");
        let origin_ndc = camera
            .world_to_ndc(gumball.origin(), ASPECT)
            .expect("front");
        // In a front view (+Y into the screen) world Z is screen up, so the Z
        // arrow lies in the screen plane and is not foreshortened.
        let shape = gumball
            .shape(Handle::new(HandleKind::Translate, Axis::Z), wpp)
            .expect("valid scale");
        let tip = shape.strokes()[0][1];
        let offset = pixels(&camera, tip, origin_ndc);
        assert!(
            (offset.length() - gumball.size_px()).abs() < 1e-6,
            "arrow measured {} px, expected {}",
            offset.length(),
            gumball.size_px()
        );
    }

    #[test]
    fn two_widgets_at_the_same_depth_are_the_same_size() {
        // `pixels_per_metre_at` uses depth along the view axis, not euclidean
        // distance to the eye. A widget pushed sideways stays on the same depth
        // plane, so it must not shrink — the classic gumball bug, asserted here
        // at the widget level rather than only at the camera's.
        let camera = OrbitCamera::default();
        let forward = camera.forward();
        let right = forward.cross(DVec3::Z).normalize();
        let centre = Gumball::new(CPlane::world())
            .relocate(camera.eye() + forward * 20.0, &tol())
            .expect("finite");
        let offset = centre
            .relocate(centre.origin() + right * 9.0, &tol())
            .expect("finite");
        let a = centre.world_per_pixel(&camera, HEIGHT_PX).expect("visible");
        let b = offset.world_per_pixel(&camera, HEIGHT_PX).expect("visible");
        assert!((a - b).abs() < LOOSE, "off-axis widget scaled {a} vs {b}");
    }

    #[test]
    fn a_widget_behind_the_eye_has_no_screen_scale() {
        let camera = OrbitCamera::default();
        let behind = Gumball::new(CPlane::world())
            .relocate(camera.eye() - camera.forward() * 5.0, &tol())
            .expect("finite");
        assert!(behind.world_per_pixel(&camera, HEIGHT_PX).is_none());
        // And a degenerate viewport has none either, at any position.
        let visible = Gumball::new(CPlane::world());
        assert!(visible.world_per_pixel(&camera, 0.0).is_none());
    }

    // --- hit testing --------------------------------------------------------

    /// A point on the given handle that nothing else is closer to, in frame
    /// coordinates scaled by [`WPP`].
    fn grab_point(frame: &CPlane, handle: Handle) -> DVec3 {
        let (u, v, n) = basis(frame, handle.axis());
        let origin = frame.origin();
        match handle.kind() {
            // Between the scale marker and the tip.
            HandleKind::Translate => origin + n * metres(0.9 * Gumball::DEFAULT_SIZE_PX),
            HandleKind::Scale => origin + n * metres(SCALE_MARKER * Gumball::DEFAULT_SIZE_PX),
            HandleKind::PlanarTranslate => {
                let mid = metres((PLANAR_NEAR + PLANAR_FAR) * 0.5 * Gumball::DEFAULT_SIZE_PX);
                origin + u * mid + v * mid
            }
            HandleKind::Rotate => {
                let radius = metres(ARC_RADIUS * Gumball::DEFAULT_SIZE_PX);
                let angle = (ARC_START_DEG + ARC_SWEEP_DEG * 0.5).to_radians();
                origin + (u * angle.cos() + v * angle.sin()) * radius
            }
        }
    }

    /// A ray onto a handle's grab point from the direction that handle is
    /// naturally viewed from: across the axis for the two axis handles, face-on
    /// for the two planar ones.
    ///
    /// Not one generic direction for all twelve, which was tried and is wrong:
    /// a ray aimed at the rotation arc from an arbitrary angle *continues* and
    /// can pass through a planar quad's interior, where the filled region
    /// legitimately reports a nearer hit. That is the hit test working, not
    /// failing, so the test aims the way a user points instead.
    fn pointer_at(frame: &CPlane, handle: Handle) -> Ray {
        let target = grab_point(frame, handle);
        let (u, _, n) = basis(frame, handle.axis());
        match handle.kind() {
            HandleKind::Translate | HandleKind::Scale => ray_at(target, -u, 6.0),
            HandleKind::Rotate | HandleKind::PlanarTranslate => ray_at(target, -n, 6.0),
        }
    }

    #[test]
    fn aiming_at_a_handle_finds_that_handle() {
        // Runs in a tilted frame too: a hit test that had a world axis baked in
        // would pass in the world frame alone.
        for frame in frames() {
            let gumball = Gumball::new(frame);
            for handle in HANDLES {
                let target = grab_point(&frame, handle);
                let pointer = pointer_at(&frame, handle);
                let hit = gumball
                    .hit_test(&pointer, WPP, DEFAULT_PICK_RADIUS_PX, &tol())
                    .unwrap_or_else(|| panic!("{handle:?} not hit at its own grab point"));
                assert_eq!(hit.handle(), handle, "aimed at {handle:?}");
                assert!(
                    hit.distance_px() < 1e-6,
                    "{handle:?} at {}",
                    hit.distance_px()
                );
                assert!((hit.point() - target).length() < metres(DEFAULT_PICK_RADIUS_PX));
            }
        }
    }

    #[test]
    fn the_scale_marker_outranks_the_arrow_shaft_it_sits_on() {
        // The arrow's shaft runs through its own scale marker, so both are at
        // distance zero when the marker is clicked. Without `Scale` outranking
        // `Translate` the scale handle would be unreachable.
        let gumball = Gumball::new(tilted_frame());
        let handle = Handle::new(HandleKind::Scale, Axis::Y);
        let target = grab_point(gumball.frame(), handle);
        let pointer = ray_at(target, DVec3::new(0.4, 0.2, 1.0), 5.0);

        let shaft = gumball
            .shape(Handle::new(HandleKind::Translate, Axis::Y), WPP)
            .expect("valid scale");
        let (shaft_distance, _) = gumball
            .nearest(&shaft, &pointer, &tol())
            .expect("the shaft has geometry");
        assert!(
            shaft_distance < metres(1e-6),
            "the shaft should pass through the marker; it was {shaft_distance} m away"
        );

        let hit = gumball
            .hit_test(&pointer, WPP, DEFAULT_PICK_RADIUS_PX, &tol())
            .expect("hit");
        assert_eq!(hit.handle(), handle);
    }

    #[test]
    fn an_edge_on_arc_does_not_steal_its_axis_arrow() {
        // In a top view the arcs about X and Y project onto the drawn Y and X
        // arrows. Here the pointer runs down -Z through a point on the X shaft
        // that the arc about Y passes directly above, so both are at distance
        // zero: `Rotate` ranking last is what keeps the arrow usable in the
        // plan and elevation views this application exists for.
        let gumball = Gumball::new(CPlane::world());
        let radius = ARC_RADIUS * Gumball::DEFAULT_SIZE_PX;
        let arc_angle = ARC_START_DEG + ARC_SWEEP_DEG; // nearest the X axis
        let on_shaft = DVec3::X * metres(radius * arc_angle.to_radians().sin());
        let pointer = ray_at(on_shaft, -DVec3::Z, 5.0);

        let arc = gumball
            .shape(Handle::new(HandleKind::Rotate, Axis::Y), WPP)
            .expect("valid scale");
        let (arc_distance, _) = gumball
            .nearest(&arc, &pointer, &tol())
            .expect("the arc has geometry");
        assert!(
            arc_distance / WPP < 1e-6,
            "the arc should be edge-on to this ray; it was {} px away",
            arc_distance / WPP
        );

        let hit = gumball
            .hit_test(&pointer, WPP, DEFAULT_PICK_RADIUS_PX, &tol())
            .expect("hit");
        assert_eq!(hit.handle(), Handle::new(HandleKind::Translate, Axis::X));
    }

    #[test]
    fn handles_stay_further_apart_than_the_pick_radius() {
        // The proportions at the top of this file are a design, and the design's
        // one hard requirement is that a click resolves to the handle the user
        // aimed at. Two documented exceptions, both deliberate: the three
        // shafts meet at the origin, and a scale marker sits on its own axis'
        // shaft (resolved by kind priority above).
        let gumball = Gumball::new(tilted_frame());
        let origin = gumball.origin();
        let exclusion = metres(11.0);

        let sampled: Vec<(Handle, Vec<DVec3>)> = HANDLES
            .iter()
            .map(|handle| {
                let shape = gumball.shape(*handle, WPP).expect("valid scale");
                let mut points: Vec<DVec3> = shape.marker().into_iter().collect();
                for stroke in shape.strokes() {
                    for pair in stroke.windows(2) {
                        // 40 samples per chord: at most 0.4 px apart on the
                        // longest stroke, well inside the margins measured.
                        points.extend(
                            (0..40).map(|i| pair[0] + (pair[1] - pair[0]) * (i as f64 / 39.0)),
                        );
                    }
                }
                points.retain(|p| (*p - origin).length() > exclusion);
                (*handle, points)
            })
            .collect();

        for (i, (handle_a, points_a)) in sampled.iter().enumerate() {
            for (handle_b, points_b) in &sampled[i + 1..] {
                let same_axis = handle_a.axis() == handle_b.axis();
                let scale_on_shaft = matches!(
                    (handle_a.kind(), handle_b.kind()),
                    (HandleKind::Scale, HandleKind::Translate)
                        | (HandleKind::Translate, HandleKind::Scale)
                );
                if same_axis && scale_on_shaft {
                    continue;
                }
                let gap = points_a
                    .iter()
                    .flat_map(|a| points_b.iter().map(move |b| (*a - *b).length()))
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    gap / WPP > DEFAULT_PICK_RADIUS_PX,
                    "{handle_a:?} and {handle_b:?} are only {} px apart",
                    gap / WPP
                );
            }
        }
    }

    #[test]
    fn a_pointer_clear_of_the_widget_hits_nothing() {
        let gumball = Gumball::new(tilted_frame());
        let (u, v, n) = basis(gumball.frame(), Axis::Z);
        for (target, approach) in [
            // Well beyond the arrow tip, sighted across the axis so the pointer
            // does not simply run down the shaft it is meant to be clear of.
            (
                gumball.origin() + n * metres(1.4 * Gumball::DEFAULT_SIZE_PX),
                -u,
            ),
            // Outside the arc, on the diagonal between two axes: the nearest
            // handle is the arc, 15.7 px inside.
            (gumball.origin() + (u + v).normalize() * metres(65.0), -n),
        ] {
            let pointer = ray_at(target, approach, 6.0);
            assert!(
                gumball
                    .hit_test(&pointer, WPP, DEFAULT_PICK_RADIUS_PX, &tol())
                    .is_none(),
                "{target:?} should be clear of every handle"
            );
        }
    }

    #[test]
    fn the_pick_radius_is_measured_in_pixels_and_therefore_scale_free() {
        // The same click, at two zoom levels, must resolve the same way: a
        // handle 6 px away is grabbable and one 14 px away is not, whatever a
        // pixel happens to be worth in metres.
        let gumball = Gumball::new(tilted_frame());
        let (u, _, n) = basis(gumball.frame(), Axis::Z);
        for wpp in [1e-4, WPP, 12.0] {
            let unit = wpp * gumball.size_px();
            // Measured off the arrow tip, the one part of the widget with
            // nothing else within 30 px of it, so the two offsets below are the
            // distances to the *nearest* handle and not to some third one.
            let tip = gumball.origin() + n * (unit * SHAFT);
            for (offset_px, expected) in [(6.0, true), (14.0, false)] {
                // Straight out past the tip, where the tip is the nearest point
                // of the whole widget, and sighted across the axis so the ray's
                // distance to it is that offset exactly.
                let target = tip + n * (offset_px * wpp);
                let pointer = ray_at(target, -u, 6.0 * unit);
                let hit = gumball.hit_test(&pointer, wpp, DEFAULT_PICK_RADIUS_PX, &tol());
                assert_eq!(
                    hit.is_some(),
                    expected,
                    "{offset_px} px away at scale {wpp} should hit == {expected}"
                );
            }
        }
    }

    #[test]
    fn hit_testing_refuses_degenerate_input() {
        let gumball = Gumball::new(CPlane::world());
        let pointer = ray_at(grab_point(gumball.frame(), HANDLES[0]), DVec3::Z, 5.0);
        for bad_scale in [0.0, -WPP, f64::NAN] {
            assert!(gumball
                .hit_test(&pointer, bad_scale, DEFAULT_PICK_RADIUS_PX, &tol())
                .is_none());
        }
        for bad_radius in [-1.0, f64::NAN] {
            assert!(gumball
                .hit_test(&pointer, WPP, bad_radius, &tol())
                .is_none());
        }
        // A zero radius is legitimate — it means "dead on" — and the quad, being
        // filled, is still hit at distance zero.
        assert!(gumball.hit_test(&pointer, WPP, 0.0, &tol()).is_some());
    }

    // --- drag math ----------------------------------------------------------

    /// A ray that meets the frame's `axis` line exactly `param` metres from the
    /// origin, arriving perpendicular to it.
    fn ray_onto_axis(frame: &CPlane, axis: Axis, param: f64) -> Ray {
        let (u, _, n) = basis(frame, axis);
        ray_at(frame.origin() + n * param, -u, 5.0)
    }

    /// A ray that meets the plane perpendicular to `axis` at in-plane
    /// coordinates `(a, b)` metres, arriving along the axis.
    fn ray_onto_plane(frame: &CPlane, axis: Axis, a: f64, b: f64) -> Ray {
        let (u, v, n) = basis(frame, axis);
        ray_at(frame.origin() + u * a + v * b, -n, 5.0)
    }

    #[test]
    fn a_translate_drag_moves_by_the_distance_dragged() {
        for frame in frames() {
            let gumball = Gumball::new(frame);
            for axis in Axis::ALL {
                let (_, _, n) = basis(&frame, axis);
                let mut drag = gumball
                    .begin_drag(
                        Handle::new(HandleKind::Translate, axis),
                        &ray_onto_axis(&frame, axis, 2.0),
                        &tol(),
                    )
                    .expect("perpendicular ray");
                let delta = drag
                    .delta_from_ray(&ray_onto_axis(&frame, axis, 3.25), &tol())
                    .expect("perpendicular ray");
                assert!((along(delta) - 1.25).abs() < LOOSE, "{axis:?}: {delta:?}");

                let moved = drag.transform(delta).expect("finite");
                let start = DVec3::new(-4.0, 7.0, 2.0);
                let drift = (moved.transform_point3(start) - (start + n * 1.25)).length();
                assert!(drift < LOOSE, "{axis:?} translated wrongly by {drift}");
                // A translation moves everything equally and rotates nothing.
                assert!(moved.matrix3.abs_diff_eq(DMat3::IDENTITY, TIGHT));
            }
        }
    }

    #[test]
    fn numeric_entry_and_the_pointer_share_one_transform_path() {
        // Phase 4's "numeric entry mid-drag": typing a distance builds the same
        // `DragDelta` the pointer produces, so there is no second code path.
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        let (_, _, n) = basis(&frame, Axis::X);
        let drag = gumball
            .begin_drag(
                Handle::new(HandleKind::Translate, Axis::X),
                &ray_onto_axis(&frame, Axis::X, 1.0),
                &tol(),
            )
            .expect("perpendicular ray");
        let typed = drag
            .transform(DragDelta::Along(3.5))
            .expect("finite")
            .translation;
        assert!((typed - n * 3.5).length() < LOOSE);

        // And the same for a typed angle, which arrives from the parser in
        // degrees and reaches here as radians.
        let rotate = gumball
            .begin_drag(
                Handle::new(HandleKind::Rotate, Axis::Z),
                &ray_onto_plane(&frame, Axis::Z, 0.5, 0.0),
                &tol(),
            )
            .expect("in-plane ray");
        let ninety = Angle::from_degrees(90.0).expect("finite");
        let (u, v, _) = basis(&frame, Axis::Z);
        let turned = rotate
            .transform(DragDelta::Turn(ninety))
            .expect("finite")
            .transform_point3(frame.origin() + u);
        assert!((turned - (frame.origin() + v)).length() < LOOSE);
    }

    #[test]
    fn a_planar_drag_stays_in_its_plane() {
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        for axis in Axis::ALL {
            let (u, v, n) = basis(&frame, axis);
            let mut drag = gumball
                .begin_drag(
                    Handle::new(HandleKind::PlanarTranslate, axis),
                    &ray_onto_plane(&frame, axis, 0.4, 0.4),
                    &tol(),
                )
                .expect("ray along the normal");
            let delta = drag
                .delta_from_ray(&ray_onto_plane(&frame, axis, 1.4, -0.6), &tol())
                .expect("ray along the normal");
            assert!(
                (in_plane(delta) - DVec2::new(1.0, -1.0)).length() < LOOSE,
                "{delta:?}"
            );

            let moved = drag.transform(delta).expect("finite").translation;
            assert!((moved - (u - v)).length() < LOOSE, "{axis:?} moved wrongly");
            assert!(moved.dot(n).abs() < LOOSE, "{axis:?} left its plane");
        }
    }

    #[test]
    fn a_rotate_drag_turns_about_the_frame_axis_through_the_frame_origin() {
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        for axis in Axis::ALL {
            let (u, v, n) = basis(&frame, axis);
            let mut drag = gumball
                .begin_drag(
                    Handle::new(HandleKind::Rotate, axis),
                    &ray_onto_plane(&frame, axis, 0.6, 0.0),
                    &tol(),
                )
                .expect("in-plane ray");
            // A quarter turn from u toward v.
            let delta = drag
                .delta_from_ray(&ray_onto_plane(&frame, axis, 0.0, 0.6), &tol())
                .expect("in-plane ray");
            let DragDelta::Turn(angle) = delta else {
                panic!("a rotate handle must report a turn, got {delta:?}");
            };
            assert!((angle.radians() - PI / 2.0).abs() < LOOSE);

            let turned = drag.transform(delta).expect("finite");
            // The frame origin is fixed; u goes to v; the axis is unchanged.
            assert!((turned.transform_point3(frame.origin()) - frame.origin()).length() < LOOSE);
            assert!(
                (turned.transform_point3(frame.origin() + u) - (frame.origin() + v)).length()
                    < LOOSE
            );
            assert!((turned.transform_vector3(n) - n).length() < LOOSE);
        }
    }

    #[test]
    fn a_rotate_drag_accumulates_past_a_half_turn() {
        // The second most common gumball bug: reporting `atan2` directly makes a
        // drag snap back once it passes 180 degrees, because the pointer angle
        // is only ever known modulo a full turn.
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        let mut drag = gumball
            .begin_drag(
                Handle::new(HandleKind::Rotate, Axis::Z),
                &ray_onto_plane(&frame, Axis::Z, 0.7, 0.0),
                &tol(),
            )
            .expect("in-plane ray");

        let steps = 60;
        let sweep = 3.0 * TAU;
        let mut previous = 0.0;
        for i in 1..=steps {
            let target = sweep * (i as f64) / (steps as f64);
            let pointer = ray_onto_plane(&frame, Axis::Z, 0.7 * target.cos(), 0.7 * target.sin());
            let DragDelta::Turn(angle) =
                drag.delta_from_ray(&pointer, &tol()).expect("in-plane ray")
            else {
                panic!("expected a turn");
            };
            assert!(
                angle.radians() > previous,
                "turn went backwards at step {i}: {} then {}",
                previous,
                angle.radians()
            );
            assert!((angle.radians() - target).abs() < LOOSE, "step {i} drifted");
            previous = angle.radians();
        }
        assert!((previous - sweep).abs() < LOOSE, "total was {previous}");
    }

    #[test]
    fn a_scale_drag_stretches_only_along_its_own_axis() {
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        for axis in Axis::ALL {
            let (u, v, n) = basis(&frame, axis);
            let mut drag = gumball
                .begin_drag(
                    Handle::new(HandleKind::Scale, axis),
                    &ray_onto_axis(&frame, axis, 2.0),
                    &tol(),
                )
                .expect("perpendicular ray");
            let delta = drag
                .delta_from_ray(&ray_onto_axis(&frame, axis, 3.0), &tol())
                .expect("perpendicular ray");
            assert!((factor(delta) - 1.5).abs() < LOOSE, "{delta:?}");

            let scaled = drag.transform(delta).expect("finite");
            let origin = frame.origin();
            assert!((scaled.transform_point3(origin) - origin).length() < LOOSE);
            assert!((scaled.transform_point3(origin + n) - (origin + n * 1.5)).length() < LOOSE);
            // The two in-plane axes are untouched: this is an axis stretch, not
            // a uniform scale, and not a world-axis stretch.
            assert!((scaled.transform_point3(origin + u) - (origin + u)).length() < LOOSE);
            assert!((scaled.transform_point3(origin + v) - (origin + v)).length() < LOOSE);
        }
    }

    #[test]
    fn a_scale_drag_never_produces_a_singular_transform() {
        // Dragging a scale handle back through the origin asks for a zero or
        // negative factor: zero collapses the object into a plane and negative
        // mirrors it, and neither is undone by continuing the drag, because both
        // have destroyed the length the factor is measured from.
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        let mut drag = gumball
            .begin_drag(
                Handle::new(HandleKind::Scale, Axis::X),
                &ray_onto_axis(&frame, Axis::X, 2.0),
                &tol(),
            )
            .expect("perpendicular ray");
        for param in [1.0, 0.5, 1e-9, 0.0, -0.5, -5.0] {
            let delta = drag
                .delta_from_ray(&ray_onto_axis(&frame, Axis::X, param), &tol())
                .expect("perpendicular ray");
            let matrix = DMat4::from(drag.transform(delta).expect("finite"));
            let determinant = matrix.determinant();
            assert!(
                determinant.is_finite() && determinant >= MIN_SCALE_FACTOR * 0.5,
                "param {param} gave determinant {determinant}"
            );
            assert!(matrix.inverse().is_finite(), "param {param} not invertible");
        }
        // Grabbing the origin itself has no length to scale from.
        assert!(gumball
            .begin_drag(
                Handle::new(HandleKind::Scale, Axis::X),
                &ray_onto_axis(&frame, Axis::X, 0.0),
                &tol()
            )
            .is_none());
    }

    #[test]
    fn every_drag_transform_is_finite_and_invertible() {
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        for handle in HANDLES {
            let pointer = match handle.kind() {
                HandleKind::Translate | HandleKind::Scale => {
                    ray_onto_axis(&frame, handle.axis(), 2.0)
                }
                HandleKind::PlanarTranslate | HandleKind::Rotate => {
                    ray_onto_plane(&frame, handle.axis(), 0.8, 0.3)
                }
            };
            let drag = gumball
                .begin_drag(handle, &pointer, &tol())
                .unwrap_or_else(|| panic!("{handle:?} should start"));
            let deltas = match handle.kind() {
                HandleKind::Translate => vec![
                    DragDelta::Along(0.0),
                    DragDelta::Along(-12.5),
                    DragDelta::Along(1.0e4),
                ],
                HandleKind::PlanarTranslate => vec![
                    DragDelta::InPlane(DVec2::ZERO),
                    DragDelta::InPlane(DVec2::new(-3.0, 1.0e4)),
                ],
                HandleKind::Rotate => vec![
                    DragDelta::turn(0.0).expect("finite"),
                    DragDelta::turn(-7.5).expect("finite"),
                    DragDelta::turn(3.0 * TAU).expect("finite"),
                ],
                HandleKind::Scale => vec![
                    DragDelta::Factor(1.0),
                    DragDelta::Factor(1.0e4),
                    DragDelta::Factor(-3.0),
                    DragDelta::Factor(0.0),
                ],
            };
            for delta in deltas {
                let affine = drag
                    .transform(delta)
                    .unwrap_or_else(|| panic!("{handle:?} refused {delta:?}"));
                let matrix = DMat4::from(affine);
                assert!(matrix.is_finite(), "{handle:?} {delta:?} not finite");
                assert!(
                    matrix.determinant().abs() > 0.0 && matrix.inverse().is_finite(),
                    "{handle:?} {delta:?} is singular"
                );
            }
        }
    }

    #[test]
    fn a_delta_of_the_wrong_kind_is_refused() {
        // Numeric entry is the path that can produce one, and a widget that
        // silently reinterpreted a typed angle as a distance would move
        // geometry by 90 metres.
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        let drag = gumball
            .begin_drag(
                Handle::new(HandleKind::Translate, Axis::X),
                &ray_onto_axis(&frame, Axis::X, 1.0),
                &tol(),
            )
            .expect("perpendicular ray");
        assert!(drag.transform(DragDelta::Factor(2.0)).is_none());
        assert!(drag
            .transform(DragDelta::turn(1.0).expect("finite"))
            .is_none());
        assert!(drag.transform(DragDelta::InPlane(DVec2::ONE)).is_none());
        assert!(drag.transform(DragDelta::Along(f64::NAN)).is_none());
        assert!(drag.transform(DragDelta::Along(2.0)).is_some());
        assert!(Angle::from_radians(f64::NAN).is_none());
    }

    #[test]
    fn degenerate_drags_are_refused_rather_than_guessed() {
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        for axis in Axis::ALL {
            let (u, _, n) = basis(&frame, axis);
            // Looking straight down the axis: there is no unique point on it,
            // so a translate or scale drag has nothing to anchor to.
            let down_the_axis = ray_at(frame.origin(), n, 5.0);
            for kind in [HandleKind::Translate, HandleKind::Scale] {
                assert!(
                    gumball
                        .begin_drag(Handle::new(kind, axis), &down_the_axis, &tol())
                        .is_none(),
                    "{kind:?} {axis:?} should refuse a ray along its axis"
                );
            }
            // The same ray grabs the *centre* of the rotation plane, where
            // there is no angle to measure.
            assert!(gumball
                .begin_drag(
                    Handle::new(HandleKind::Rotate, axis),
                    &down_the_axis,
                    &tol()
                )
                .is_none());

            // Lying in the plane: rotation and planar motion are both
            // unresolvable, and the intersection is at infinity.
            let in_plane = ray_at(frame.origin() + u * 0.5, u, 5.0);
            for kind in [HandleKind::Rotate, HandleKind::PlanarTranslate] {
                assert!(
                    gumball
                        .begin_drag(Handle::new(kind, axis), &in_plane, &tol())
                        .is_none(),
                    "{kind:?} {axis:?} should refuse an edge-on ray"
                );
            }
            // And a plane met behind the pointer is refused, not mirrored: this
            // ray starts off the plane and travels away from it, so its carrier
            // meets the plane at a negative parameter.
            let behind = ray(frame.origin() + n * 5.0, n);
            assert!(gumball
                .begin_drag(
                    Handle::new(HandleKind::PlanarTranslate, axis),
                    &behind,
                    &tol()
                )
                .is_none());
        }
    }

    #[test]
    fn a_drag_measures_against_the_frame_it_started_from() {
        // Relocating the widget mid-drag must not move the transform's fixed
        // point: `Drag` holds its own copy of the frame for exactly this.
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        let drag = gumball
            .begin_drag(
                Handle::new(HandleKind::Rotate, Axis::Z),
                &ray_onto_plane(&frame, Axis::Z, 0.5, 0.0),
                &tol(),
            )
            .expect("in-plane ray");
        let moved = gumball
            .relocate(frame.origin() + DVec3::new(10.0, 10.0, 10.0), &tol())
            .expect("finite");
        assert_eq!(*drag.frame(), frame);
        assert_ne!(moved.origin(), drag.origin());

        let turned = drag
            .transform(DragDelta::turn(0.7).expect("finite"))
            .expect("finite");
        assert!((turned.transform_point3(drag.origin()) - drag.origin()).length() < LOOSE);
    }

    // --- placement ----------------------------------------------------------

    #[test]
    fn the_widget_is_placed_at_the_bounds_centre_and_oriented_to_the_frame() {
        let bounds =
            Aabb::new(DVec3::new(-2.0, 0.0, 1.0), DVec3::new(4.0, 6.0, 3.0)).expect("min <= max");
        let frame = tilted_frame();
        let gumball =
            Gumball::at_bounds_centre(&bounds, &frame, &tol()).expect("orthonormal frame");
        assert!((gumball.origin() - DVec3::new(1.0, 3.0, 2.0)).length() < LOOSE);
        // Oriented to the given frame, not to the box.
        assert!((gumball.frame().x_axis() - frame.x_axis()).length() < LOOSE);
        assert!((gumball.frame().z_axis() - frame.z_axis()).length() < LOOSE);

        // Relocate keeps the orientation; align_to keeps the origin. Together
        // they are gumball "relocate" and "align to Object/CPlane/World".
        let elsewhere = gumball
            .relocate(DVec3::new(-9.0, 9.0, 0.5), &tol())
            .expect("finite");
        assert!((elsewhere.frame().x_axis() - frame.x_axis()).length() < LOOSE);
        assert_eq!(elsewhere.origin(), DVec3::new(-9.0, 9.0, 0.5));

        let aligned = elsewhere
            .align_to(&CPlane::world(), &tol())
            .expect("orthonormal");
        assert_eq!(aligned.origin(), elsewhere.origin());
        assert!((aligned.frame().x_axis() - DVec3::X).length() < LOOSE);
        // The size survives both.
        let sized = gumball.with_size_px(120.0).expect("positive");
        assert_eq!(
            sized
                .relocate(DVec3::ZERO, &tol())
                .expect("finite")
                .size_px(),
            120.0
        );
    }

    // --- the geometric helpers ---------------------------------------------

    #[test]
    fn ray_segment_distance_is_exact_for_skew_segments() {
        // The closest pair between a ray and a skew segment is interior to
        // both, so the endpoint-only shortcut is wrong — and wrong in the
        // direction that makes a handle silently unpickable. Checked against a
        // dense sweep over the segment, with `t` solved exactly at each sample.
        let cases = [
            (
                DVec3::new(-1.0, -0.5, 0.25),
                DVec3::new(2.0, 1.5, -0.75),
                DVec3::new(0.4, -3.0, 1.0),
                DVec3::new(0.1, 1.0, -0.2),
            ),
            // Parallel to the ray, and offset from it.
            (
                DVec3::new(0.0, 1.0, 0.0),
                DVec3::new(3.0, 1.0, 0.0),
                DVec3::new(-5.0, 0.0, 0.0),
                DVec3::X,
            ),
            // Collapsed to a point.
            (
                DVec3::new(1.0, 1.0, 1.0),
                DVec3::new(1.0, 1.0, 1.0),
                DVec3::new(-2.0, 0.0, 0.0),
                DVec3::new(1.0, 0.2, 0.1),
            ),
            // Entirely behind the ray origin.
            (
                DVec3::new(-4.0, 0.0, 0.0),
                DVec3::new(-4.0, 2.0, 0.0),
                DVec3::ZERO,
                DVec3::X,
            ),
        ];
        for (a, b, origin, direction) in cases {
            let pointer = ray(origin, direction);
            let (distance, closest) = ray_segment_distance(&pointer, a, b);
            let samples = 20_000;
            let brute = (0..=samples)
                .map(|i| {
                    let s = i as f64 / samples as f64;
                    ray_point_distance(&pointer, a + (b - a) * s)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                distance <= brute + 1e-12,
                "exact {distance} worse than sampled {brute}"
            );
            assert!(
                (distance - brute).abs() < 1e-6,
                "exact {distance} disagreed with sampled {brute}"
            );
            // The reported point is on the segment, and is the distance away.
            let (on_segment, _) = point_segment_distance(closest, a, b);
            assert!(on_segment < LOOSE, "closest point left the segment");
            assert!((ray_point_distance(&pointer, closest) - distance).abs() < LOOSE);
        }
    }

    #[test]
    fn wrapping_maps_into_the_half_open_half_turn() {
        for (input, expected) in [
            (0.0, 0.0),
            (0.5, 0.5),
            (-0.5, -0.5),
            (PI, PI),
            (-PI, PI),
            (TAU, 0.0),
            (TAU + 0.25, 0.25),
            (-TAU - 0.25, -0.25),
            (3.0 * TAU + PI - 0.1, PI - 0.1),
        ] {
            let wrapped = wrap_to_pi(input);
            assert!(
                (wrapped - expected).abs() < LOOSE,
                "{input} wrapped to {wrapped}, expected {expected}"
            );
            assert!(wrapped > -PI - LOOSE && wrapped <= PI + LOOSE);
        }
    }

    #[test]
    fn the_inside_test_agrees_with_the_quad_it_is_given() {
        let frame = tilted_frame();
        let gumball = Gumball::new(frame);
        for axis in Axis::ALL {
            let (u, v, n) = basis(&frame, axis);
            let shape = gumball
                .shape(Handle::new(HandleKind::PlanarTranslate, axis), WPP)
                .expect("valid scale");
            let corners = shape.region().expect("a planar handle has a region");
            let centre = corners.iter().fold(DVec3::ZERO, |acc, c| acc + *c) / 4.0;
            assert!(inside_convex_quad(&corners, n, centre));
            for corner in corners {
                assert!(inside_convex_quad(&corners, n, corner), "corner excluded");
            }
            // Just outside each in-plane direction.
            let out = metres(PLANAR_FAR * Gumball::DEFAULT_SIZE_PX + 1.0);
            for offset in [u * out, -u * out, v * out, -v * out] {
                assert!(!inside_convex_quad(&corners, n, frame.origin() + offset));
            }
        }
    }
}
