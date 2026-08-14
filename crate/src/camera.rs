//! Z-up orbit camera with interchangeable perspective / orthographic
//! projection. Pure math: no `wgpu` or DOM dependency, so it unit-tests on the
//! host.
//!
//! Conventions: right-handed, **+Z up**, one unit = one metre. `glam`'s
//! `perspective_rh` / `orthographic_rh` both produce the `[0, 1]` depth range
//! that WebGPU expects (the `_gl` variants would be wrong here).
//!
//! **Everything here is f64** (`AGENTS.md` invariant 2). The camera is not a
//! rendering detail: unprojection feeds picking and snapping, which compare
//! against kernel geometry that is f64 throughout. A f32 camera would cap
//! screen->world accuracy at roughly a millimetre at the 1e4 m model bound (D8),
//! which is coarser than `Tolerance::DEFAULT_JOIN` — snapping would then be
//! deciding vertex identity on numbers noisier than the identity test itself.
//! The f32 conversion happens once, at `Globals` upload in `uniforms.rs`.

use glam::{DMat4, DVec2, DVec3, DVec4};

/// Projection mode. Architectural workflows need orthographic for plans and
/// elevations, and perspective for eye-level views.
///
/// **This enum crosses to JS through a mirror, not directly** (D29): the
/// annotated copy is `Projection` in `wasm_api/mirrors.rs`, which converts both
/// ways with `From`. A pure module may not carry the annotation even behind a
/// `cfg_attr`, because the invariant forbids the dependency and a target-gated
/// attribute still names it. Adding a variant here is a compile error in that
/// mirror's `From` impls, which is where you will be told about it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Projection {
    #[default]
    Perspective,
    Orthographic,
}

/// Canonical CAD viewpoints.
///
/// Mirrored in `wasm_api/mirrors.rs` for the JS boundary, for the reason given
/// on [`Projection`]. The variant order is part of that mirror's contract with
/// the chrome; do not reorder one without the other.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Iso,
}

/// A half-line in world space: everything at `origin + t * direction` for
/// `t >= 0`. The product of unprojecting a screen position.
///
/// **Fields are private and `direction` is always unit length**, which is what
/// makes the ray parameter `t` a distance in metres. Picking (`2.0`) compares
/// `t` across candidates to find the nearest hit, and snapping (`3.0`) converts
/// hit points to pixel distances — both are wrong by an arbitrary scale factor
/// if a caller can hand in an unnormalised direction. Same reasoning as
/// [`Tolerance::new`](crate::kernel::tol::Tolerance::new): the invariant is
/// cheap to enforce at construction and silent when violated.
///
/// This is deliberately **not** [`Line3`](crate::kernel::geom::Line3), which is
/// a *bounded* segment on `[0, 1]` with an unnormalised parameter, carries no
/// direction invariant, and belongs to the kernel's curve algebra. A ray is a
/// viewing construct with different endpoints (one, at infinity) and a different
/// parameterisation; unifying them would force one of the two to lie about its
/// domain.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Ray {
    origin: DVec3,
    direction: DVec3,
}

impl Ray {
    /// Checked constructor. Returns `None` unless `origin` is finite and
    /// `direction` is finite with a usable length; `direction` is normalised.
    ///
    /// Rejected rather than clamped, for the reason `Tolerance::new` rejects:
    /// a zero-length direction means the caller's geometry collapsed upstream,
    /// and substituting an arbitrary axis would hide it behind plausible-looking
    /// misses.
    pub fn new(origin: DVec3, direction: DVec3) -> Option<Self> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        // `is_finite` first, so the comparison below never sees a NaN: a NaN
        // length would make `length <= 0.0` false and slip through.
        let length = direction.length();
        if !length.is_finite() || length <= 0.0 {
            return None;
        }
        Some(Self {
            origin,
            direction: direction / length,
        })
    }

    /// Point the ray starts from.
    pub const fn origin(&self) -> DVec3 {
        self.origin
    }

    /// Unit direction of travel.
    pub const fn direction(&self) -> DVec3 {
        self.direction
    }

    /// Point at distance `t` metres along the ray.
    pub fn at(&self, t: f64) -> DVec3 {
        self.origin + self.direction * t
    }
}

/// Pitch is clamped just short of straight up/down: at exactly +/-90 degrees the
/// view direction becomes parallel to the up axis and `look_at` degenerates.
const PITCH_LIMIT: f64 = 89.0 * std::f64::consts::PI / 180.0;
const MIN_DISTANCE: f64 = 0.05;
const MAX_DISTANCE: f64 = 20_000.0;

#[derive(Clone, Debug)]
pub struct OrbitCamera {
    /// Pivot point the camera orbits and looks at, in world space.
    pub target: DVec3,
    /// Azimuth around +Z, in radians.
    pub yaw: f64,
    /// Elevation above the XY plane, in radians.
    pub pitch: f64,
    /// Distance from `target` to the eye, in metres.
    pub distance: f64,
    /// Vertical field of view in radians (also drives orthographic extents).
    pub fov_y: f64,
    pub projection: Projection,
    pub z_near: f64,
    pub z_far: f64,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        let mut cam = Self {
            target: DVec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 25.0,
            fov_y: 55.0_f64.to_radians(),
            projection: Projection::Perspective,
            z_near: 0.1,
            z_far: 5_000.0,
        };
        cam.set_standard_view(StandardView::Iso);
        cam
    }
}

/// The camera's view frame — eye, view direction and the projection's scale
/// factor — derived from the orbit parameters **once**, then read many times.
///
/// Eye and direction come off the same unit vector `d = (cp*cy, cp*sy, sp)`:
/// `eye = target + distance * d`, and `forward = -d`, which is already unit by
/// construction and so needs no normalise. Deriving them independently — which
/// is what [`OrbitCamera::eye`] and [`OrbitCamera::forward`] did, `forward`
/// calling `eye` and then normalising the result — cost **four** `sin_cos` and
/// a square root wherever both were wanted, which is every screen-scale query
/// and so once per snap candidate per pointer move (`TOOL-94`).
///
/// **Take one per query, not one per point** (`PERF-6`). Everything in here is
/// invariant across a candidate loop, and nothing lifts it for you: a loop
/// holding one camera fixed and calling an *inlined*
/// [`OrbitCamera::pixels_per_metre_at`] still measured 39.5 ns against a
/// 3.6 ns floor, because LLVM does not hoist the `sin_cos` pair — nor the
/// `tan(fov/2)`, which is ~12 ns of what remains — out of the loop by itself.
/// Hence the projection's scale factor as a field beside the frame: a value
/// carrying only `eye`/`forward` leaves most of the win on the table. Measured
/// per candidate in
/// [`Snapper::best`](crate::snap::Snapper::best): **40 ns -> 5 ns**.
///
/// A *value*, and deliberately **not** a field of [`OrbitCamera`]: that struct
/// is `Clone` with public fields, so a cached frame would have no invalidation
/// point — `orbit`, `pan`, `zoom`, `set_projection` and a bare field write are
/// all mutations (the same reason `TOOL-91` refused a snap index). The caller
/// takes one, uses it while it holds the camera still, and drops it. Holding
/// one **across** a camera mutation is the one misuse the type allows, and it
/// answers with the old camera's numbers when you do.
///
/// Fields are private so that the frame stays derivable by one rule: the room
/// this leaves (D12) is a CPlane-relative screen scale in Phase 5, which adds a
/// frame to the value rather than replacing it, and a screen-space ranking in
/// `pick.rs`, which wants exactly the frame this already is.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ViewBasis {
    eye: DVec3,
    forward: DVec3,
    scale: ViewScale,
}

/// How the projection turns a depth into the world height the viewport covers —
/// the loop-invariant half of [`OrbitCamera::pixels_per_metre_at`].
///
/// Two variants because the two projections differ in *what the scale depends
/// on*, not merely in a constant: orthographic covers the same world height
/// everywhere, and perspective's grows linearly with depth along the view axis.
/// Keeping the distinction in the type is what stops a hoisted frame from
/// quietly making the ortho scale depend on the point (`PERF-6`).
#[derive(Copy, Clone, Debug, PartialEq)]
enum ViewScale {
    /// World height of the viewport, the same at every point.
    Orthographic { world_height: f64 },
    /// `world_height = 2 * depth * half_fov_tan`, with `depth` along the view
    /// axis. `tan(fov_y / 2)` is taken once here, per frame.
    Perspective { half_fov_tan: f64 },
}

impl ViewBasis {
    /// Eye position of the frame — [`OrbitCamera::eye`]'s value, taken once.
    pub const fn eye(&self) -> DVec3 {
        self.eye
    }

    /// Unit vector from the eye toward the pivot — [`OrbitCamera::forward`]'s
    /// value, taken once, [`DVec3::ZERO`] in exactly the same degenerate cases.
    pub const fn forward(&self) -> DVec3 {
        self.forward
    }

    /// Depth of `point` along the view axis — *not* its euclidean distance to
    /// the eye, which is larger for anything off-axis. See
    /// [`OrbitCamera::pixels_per_metre_at`], whose second bullet is this
    /// distinction.
    ///
    /// Zero when the frame is degenerate (`forward` is [`DVec3::ZERO`]), which
    /// every caller must reject rather than divide by.
    pub fn depth(&self, point: DVec3) -> f64 {
        (point - self.eye).dot(self.forward)
    }

    /// [`OrbitCamera::pixels_per_metre_at`] over an already-taken frame — the
    /// same value, the same `None`s, without the trig.
    ///
    /// This is the implementation, not a second one: the camera's method is one
    /// line over this. Read its doc for what the number means and when it
    /// refuses.
    pub fn pixels_per_metre_at(&self, point: DVec3, viewport_height_px: f64) -> Option<f64> {
        if !viewport_height_px.is_finite() || viewport_height_px <= 0.0 || !point.is_finite() {
            return None;
        }
        let world_height = match self.scale {
            // Independent of `point`, deliberately: an orthographic viewport
            // covers the same world height at every depth, including behind the
            // pivot, where there is no eye to be behind.
            ViewScale::Orthographic { world_height } => world_height,
            ViewScale::Perspective { half_fov_tan } => {
                let depth = self.depth(point);
                if !depth.is_finite() || depth <= 0.0 {
                    return None;
                }
                2.0 * depth * half_fov_tan
            }
        };
        if !world_height.is_finite() || world_height <= 0.0 {
            return None;
        }
        Some(viewport_height_px / world_height)
    }
}

impl OrbitCamera {
    /// Unit vector from the pivot toward the eye, in Z-up spherical coords.
    ///
    /// One `sin_cos` pair, and unit by construction — the length is
    /// `cp^2*cy^2 + cp^2*sy^2 + sp^2 = cp^2 + sp^2 = 1` — which is what lets
    /// [`OrbitCamera::forward`] skip a normalise.
    fn orbit_dir(&self) -> DVec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        DVec3::new(cp * cy, cp * sy, sp)
    }

    /// [`OrbitCamera::forward`] from an already-computed [`orbit_dir`], keeping
    /// the degenerate cases the old `normalize_or_zero` produced as a side
    /// effect of its square root.
    ///
    /// `target - eye` is `-distance * dir`, so normalising it returned
    /// `-dir * signum(distance)` — and [`DVec3::ZERO`] whenever that vector had
    /// no usable length: `distance` zero, or any input non-finite. The public
    /// fields allow all of those even though `zoom` clamps to `MIN_DISTANCE`,
    /// and `snap.rs`, `gumball.rs` and `command/acquire.rs` all read the result,
    /// so the guard is explicit here rather than dropped (`TOOL-94`).
    ///
    /// [`orbit_dir`]: OrbitCamera::orbit_dir
    fn forward_along(&self, dir: DVec3) -> DVec3 {
        if self.distance.is_finite()
            && self.distance != 0.0
            && dir.is_finite()
            && self.target.is_finite()
        {
            -dir * self.distance.signum()
        } else {
            DVec3::ZERO
        }
    }

    /// Eye, view direction and projection scale together, for the price of one
    /// (see [`ViewBasis`]).
    ///
    /// **What a loop over many points takes once** (`PERF-6`): the frame is
    /// invariant while the camera is, so a candidate loop takes one here and
    /// calls [`ViewBasis::pixels_per_metre_at`] per point instead of
    /// [`OrbitCamera::pixels_per_metre_at`], which re-derives the whole frame
    /// every call. Nothing hoists it for you — see [`ViewBasis`].
    pub fn view_basis(&self) -> ViewBasis {
        let dir = self.orbit_dir();
        ViewBasis {
            eye: self.target + self.distance * dir,
            forward: self.forward_along(dir),
            scale: match self.projection {
                Projection::Orthographic => ViewScale::Orthographic {
                    world_height: 2.0 * self.ortho_half_height(),
                },
                Projection::Perspective => ViewScale::Perspective {
                    half_fov_tan: (self.fov_y * 0.5).tan(),
                },
            },
        }
    }

    /// Eye position derived from the orbit parameters (Z-up spherical coords).
    pub fn eye(&self) -> DVec3 {
        self.target + self.distance * self.orbit_dir()
    }

    /// Unit vector from the eye toward the pivot.
    ///
    /// [`DVec3::ZERO`] when the pivot has collapsed onto the eye or an input is
    /// non-finite — unchanged from the `normalize_or_zero` this used to be, and
    /// relied on by every caller that checks the result before dividing.
    pub fn forward(&self) -> DVec3 {
        self.forward_along(self.orbit_dir())
    }

    pub fn view(&self) -> DMat4 {
        DMat4::look_at_rh(self.eye(), self.target, DVec3::Z)
    }

    /// Half-height of the orthographic view volume at the pivot plane. Derived
    /// from the perspective FOV and distance so toggling projection preserves
    /// the framing.
    pub fn ortho_half_height(&self) -> f64 {
        self.distance * (self.fov_y * 0.5).tan()
    }

    pub fn projection_matrix(&self, aspect: f64) -> DMat4 {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            1.0
        };
        match self.projection {
            Projection::Perspective => {
                DMat4::perspective_rh(self.fov_y, aspect, self.z_near, self.z_far)
            }
            Projection::Orthographic => {
                let half_h = self.ortho_half_height().max(1e-4);
                let half_w = half_h * aspect;
                // Orthographic permits a negative near plane, so use a wide
                // symmetric range: nothing behind the pivot gets clipped.
                DMat4::orthographic_rh(-half_w, half_w, -half_h, half_h, -self.z_far, self.z_far)
            }
        }
    }

    pub fn view_projection(&self, aspect: f64) -> DMat4 {
        self.projection_matrix(aspect) * self.view()
    }

    /// The matrix that clips **render** space: the model-space
    /// [`OrbitCamera::view_projection`] with `origin`'s offset folded in —
    /// `view_proj * translate(+offset)`, exactly as
    /// [`Globals::new`](crate::uniforms::Globals::new) folds it for the shader.
    ///
    /// The renderer's two halves must test against the same frame the GPU
    /// draws with: a CPU-side cull against the model-space matrix would test
    /// the objects' render-space placements against a frustum one offset away
    /// — which is *correct at a zero origin* and wrong at site scale, the
    /// failure mode invariant 3 exists to make explicit. Composing here rather
    /// than in `renderer.rs` keeps the arithmetic where `cargo test` can reach
    /// it, the same argument the module header of `renderer.rs` makes for
    /// `Globals::new`.
    pub fn render_view_projection(
        &self,
        aspect: f64,
        origin: crate::kernel::tess::RenderOrigin,
    ) -> DMat4 {
        self.view_projection(aspect) * DMat4::from_translation(origin.offset())
    }

    /// Unproject a normalised device coordinate into a world-space ray.
    ///
    /// `ndc` is in WebGPU clip convention: `x` and `y` in `[-1, 1]` with **+y
    /// up**, so a caller converting from pixels must flip y. Screen->NDC is left
    /// to the caller because it needs the viewport, which the camera does not
    /// know about.
    ///
    /// The same code serves both projections, which is the point: the ray is
    /// built by unprojecting the near and far plane points at `ndc`, so
    /// perspective yields rays diverging from the eye and orthographic yields
    /// parallel rays with differing origins, without a branch. Note the
    /// orthographic near plane sits at `-z_far` (see `projection_matrix`), so
    /// ortho ray origins are far behind the model — `t` stays monotonic in depth,
    /// which is all picking requires.
    ///
    /// `None` when the projection is not invertible, which needs a caller to have
    /// set a degenerate `z_near == z_far` or an infinite field of view.
    pub fn ray_from_ndc(&self, ndc: DVec2, aspect: f64) -> Option<Ray> {
        let inverse = self.view_projection(aspect).inverse();
        if !inverse.is_finite() {
            return None;
        }
        let near = inverse.project_point3(DVec3::new(ndc.x, ndc.y, 0.0));
        let far = inverse.project_point3(DVec3::new(ndc.x, ndc.y, 1.0));
        Ray::new(near, far - near)
    }

    /// Project a world point into normalised device coordinates, or `None` when
    /// it cannot be represented on screen.
    ///
    /// The returned `z` is the WebGPU depth in `[0, 1]` for anything between the
    /// near and far planes. `x`/`y` outside `[-1, 1]` are returned as-is and are
    /// meaningful — a gumball handle or rubber-band endpoint may legitimately sit
    /// off-screen — so this is *not* a visibility test.
    ///
    /// `None` means the point is at or behind the perspective eye plane
    /// (`w <= 0`), where the perspective divide mirrors the point through the
    /// origin and would place a marker on the opposite side of the screen. That
    /// failure is invisible in a `DVec3` return, which is why it is an `Option`.
    /// Orthographic has no eye and so never rejects on that ground.
    pub fn world_to_ndc(&self, point: DVec3, aspect: f64) -> Option<DVec3> {
        if !point.is_finite() {
            return None;
        }
        let clip = self.view_projection(aspect) * point.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 {
            return None;
        }
        Some(clip.truncate() / clip.w)
    }

    /// How many pixels one metre at `point` covers on screen, given the viewport
    /// height in device pixels.
    ///
    /// This is what keeps gumball handles and snap markers a constant size on
    /// screen (Phase 4) and what lets snap ranking compare candidates in *pixel*
    /// distance (Phase 3).
    ///
    /// Two details that are easy to get wrong:
    ///
    /// - **Perspective scales with depth along the view axis, not with euclidean
    ///   distance to the eye.** The perspective divide uses view-space z, so a
    ///   point far off-axis has a larger euclidean distance than depth and would
    ///   be scaled too small. Orthographic is independent of `point` entirely.
    /// - **No `aspect` parameter is needed.** Pixels are square — width and
    ///   height are sampled off the same grid — so the scale is isotropic and the
    ///   vertical measure fixes it.
    ///
    /// `None` when the viewport is degenerate, or when the point is at or behind
    /// the eye under perspective, where the answer would be infinite.
    ///
    /// **One point, one frame.** This derives a whole [`ViewBasis`] per call —
    /// a `sin_cos` pair and a `tan` — which is the right trade for the callers
    /// that ask once per frame or per interaction (`gumball.rs`,
    /// `command/acquire.rs`). A loop asking per *point* takes
    /// [`OrbitCamera::view_basis`] once instead and calls
    /// [`ViewBasis::pixels_per_metre_at`]: measured 40 ns -> 5 ns per snap
    /// candidate (`PERF-6`), and LLVM will not do it for you.
    pub fn pixels_per_metre_at(&self, point: DVec3, viewport_height_px: f64) -> Option<f64> {
        self.view_basis()
            .pixels_per_metre_at(point, viewport_height_px)
    }

    /// Orbit by pointer deltas in radians.
    pub fn orbit(&mut self, delta_yaw: f64, delta_pitch: f64) {
        self.yaw = (self.yaw + delta_yaw).rem_euclid(std::f64::consts::TAU);
        self.pitch = (self.pitch + delta_pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Pan the pivot within the camera's screen plane. `dx`/`dy` are fractions
    /// of the viewport (1.0 == a full viewport height), so panning tracks the
    /// cursor at any zoom level.
    pub fn pan(&mut self, dx: f64, dy: f64, aspect: f64) {
        let view = self.view();
        // Rows of the view matrix are the camera basis vectors in world space.
        let right = DVec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x);
        let up = DVec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y);

        let half_h = self.ortho_half_height();
        let world_per_unit_y = 2.0 * half_h;
        let world_per_unit_x = world_per_unit_y * aspect.max(1e-4);

        self.target += right * (-dx * world_per_unit_x) + up * (dy * world_per_unit_y);
    }

    /// Zoom multiplicatively about the pivot. Positive `amount` moves closer.
    ///
    /// The pivot stays where it is, so what the view closes in on is the orbit
    /// target and nothing else. [`OrbitCamera::zoom_toward`] is the same dolly
    /// with a point on screen held fixed instead; this one is what a zoom with
    /// no cursor to speak of means (`0.7d`).
    pub fn zoom(&mut self, amount: f64) {
        self.distance = self.scaled_distance(amount);
    }

    /// Dolly by `amount` while keeping `anchor` where it is on screen: the
    /// wheel-zoom-at-the-cursor every CAD seat expects (`0.7d`).
    ///
    /// `anchor` is a **world-space** point on the cursor's ray — what the
    /// pointer is over. Feeding it a point *off* that ray is not an error and
    /// not useful: the anchor is what stays put, so an off-ray anchor holds
    /// something the user is not pointing at.
    ///
    /// # Why one formula covers both projections
    ///
    /// Scaling `distance` by `k` and moving the pivot to
    /// `anchor + k * (target - anchor)` moves the *eye* to
    /// `anchor + k * (eye - anchor)` — the eye
    /// slides along the line through the anchor, and the whole eye-to-anchor
    /// vector scales by `k` with its direction unchanged. Under perspective the
    /// divide is scale-invariant, so the anchor's NDC is untouched; under
    /// orthographic the view half-height is `distance * tan(fov/2)`, which
    /// scales by the same `k` as the anchor's offset from the pivot, so the
    /// ratio that *is* the NDC is untouched too. No branch on
    /// [`Projection`], and no second copy of the zoom factor: `k` is measured
    /// from what [`OrbitCamera::zoom`]'s own clamp allowed, so a step that hits
    /// [`MIN_DISTANCE`] or [`MAX_DISTANCE`] holds the anchor exactly rather
    /// than over-shooting the pivot past a distance the camera refused.
    ///
    /// Every point on the cursor ray is held, not just the anchor — the eye
    /// moves *along* that ray — so the anchor's **depth** decides the rate of
    /// approach rather than what stays under the cursor. That is why the caller
    /// anchors on the surface it hit: with the anchor further away than the
    /// geometry under the cursor, a single step can carry the eye through it.
    ///
    /// Falls back to the pivot dolly, changing nothing else, when `anchor` is
    /// not finite or the pivot has collapsed onto the eye — the same
    /// fail-closed rule the rest of this file follows, and the reason
    /// `zoom(amount)` remains the meaning of a zoom with no cursor.
    pub fn zoom_toward(&mut self, amount: f64, anchor: DVec3) {
        let next = self.scaled_distance(amount);
        let scale = next / self.distance;
        // `scale` is finite whenever both distances are, and `distance` is
        // positive by the clamp; the guard is against a caller that assembled
        // the camera by hand, and against an anchor that would carry the pivot
        // to infinity.
        if !anchor.is_finite() || !scale.is_finite() {
            self.distance = next;
            return;
        }
        let target = anchor + (self.target - anchor) * scale;
        self.distance = next;
        if target.is_finite() {
            self.target = target;
        }
    }

    /// What a zoom of `amount` leaves `distance` at: the multiplicative step and
    /// the clamp, in one place because [`OrbitCamera::zoom_toward`] needs the
    /// *allowed* change to hold its anchor and a second copy would drift.
    ///
    /// A non-finite `amount` leaves the distance alone rather than propagating:
    /// `NaN.clamp(..)` is `NaN`, and a `NaN` distance blanks every matrix the
    /// camera produces — a black viewport with no error anywhere, which is the
    /// failure mode [`Ray::new`] and `RenderOrigin::new` are both shaped to
    /// avoid.
    fn scaled_distance(&self, amount: f64) -> f64 {
        if !amount.is_finite() {
            return self.distance;
        }
        let factor = (-amount).exp();
        (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE)
    }

    pub fn set_projection(&mut self, projection: Projection) {
        self.projection = projection;
    }

    /// Snap to a canonical viewpoint, preserving `target` and `distance`.
    pub fn set_standard_view(&mut self, view: StandardView) {
        let (yaw, pitch) = match view {
            // Looking straight down / up: clamped off the pole to stay stable.
            StandardView::Top => (-std::f64::consts::FRAC_PI_2, PITCH_LIMIT),
            StandardView::Bottom => (-std::f64::consts::FRAC_PI_2, -PITCH_LIMIT),
            // Front looks along +Y, so the eye sits on -Y.
            StandardView::Front => (-std::f64::consts::FRAC_PI_2, 0.0),
            StandardView::Back => (std::f64::consts::FRAC_PI_2, 0.0),
            StandardView::Left => (std::f64::consts::PI, 0.0),
            StandardView::Right => (0.0, 0.0),
            StandardView::Iso => (
                -135.0_f64.to_radians(),
                35.264_f64.to_radians(), // classic isometric elevation
            ),
        };
        self.yaw = yaw.rem_euclid(std::f64::consts::TAU);
        self.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Frame an axis-aligned bounding box, centring the pivot and backing off
    /// far enough to fit it in view.
    pub fn fit_bounds(&mut self, min: DVec3, max: DVec3, aspect: f64) {
        self.target = (min + max) * 0.5;
        let extent = (max - min).length();
        if extent <= f64::EPSILON {
            self.distance = 10.0;
            return;
        }
        // Radius of the bounding sphere, with margin.
        let radius = extent * 0.5 * 1.25;
        let vertical = (self.fov_y * 0.5).tan();
        let horizontal = vertical * aspect.max(1e-4);
        let limiting = vertical.min(horizontal).max(1e-4);
        self.distance = (radius / limiting).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }
}

// ---------------------------------------------------------------------------
// Frustum culling (`TOOL-148`)
//
// A CPU-side axis-aligned-bounding-box test against the camera frustum, run by
// the renderer before each per-object draw call. It is deliberately the
// simplest thing that answers the question — one branch per object, no
// occlusion, no GPU predication, no draw-call batching — because its consumer
// is `TOOL-149`'s terrain tiles, where "skip the tiles behind the camera" is
// the whole of what makes per-tile work sublinear in tile count.

/// The six planes of a view frustum, inward-facing, as rows of the
/// view-projection matrix combined by Gribb–Hartmann.
///
/// A private row of [`aabb_intersects_frustum`]: the renderer builds the
/// matrix once per frame and the predicate consumes it per object, so the
/// planes are extracted once per frame rather than once per object. A
/// `[[f64; 4]; 6]` rather than a named struct because nothing else reads it —
/// the value is an intermediate, and naming it would imply an API the seam
/// does not have (D12's extension is a BVH over the same `bounds in, bool
/// out` predicate, not a richer frustum type).
///
/// Plane order: left, right, bottom, top, near, far.
fn frustum_planes(view_proj: DMat4) -> [[f64; 4]; 6] {
    let r0 = view_proj.row(0);
    let r1 = view_proj.row(1);
    let r2 = view_proj.row(2);
    let r3 = view_proj.row(3);
    let combine = |a: DVec4, b: DVec4, sign: f64| {
        let v = a + b * sign;
        [v.x, v.y, v.z, v.w]
    };
    [
        combine(r3, r0, 1.0),  // left:   row3 + row0
        combine(r3, r0, -1.0), // right:  row3 - row0
        combine(r3, r1, 1.0),  // bottom: row3 + row1
        combine(r3, r1, -1.0), // top:    row3 - row1
        // WebGPU depth is [0, 1] (`glam`'s `_rh` variants, see the module
        // header), so the near plane is row2 alone — not row3 + row2, which is
        // the [-1, 1] OpenGL form.
        [r2.x, r2.y, r2.z, r2.w], // near: row2
        combine(r3, r2, -1.0),    // far:  row3 - row2
    ]
}

/// Whether the axis-aligned box `min`..`max` — in the space `view_proj` clips
/// — intersects the frustum that matrix defines.
///
/// **The culling predicate, and the whole of `TOOL-148`'s CPU side.** One
/// matrix, one box, one boolean: the renderer tests each object's
/// render-space bounds (its local [`DrawableMesh::bounds`] pushed through its
/// [`RenderPlacement`], both render-space by construction) against
/// [`OrbitCamera::render_view_projection`], and skips the draw call when this
/// returns `false`.
///
/// The test is the standard plane-by-plane early-out: for each frustum plane,
/// the corner of the box *nearest* the plane's inward side (the "positive
/// vertex", chosen per-axis by the plane normal's sign) is tested; if that
/// corner is outside, the whole box is outside. Any box surviving all six
/// planes is reported intersecting — including boxes merely straddling a
/// plane, which is the conservative direction: a straddler is drawn, and a
/// wrong *drawn* costs a draw call where a wrong *culled* costs geometry that
/// never comes back until the camera moves.
///
/// All f64 (invariant 2), and no tolerance: this is a visibility test, not an
/// identity test — a box a hair outside the frustum is culled, which is
/// correct, and invariant 4's `Tolerance` answers "are these the same point",
/// which is never asked here.
///
/// `min <= max` is the caller's contract, as it is for every bounds consumer
/// in the renderer; a degenerate box (a point) is a legal input and reports
/// whether that point is inside.
pub fn aabb_intersects_frustum(view_proj: DMat4, min: DVec3, max: DVec3) -> bool {
    if !(min.is_finite() && max.is_finite()) {
        // A non-finite box is a defect upstream, but culling it would make it
        // invisible; drawing it lets the depth test and the eye find it. The
        // fail-open direction is deliberate, matching `Ray::new`'s refusal in
        // the other direction: a NaN here must not silently blank the scene.
        return true;
    }
    let planes = frustum_planes(view_proj);
    planes.iter().all(|&[a, b, c, d]| {
        // The positive vertex: per axis, the box corner furthest along the
        // plane's inward normal. If it is outside, every other corner is too.
        let px = if a >= 0.0 { max.x } else { min.x };
        let py = if b >= 0.0 { max.y } else { min.y };
        let pz = if c >= 0.0 { max.z } else { min.z };
        a * px + b * py + c * pz + d >= 0.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// f64 lets the tolerances here be far tighter than the f32 originals; that
    /// tightening is the point of the migration, so the constants are named.
    const TIGHT: f64 = 1e-12;
    const LOOSE: f64 = 1e-9;
    /// A representative viewport shape, so the anchored-zoom tests measure one
    /// projection rather than a spread of them.
    const ASPECT: f64 = 1.6;

    fn approx(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() < eps
    }

    fn both_projections() -> [Projection; 2] {
        [Projection::Perspective, Projection::Orthographic]
    }

    #[test]
    fn eye_respects_z_up_spherical_coords() {
        // `default()` already pivots on the origin; look from +X.
        let mut cam = OrbitCamera {
            distance: 10.0,
            yaw: 0.0,
            pitch: 0.0,
            ..Default::default()
        };
        let eye = cam.eye();
        assert!(approx(eye.x, 10.0, LOOSE), "eye was {eye:?}");
        assert!(approx(eye.y, 0.0, LOOSE));
        assert!(approx(eye.z, 0.0, LOOSE));

        // Straight overhead means the eye is on +Z.
        cam.pitch = std::f64::consts::FRAC_PI_2;
        let eye = cam.eye();
        assert!(approx(eye.z, 10.0, LOOSE), "eye was {eye:?}");
    }

    #[test]
    fn pitch_is_clamped_off_the_poles() {
        let mut cam = OrbitCamera::default();
        cam.orbit(0.0, 10.0);
        assert!(cam.pitch <= PITCH_LIMIT);
        cam.orbit(0.0, -100.0);
        assert!(cam.pitch >= -PITCH_LIMIT);
        // A degenerate view matrix would contain NaNs.
        assert!(cam.view().is_finite());
    }

    #[test]
    fn top_view_looks_down_and_is_finite() {
        let mut cam = OrbitCamera::default();
        cam.set_standard_view(StandardView::Top);
        let eye = cam.eye();
        assert!(eye.z > 0.0, "top view eye should be above target: {eye:?}");
        assert!(cam.view().is_finite());
        assert!(cam.view_projection(1.5).is_finite());
    }

    #[test]
    fn front_view_places_eye_on_negative_y() {
        // `default()` already pivots on the origin.
        let mut cam = OrbitCamera::default();
        cam.set_standard_view(StandardView::Front);
        let eye = cam.eye();
        assert!(eye.y < 0.0, "front view eye should be on -Y: {eye:?}");
        assert!(approx(eye.z, 0.0, LOOSE));
    }

    #[test]
    fn all_standard_views_produce_finite_matrices() {
        for view in [
            StandardView::Top,
            StandardView::Bottom,
            StandardView::Front,
            StandardView::Back,
            StandardView::Left,
            StandardView::Right,
            StandardView::Iso,
        ] {
            let mut cam = OrbitCamera::default();
            cam.set_standard_view(view);
            assert!(cam.view().is_finite(), "{view:?} view not finite");
            for projection in both_projections() {
                cam.set_projection(projection);
                assert!(
                    cam.view_projection(1.777).is_finite(),
                    "{view:?} + {projection:?} not finite"
                );
            }
        }
    }

    #[test]
    fn projections_use_zero_to_one_depth() {
        let cam = OrbitCamera::default();
        for projection in both_projections() {
            let mut cam = cam.clone();
            cam.set_projection(projection);
            let vp = cam.view_projection(1.0);
            // A point at the pivot must land inside the [0,1] depth range.
            let clip = vp * cam.target.extend(1.0);
            let ndc_z = clip.z / clip.w;
            assert!(
                (0.0..=1.0).contains(&ndc_z),
                "{projection:?} depth {ndc_z} outside [0,1]"
            );
        }
    }

    #[test]
    fn zoom_moves_closer_and_clamps() {
        let mut cam = OrbitCamera::default();
        let start = cam.distance;
        cam.zoom(0.5);
        assert!(cam.distance < start);
        // Excessive zoom must not invert or collapse to zero.
        for _ in 0..500 {
            cam.zoom(1.0);
        }
        assert!(cam.distance >= MIN_DISTANCE);
        for _ in 0..500 {
            cam.zoom(-1.0);
        }
        assert!(cam.distance <= MAX_DISTANCE);
    }

    // --- Anchored dolly (`0.7d`) -------------------------------------------

    /// A world point on the cursor ray at `ndc`, `past_pivot` metres beyond the
    /// plane through the pivot — what the pointer is over, which is the only
    /// kind of anchor a caller should build.
    ///
    /// Measured from the pivot plane rather than from the ray's own origin
    /// because the two projections put that origin in wildly different places:
    /// the eye under perspective, but `z_far` *behind* the model under
    /// orthographic (see `projection_matrix`). Anchoring at a fixed `t` would
    /// therefore hand the orthographic cases a point kilometres behind a camera
    /// whose view is centimetres wide, where NDC itself resolves to only ~1e-9
    /// — a fixture artefact that says nothing about the dolly.
    fn anchor_on_ray(cam: &OrbitCamera, ndc: DVec2, past_pivot: f64) -> DVec3 {
        let ray = cam.ray_from_ndc(ndc, ASPECT).expect("invertible");
        let forward = cam.forward();
        let to_pivot = (cam.target - ray.origin()).dot(forward) / ray.direction().dot(forward);
        ray.at(to_pivot + past_pivot)
    }

    #[test]
    fn zooming_toward_an_anchor_holds_it_on_screen() {
        // The defining invariant of `0.7d`: the world point under the cursor
        // keeps its place on screen through a wheel step. Deliberately measured
        // in NDC through `world_to_ndc` rather than against the formula, so a
        // sign error or a projection-dependent term cannot pass.
        for projection in both_projections() {
            for ndc in sample_ndc() {
                for depth in [2.0, 30.0, 400.0] {
                    for amount in [0.75, -0.75, 0.05] {
                        let mut cam = OrbitCamera::default();
                        cam.set_projection(projection);
                        let anchor = anchor_on_ray(&cam, ndc, depth);
                        let before = cam.world_to_ndc(anchor, ASPECT).expect("visible");
                        cam.zoom_toward(amount, anchor);
                        let after = cam.world_to_ndc(anchor, ASPECT).expect("still visible");
                        let drift = (after.truncate() - before.truncate()).length();
                        assert!(
                            drift < LOOSE,
                            "{projection:?} anchor at {ndc:?}, depth {depth}, amount {amount} \
                             drifted {drift} in NDC"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_anchor_still_holds_when_the_distance_clamps() {
        // Where a second copy of the zoom factor would break: the pivot must be
        // moved by the change the clamp *allowed*, not by the change asked for.
        for (start, amount) in [
            (MIN_DISTANCE * 1.01, 40.0),  // slams into the near clamp
            (MAX_DISTANCE * 0.99, -40.0), // and into the far one
        ] {
            for projection in both_projections() {
                let mut cam = OrbitCamera {
                    distance: start,
                    ..Default::default()
                };
                cam.set_projection(projection);
                let anchor = anchor_on_ray(&cam, DVec2::new(0.6, -0.4), 3.0);
                let before = cam.world_to_ndc(anchor, ASPECT).expect("visible");
                cam.zoom_toward(amount, anchor);
                assert!(
                    (MIN_DISTANCE..=MAX_DISTANCE).contains(&cam.distance),
                    "clamp broken: {}",
                    cam.distance
                );
                let after = cam.world_to_ndc(anchor, ASPECT).expect("still visible");
                let drift = (after.truncate() - before.truncate()).length();
                assert!(
                    drift < LOOSE,
                    "{projection:?} clamped step drifted {drift} in NDC"
                );
            }
        }
    }

    #[test]
    fn an_anchor_at_the_pivot_is_the_plain_zoom() {
        // The two entry points must not be two behaviours: anchoring on the
        // pivot is exactly what `zoom` already does, so the chrome's fallback
        // and its cursor path meet rather than diverge.
        let mut anchored = OrbitCamera::default();
        let mut plain = anchored.clone();
        let pivot = anchored.target;
        anchored.zoom_toward(0.37, pivot);
        plain.zoom(0.37);
        assert!(approx(anchored.distance, plain.distance, TIGHT));
        assert!((anchored.target - plain.target).length() < TIGHT);
    }

    #[test]
    fn an_unusable_anchor_falls_back_to_the_pivot_dolly() {
        // What a zoom with no cursor means, and the shape the JS boundary
        // relies on: a missing argument crosses as NaN, and today's behaviour
        // must survive it unchanged rather than poisoning the camera.
        for anchor in [
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::new(f64::INFINITY, 0.0, 0.0),
        ] {
            let mut anchored = OrbitCamera::default();
            let mut plain = anchored.clone();
            anchored.zoom_toward(0.4, anchor);
            plain.zoom(0.4);
            assert!(approx(anchored.distance, plain.distance, TIGHT));
            assert!((anchored.target - plain.target).length() < TIGHT);
            assert!(anchored.view_projection(ASPECT).is_finite());
        }
    }

    #[test]
    fn a_non_finite_amount_leaves_the_camera_alone() {
        // A NaN distance blanks every matrix with no error anywhere, so both
        // entry points refuse rather than propagate.
        for amount in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let start = OrbitCamera::default();
            let mut plain = start.clone();
            plain.zoom(amount);
            let mut anchored = start.clone();
            anchored.zoom_toward(amount, DVec3::new(3.0, 4.0, 5.0));
            for cam in [&plain, &anchored] {
                assert!(
                    cam.view_projection(ASPECT).is_finite(),
                    "amount {amount} produced a non-finite camera"
                );
                assert!(
                    (MIN_DISTANCE..=MAX_DISTANCE).contains(&cam.distance),
                    "amount {amount} left distance {}",
                    cam.distance
                );
            }
            // Infinite amounts are a clamp away from meaningful, so only NaN is
            // pinned to "changed nothing"; the others must merely stay sane.
            if amount.is_nan() {
                assert!(approx(plain.distance, start.distance, TIGHT));
                assert!(approx(anchored.distance, start.distance, TIGHT));
                assert!((anchored.target - start.target).length() < TIGHT);
            }
        }
    }

    #[test]
    fn an_anchored_zoom_is_reversible() {
        // Wheel down then wheel up returns the view, which is what makes the
        // gesture explorable: a drifting pivot would leave the user somewhere
        // else after a scroll they undid.
        let mut cam = OrbitCamera::default();
        let start = cam.clone();
        let anchor = anchor_on_ray(&cam, DVec2::new(-0.5, 0.25), 12.0);
        for _ in 0..8 {
            cam.zoom_toward(0.25, anchor);
        }
        for _ in 0..8 {
            cam.zoom_toward(-0.25, anchor);
        }
        assert!(approx(cam.distance, start.distance, 1e-9));
        assert!(
            (cam.target - start.target).length() < 1e-9,
            "pivot drifted to {:?} from {:?}",
            cam.target,
            start.target
        );
    }

    #[test]
    fn zooming_toward_an_anchor_approaches_it() {
        // The point of the feature, and not implied by the NDC invariant above:
        // every point on the cursor ray keeps its place on screen, so what
        // distinguishes an anchored dolly from a pivot one is that the eye ends
        // up nearer the thing the cursor is over.
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            let anchor = anchor_on_ray(&cam, DVec2::new(0.8, 0.7), 6.0);
            let before = (anchor - cam.eye()).length();
            cam.zoom_toward(0.5, anchor);
            let after = (anchor - cam.eye()).length();
            assert!(
                after < before,
                "{projection:?}: eye went from {before} m to {after} m from the anchor"
            );
        }
    }

    #[test]
    fn orthographic_framing_matches_perspective_at_pivot() {
        let cam = OrbitCamera::default();
        // Half-height at the pivot should agree between both projections,
        // which is what makes toggling visually continuous.
        let expected = cam.distance * (cam.fov_y * 0.5).tan();
        assert!(approx(cam.ortho_half_height(), expected, TIGHT));
    }

    #[test]
    fn pan_moves_target_perpendicular_to_view() {
        let mut cam = OrbitCamera::default();
        cam.set_standard_view(StandardView::Top);
        let before = cam.target;
        cam.pan(0.1, 0.0, 1.5);
        assert!((cam.target - before).length() > 0.0);
        assert!(cam.target.is_finite());
    }

    #[test]
    fn fit_bounds_centres_and_frames() {
        let mut cam = OrbitCamera::default();
        let min = DVec3::new(-5.0, -5.0, 0.0);
        let max = DVec3::new(5.0, 5.0, 10.0);
        cam.fit_bounds(min, max, 1.6);
        let centre = (min + max) * 0.5;
        assert!((cam.target - centre).length() < LOOSE);
        assert!(cam.distance > 0.0 && cam.distance.is_finite());
        assert!(cam.view_projection(1.6).is_finite());
    }

    #[test]
    fn fit_bounds_handles_degenerate_box() {
        let mut cam = OrbitCamera::default();
        cam.fit_bounds(DVec3::ZERO, DVec3::ZERO, 1.6);
        assert!(cam.distance > 0.0);
        assert!(cam.view_projection(1.6).is_finite());
    }

    // --- Ray ---------------------------------------------------------------

    #[test]
    fn a_ray_direction_is_always_unit_length() {
        let ray = Ray::new(DVec3::ZERO, DVec3::new(3.0, 4.0, 0.0)).expect("usable direction");
        assert!(approx(ray.direction().length(), 1.0, TIGHT));
        // `t` is therefore a distance in metres.
        assert!((ray.at(5.0) - DVec3::new(3.0, 4.0, 0.0)).length() < TIGHT);
    }

    #[test]
    fn a_ray_with_no_usable_direction_is_refused() {
        assert!(Ray::new(DVec3::ZERO, DVec3::ZERO).is_none());
        assert!(Ray::new(DVec3::ZERO, DVec3::new(f64::NAN, 0.0, 0.0)).is_none());
        assert!(Ray::new(DVec3::new(f64::INFINITY, 0.0, 0.0), DVec3::Z).is_none());

        // Either side of the underflow boundary in `length()`, which squares
        // components before summing. 1e-150 squares to 1e-300 and survives, so
        // it normalises to unit length like any other direction.
        let small = Ray::new(DVec3::ZERO, DVec3::new(1e-150, 0.0, 0.0)).expect("representable");
        assert!(approx(small.direction().length(), 1.0, TIGHT));

        // 1e-300 squares to 1e-600, which is not representable, so `length()`
        // reports zero and the constructor refuses. That refusal is the safe
        // outcome and is asserted rather than assumed: the alternative is
        // dividing by zero and handing picking a NaN direction that silently
        // misses everything.
        assert!(Ray::new(DVec3::ZERO, DVec3::new(1e-300, 0.0, 0.0)).is_none());
    }

    // --- Unprojection ------------------------------------------------------

    #[test]
    fn the_centre_ray_points_from_the_eye_at_the_pivot() {
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            let ray = cam.ray_from_ndc(DVec2::ZERO, 1.6).expect("invertible");
            let drift = (ray.direction() - cam.forward()).length();
            assert!(
                drift < LOOSE,
                "{projection:?} centre ray drifted by {drift}"
            );
        }
    }

    #[test]
    fn perspective_rays_all_pass_through_the_eye() {
        let cam = OrbitCamera::default();
        let eye = cam.eye();
        for ndc in sample_ndc() {
            let ray = cam.ray_from_ndc(ndc, 1.6).expect("invertible");
            // Distance from the eye to the ray's infinite line.
            let to_eye = eye - ray.origin();
            let perpendicular = to_eye - ray.direction() * to_eye.dot(ray.direction());
            assert!(
                perpendicular.length() < LOOSE,
                "ray at {ndc:?} missed the eye by {}",
                perpendicular.length()
            );
        }
    }

    #[test]
    fn orthographic_rays_are_parallel_and_offset() {
        let mut cam = OrbitCamera::default();
        cam.set_projection(Projection::Orthographic);
        let reference = cam.ray_from_ndc(DVec2::ZERO, 1.6).expect("invertible");
        let mut moved = false;
        for ndc in sample_ndc() {
            let ray = cam.ray_from_ndc(ndc, 1.6).expect("invertible");
            let drift = (ray.direction() - reference.direction()).length();
            assert!(drift < LOOSE, "ortho ray at {ndc:?} not parallel: {drift}");
            if (ray.origin() - reference.origin()).length() > 1e-6 {
                moved = true;
            }
        }
        // Parallel would be trivially satisfied by every ray being identical.
        assert!(moved, "ortho ray origins never moved across the viewport");
    }

    #[test]
    fn unprojection_and_projection_are_inverse() {
        // The defining relationship between the two new entry points: walking
        // out along an unprojected ray and projecting back must return the NDC
        // it started from, under either projection.
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            for ndc in sample_ndc() {
                let ray = cam.ray_from_ndc(ndc, 1.6).expect("invertible");
                for t in [1.0, 25.0, 400.0] {
                    let point = ray.at(t + cam.distance);
                    let back = cam.world_to_ndc(point, 1.6).expect("in front of the eye");
                    let drift = (back.truncate() - ndc).length();
                    assert!(
                        drift < LOOSE,
                        "{projection:?} round trip at {ndc:?}, t={t} drifted {drift}"
                    );
                }
            }
        }
    }

    #[test]
    fn unprojection_is_absolutely_accurate_at_the_model_bound() {
        // The reason this task exists, and deliberately **not** a round trip: a
        // round trip through one matrix and its inverse cancels the matrix's own
        // error, so it stays green even with an f32 view-projection (verified by
        // mutation). This measures against a known world point instead.
        //
        // The centre ray must pass through the pivot, by definition. D8 bounds
        // model coordinates to ~1e4 m, where f32 resolves only ~1e-3 m -- 100x
        // coarser than `Tolerance::DEFAULT_JOIN` (1e-5 m), so an f32 camera would
        // have snapping decide vertex identity on numbers noisier than the
        // identity test itself.
        for projection in both_projections() {
            let mut cam = OrbitCamera {
                target: DVec3::new(1.0e4, -1.0e4, 1.0e3),
                ..Default::default()
            };
            cam.set_projection(projection);
            let ray = cam.ray_from_ndc(DVec2::ZERO, 1.6).expect("invertible");
            // Perpendicular distance from the pivot to the ray's infinite line.
            let to_target = cam.target - ray.origin();
            let along = ray.direction() * to_target.dot(ray.direction());
            let miss = (to_target - along).length();
            assert!(
                miss < 1.0e-9,
                "{projection:?} centre ray missed the pivot by {miss} m at 1e4 m"
            );
        }
    }

    #[test]
    fn a_point_behind_the_perspective_eye_has_no_ndc() {
        let cam = OrbitCamera::default();
        let behind = cam.eye() - cam.forward() * 10.0;
        assert!(
            cam.world_to_ndc(behind, 1.6).is_none(),
            "a point behind the eye must not project to a mirrored position"
        );
        // The pivot, by contrast, is squarely in front.
        let ndc = cam.world_to_ndc(cam.target, 1.6).expect("pivot is visible");
        assert!(
            ndc.x.abs() < LOOSE && ndc.y.abs() < LOOSE,
            "pivot off centre"
        );
        assert!((0.0..=1.0).contains(&ndc.z));
    }

    #[test]
    fn orthographic_projects_points_behind_the_pivot() {
        // Ortho has no eye, so "behind" is only a depth, not a rejection.
        let mut cam = OrbitCamera::default();
        cam.set_projection(Projection::Orthographic);
        let behind = cam.eye() - cam.forward() * 10.0;
        assert!(cam.world_to_ndc(behind, 1.6).is_some());
    }

    // --- Screen scale ------------------------------------------------------

    #[test]
    fn perspective_screen_scale_halves_when_depth_doubles() {
        let cam = OrbitCamera::default();
        let near = cam.eye() + cam.forward() * 10.0;
        let far = cam.eye() + cam.forward() * 20.0;
        let a = cam.pixels_per_metre_at(near, 1000.0).expect("in front");
        let b = cam.pixels_per_metre_at(far, 1000.0).expect("in front");
        assert!(approx(a / b, 2.0, LOOSE), "scale ratio was {}", a / b);
    }

    #[test]
    fn perspective_screen_scale_uses_depth_not_euclidean_distance() {
        // A point pushed sideways stays on the same depth plane, so its screen
        // scale must not change. Using |point - eye| instead of the view-axis
        // projection would shrink it, which is the classic gumball bug.
        let cam = OrbitCamera::default();
        let centre = cam.eye() + cam.forward() * 10.0;
        let sideways = cam.forward().cross(DVec3::Z).normalize() * 6.0;
        let a = cam.pixels_per_metre_at(centre, 1000.0).expect("in front");
        let b = cam
            .pixels_per_metre_at(centre + sideways, 1000.0)
            .expect("in front");
        assert!(approx(a, b, LOOSE), "off-axis scale differed: {a} vs {b}");
    }

    #[test]
    fn orthographic_screen_scale_is_independent_of_the_point() {
        let mut cam = OrbitCamera::default();
        cam.set_projection(Projection::Orthographic);
        let a = cam.pixels_per_metre_at(cam.target, 1000.0).expect("ortho");
        for offset in [1.0, 100.0, -250.0] {
            let point = cam.target + cam.forward() * offset;
            let b = cam.pixels_per_metre_at(point, 1000.0).expect("ortho");
            assert!(approx(a, b, TIGHT), "ortho scale varied with depth");
        }
    }

    #[test]
    fn screen_scale_agrees_with_projected_ndc() {
        // Cross-check against the projection itself: a one-metre step across the
        // screen must move the NDC by the predicted number of pixels.
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            let height_px = 1000.0;
            let point = cam.target;
            let up = cam
                .forward()
                .cross(DVec3::Z)
                .cross(cam.forward())
                .normalize();

            let ppm = cam.pixels_per_metre_at(point, height_px).expect("visible");
            let a = cam.world_to_ndc(point, 1.6).expect("visible");
            let b = cam.world_to_ndc(point + up, 1.6).expect("visible");
            // NDC spans 2 units over the full viewport height.
            let measured_px = (b.y - a.y).abs() * 0.5 * height_px;
            assert!(
                approx(measured_px, ppm, 1e-6),
                "{projection:?}: predicted {ppm} px/m, measured {measured_px}"
            );
        }
    }

    #[test]
    fn screen_scale_refuses_degenerate_input() {
        let cam = OrbitCamera::default();
        assert!(cam.pixels_per_metre_at(cam.target, 0.0).is_none());
        assert!(cam.pixels_per_metre_at(cam.target, f64::NAN).is_none());
        // At and behind the eye there is no finite answer under perspective.
        assert!(cam.pixels_per_metre_at(cam.eye(), 1000.0).is_none());
        let behind = cam.eye() - cam.forward() * 5.0;
        assert!(cam.pixels_per_metre_at(behind, 1000.0).is_none());
    }

    #[test]
    fn the_screen_scale_agrees_with_the_naive_eye_and_forward() {
        // `TOOL-94` replaced four `sin_cos` and a normalise with one
        // `ViewBasis`. What must not move is the *value*, so this recomputes the
        // expression that was replaced — verbatim, not through the accessors it
        // now shares code with — over a spread of yaw/pitch.
        for yaw in [0.0_f64, 37.0, 135.0, 271.0, 359.9] {
            for pitch in [-89.0_f64, -42.0, 0.0, 17.0, 88.5] {
                let cam = OrbitCamera {
                    target: DVec3::new(3.0, -7.5, 1.25),
                    yaw: yaw.to_radians(),
                    pitch: pitch.to_radians(),
                    distance: 12.5,
                    ..Default::default()
                };
                // The old bodies of `eye` and `forward`, kept here as the
                // reference the rewrite is checked against.
                let (sp, cp) = cam.pitch.sin_cos();
                let (sy, cy) = cam.yaw.sin_cos();
                let eye = cam.target + cam.distance * DVec3::new(cp * cy, cp * sy, sp);
                let forward = (cam.target - eye).normalize_or_zero();

                assert!(
                    (cam.eye() - eye).length() < TIGHT,
                    "eye moved at yaw {yaw} pitch {pitch}"
                );
                assert!(
                    (cam.forward() - forward).length() < TIGHT,
                    "forward moved at yaw {yaw} pitch {pitch}"
                );
                // The identity the rewrite rests on: `forward` is unit without
                // a normalise, and antiparallel to the pivot->eye vector.
                assert!(approx(cam.forward().length(), 1.0, TIGHT));
                let out = (eye - cam.target).normalize();
                assert!(approx(cam.forward().dot(out), -1.0, TIGHT));

                for offset in [4.0, 10.0, 250.0] {
                    // Off the view axis as well, so a depth/euclidean mix-up
                    // would show here and not only in the dedicated test.
                    let point = eye + forward * offset + DVec3::new(0.4, -1.2, 2.0);
                    let depth = (point - eye).dot(forward);
                    let naive = 1000.0 / (2.0 * depth * (cam.fov_y * 0.5).tan());
                    let got = cam.pixels_per_metre_at(point, 1000.0).expect("in front");
                    assert!(
                        approx(got / naive, 1.0, TIGHT),
                        "screen scale drifted at yaw {yaw} pitch {pitch}: {got} vs {naive}"
                    );
                }
            }
        }
    }

    /// **What `PERF-6`'s hoist rests on**: a frame taken once answers, point by
    /// point, exactly what the camera answers per point — same value, same
    /// refusals — so a candidate loop that lifts it out cannot rank differently
    /// from one that does not.
    ///
    /// Bitwise (`assert_eq!` on `Option<f64>`), not tolerant: the two are one
    /// implementation today, and this is the test that fails the day someone
    /// writes a second one.
    #[test]
    fn a_frame_taken_once_answers_what_the_camera_answers_per_point() {
        let mut cameras = Vec::new();
        for projection in both_projections() {
            for (yaw, pitch, distance) in [
                (0.0_f64, 0.0_f64, 12.5_f64),
                (37.0, -42.0, 3.0),
                (271.0, 88.5, 250.0),
                // Degenerate frames the public fields allow: `forward` is ZERO
                // for all three, and the orthographic scale survives the last
                // two because it never reads the frame at all.
                (0.0, 0.0, 0.0),
                (0.0, 0.0, f64::INFINITY),
                (f64::NAN, 0.0, 12.5),
            ] {
                cameras.push(OrbitCamera {
                    target: DVec3::new(3.0, -7.5, 1.25),
                    yaw: yaw.to_radians(),
                    pitch: pitch.to_radians(),
                    distance,
                    projection,
                    ..Default::default()
                });
            }
            cameras.push(OrbitCamera {
                target: DVec3::new(f64::NAN, 0.0, 0.0),
                projection,
                ..Default::default()
            });
        }

        // Bit equality, because a degenerate camera's eye is `NaN` on two axes
        // and `NaN != NaN` would pass this test for the wrong reason.
        let bits = |v: DVec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        for cam in &cameras {
            let basis = cam.view_basis();
            assert_eq!(
                bits(basis.eye()),
                bits(cam.eye()),
                "the frame's eye is the camera's"
            );
            assert_eq!(
                bits(basis.forward()),
                bits(cam.forward()),
                "and so is its direction"
            );

            for point in [
                cam.target,
                cam.eye(),                               // at the eye: no answer
                cam.eye() - cam.forward() * 5.0,         // behind it: none either
                cam.eye() + cam.forward() * 40.0,        // well in front
                cam.target + DVec3::new(9.0, -4.0, 3.0), // off the view axis
                DVec3::new(f64::NAN, 0.0, 0.0),
            ] {
                for height_px in [900.0, 1.0, 0.0, -900.0, f64::NAN] {
                    assert_eq!(
                        basis.pixels_per_metre_at(point, height_px),
                        cam.pixels_per_metre_at(point, height_px),
                        "{:?} at {point} over {height_px} px",
                        cam.projection
                    );
                }
            }
        }
    }

    /// The hoist's one real hazard: carrying a depth-dependent scale into the
    /// orthographic branch, where the answer is the same everywhere — including
    /// behind the pivot, and including for a frame that has no direction at all.
    #[test]
    fn a_hoisted_orthographic_scale_still_ignores_the_point() {
        let mut cam = OrbitCamera {
            target: DVec3::new(f64::NAN, 0.0, 0.0),
            ..Default::default()
        };
        cam.set_projection(Projection::Orthographic);
        assert_eq!(cam.forward(), DVec3::ZERO, "the frame is degenerate");

        let basis = cam.view_basis();
        let reference = basis
            .pixels_per_metre_at(DVec3::ZERO, 900.0)
            .expect("ortho needs no frame");
        for point in [
            DVec3::new(1e4, 0.0, 0.0),
            DVec3::new(0.0, -250.0, 0.0),
            DVec3::new(-1e6, 3.0, 7.0),
        ] {
            assert_eq!(
                basis.pixels_per_metre_at(point, 900.0),
                Some(reference),
                "the orthographic scale moved with the point"
            );
        }
    }

    #[test]
    fn a_collapsed_or_non_finite_frame_still_has_no_direction() {
        // The `normalize_or_zero` behaviour `TOOL-94` had to keep by hand once
        // the square root went away: `snap.rs`, `gumball.rs` and
        // `command/acquire.rs` all read `forward()` and branch on it, and the
        // public fields reach every state below even though `zoom` clamps to
        // `MIN_DISTANCE`.
        let base = OrbitCamera::default();
        for distance in [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let cam = OrbitCamera {
                distance,
                ..base.clone()
            };
            assert_eq!(cam.forward(), DVec3::ZERO, "distance {distance}");
            // And nothing downstream divides by it.
            assert!(cam
                .pixels_per_metre_at(cam.target + DVec3::X, 1000.0)
                .is_none());
        }
        for (yaw, pitch) in [(f64::NAN, 0.0), (0.0, f64::NAN), (f64::INFINITY, 0.0)] {
            let cam = OrbitCamera {
                yaw,
                pitch,
                ..base.clone()
            };
            assert_eq!(cam.forward(), DVec3::ZERO, "yaw {yaw} pitch {pitch}");
        }
        let cam = OrbitCamera {
            target: DVec3::new(f64::NAN, 0.0, 0.0),
            ..base.clone()
        };
        assert_eq!(cam.forward(), DVec3::ZERO, "non-finite target");

        // A negative distance is a hand-assembled camera — no method produces
        // one — and it still looks back at the pivot, as the normalise did.
        let cam = OrbitCamera {
            distance: -8.0,
            ..base.clone()
        };
        let out = (cam.eye() - cam.target).normalize();
        assert!(approx(cam.forward().dot(out), -1.0, TIGHT));
    }

    /// A spread of NDC positions including the corners, where projection error
    /// is largest.
    fn sample_ndc() -> [DVec2; 5] {
        [
            DVec2::ZERO,
            DVec2::new(-1.0, -1.0),
            DVec2::new(1.0, -1.0),
            DVec2::new(-1.0, 1.0),
            DVec2::new(0.37, -0.62),
        ]
    }

    // --- Frustum culling (`TOOL-148`) ----------------------------------------

    /// The identity matrix's frustum is the NDC cube itself: x, y in [-1, 1]
    /// and z in [0, 1] — WebGPU's depth range, which is the half of this test
    /// a `[-1, 1]` near plane would fail.
    #[test]
    fn the_identity_view_culls_only_what_the_ndc_cube_excludes() {
        let inside = (DVec3::new(-0.5, -0.5, 0.25), DVec3::new(0.5, 0.5, 0.75));
        assert!(aabb_intersects_frustum(DMat4::IDENTITY, inside.0, inside.1));

        // Wholly past each face, one at a time — including z < 0, which a
        // GL-convention near plane would wrongly report as visible.
        for (min, max) in [
            (DVec3::new(2.0, 0.0, 0.5), DVec3::new(3.0, 0.5, 0.75)), // right
            (DVec3::new(-3.0, 0.0, 0.5), DVec3::new(-2.0, 0.5, 0.75)), // left
            (DVec3::new(0.0, 2.0, 0.5), DVec3::new(0.5, 3.0, 0.75)), // top
            (DVec3::new(0.0, -3.0, 0.5), DVec3::new(0.5, -2.0, 0.75)), // bottom
            (DVec3::new(0.0, 0.0, -2.0), DVec3::new(0.5, 0.5, -1.0)), // behind near
            (DVec3::new(0.0, 0.0, 2.0), DVec3::new(0.5, 0.5, 3.0)),  // past far
        ] {
            assert!(
                !aabb_intersects_frustum(DMat4::IDENTITY, min, max),
                "{min}..{max} should be outside the identity frustum"
            );
        }
    }

    /// An object behind the eye is culled under both projections — and the
    /// orthographic case needs its geometry stated, because the ortho view
    /// volume is *symmetric about the pivot* (`projection_matrix` uses
    /// `[-z_far, z_far]`), so "behind the eye" is still inside it in depth.
    /// What clips under ortho is the back face (`z_far` behind the pivot) or
    /// a lateral side — and both projections must agree on all three.
    #[test]
    fn an_object_outside_the_view_is_culled_in_both_projections() {
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            let vp = cam.view_projection(ASPECT);

            // Behind the eye along the view axis. Under perspective this is
            // past the near plane; under ortho it is only clipped once it is
            // `z_far` behind the *pivot*, which 2 * z_far guarantees for both.
            let far_behind = cam.eye() - cam.forward() * (2.0 * cam.z_far);
            let box_far_behind = (far_behind - DVec3::ONE, far_behind + DVec3::ONE);
            assert!(
                !aabb_intersects_frustum(vp, box_far_behind.0, box_far_behind.1),
                "{projection:?}: a box past the volume's back must be culled"
            );

            // Laterally outside: a kilometre off the view axis, at the pivot's
            // depth. Both projections clip this on a side plane.
            let sideways = cam.forward().cross(DVec3::Z).normalize() * 1_000.0;
            let off_side = cam.target + sideways;
            let box_off_side = (off_side - DVec3::ONE, off_side + DVec3::ONE);
            assert!(
                !aabb_intersects_frustum(vp, box_off_side.0, box_off_side.1),
                "{projection:?}: a box a kilometre off-axis must be culled"
            );

            // And under perspective specifically, just behind the eye is
            // enough — the near plane is at the eye, not at `-z_far`.
            if projection == Projection::Perspective {
                let just_behind = cam.eye() - cam.forward() * 50.0;
                let box_behind = (just_behind - DVec3::ONE, just_behind + DVec3::ONE);
                assert!(
                    !aabb_intersects_frustum(vp, box_behind.0, box_behind.1),
                    "perspective: a box 50 m behind the eye must be culled"
                );
            }

            // Control: the pivot's box is squarely in view under both.
            let at_pivot = (cam.target - DVec3::ONE, cam.target + DVec3::ONE);
            assert!(
                aabb_intersects_frustum(vp, at_pivot.0, at_pivot.1),
                "{projection:?}: the pivot's box must be drawn"
            );
        }
    }

    /// A box straddling a frustum plane is intersecting, not outside — the
    /// conservative direction. A culler that used the box *centre* against the
    /// plane, or the furthest corner rather than the nearest, would drop these.
    /// Perspective only: under ortho the depth range is symmetric about the
    /// pivot (`projection_matrix`), so there is no near plane at the eye to
    /// straddle.
    #[test]
    fn a_box_straddling_a_frustum_plane_is_drawn() {
        let cam = OrbitCamera::default(); // perspective
        let vp = cam.view_projection(ASPECT);

        // A box from well in front of the near plane to well past it, centred
        // on the view axis: half of it is unrenderable, half of it must draw.
        let near_straddle = (
            cam.eye() + cam.forward() * (cam.z_near * 0.5) - DVec3::ONE * 0.1,
            cam.eye() + cam.forward() * (cam.z_near * 2.0) + DVec3::ONE * 0.1,
        );
        assert!(aabb_intersects_frustum(
            vp,
            near_straddle.0,
            near_straddle.1
        ));

        // The same across the far plane — under both projections, whose far
        // planes agree.
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            let vp = cam.view_projection(ASPECT);
            let far_straddle = (
                cam.eye() + cam.forward() * (cam.z_far * 0.5) - DVec3::ONE,
                cam.eye() + cam.forward() * (cam.z_far * 2.0) + DVec3::ONE,
            );
            assert!(
                aabb_intersects_frustum(vp, far_straddle.0, far_straddle.1),
                "{projection:?}: a box straddling the far plane must be drawn"
            );
        }

        // And one crossing the left silhouette edge: its centre is off screen,
        // its near corner is on it. Measured through the predicate rather than
        // computed in NDC, so the test reads as geometry.
        let centre_ndc = DVec2::new(-1.5, 0.0); // off the left edge
        let ray = cam.ray_from_ndc(centre_ndc, ASPECT).expect("invertible");
        let centre = ray.at(cam.distance);
        let straddle = (centre - DVec3::ONE * 8.0, centre + DVec3::ONE * 8.0);
        assert!(
            aabb_intersects_frustum(vp, straddle.0, straddle.1),
            "a 16 m box centred 1.5 NDC off the left edge straddles it"
        );
    }

    /// The starter scene's box, under the default camera, is drawn — the
    /// "identity view culls nothing" clause of the brief, at scene scale: a
    /// culler with a sign error in one plane reports a centred scene invisible.
    #[test]
    fn the_starter_scene_is_visible_from_the_default_camera() {
        for projection in both_projections() {
            let mut cam = OrbitCamera::default();
            cam.set_projection(projection);
            let vp = cam.view_projection(ASPECT);
            // A 10 m box at the world origin, the shape `primitives` seeds.
            assert!(
                aabb_intersects_frustum(vp, DVec3::splat(-5.0), DVec3::splat(5.0)),
                "{projection:?}: the starter box must be drawn"
            );
        }
    }

    /// `render_view_projection` agrees with what `Globals::new` uploads — the
    /// one composition, in one place, tested from the side the renderer reads.
    /// A cull against the *model*-space matrix is correct at a zero origin and
    /// wrong at site scale, which is exactly when culling starts to matter.
    #[test]
    fn the_culling_matrix_is_the_render_space_one() {
        let origin = crate::kernel::tess::RenderOrigin::for_bounds(
            DVec3::new(9_000.0, 9_000.0, 0.0),
            DVec3::new(9_100.0, 9_100.0, 3.0),
        )
        .expect("finite bounds");
        let mut cam = OrbitCamera {
            target: DVec3::new(9_050.0, 9_050.0, 1.5),
            ..Default::default()
        };
        cam.set_projection(Projection::Perspective);

        let render_vp = cam.render_view_projection(ASPECT, origin);
        // A box at the target, expressed in render space (as the renderer's
        // placements are): drawn through the render-space matrix...
        let render_box = (
            origin.to_render(cam.target) - DVec3::ONE,
            origin.to_render(cam.target) + DVec3::ONE,
        );
        assert!(aabb_intersects_frustum(
            render_vp,
            render_box.0,
            render_box.1
        ));

        // ...and one kilometre behind the eye, also in render space: culled.
        let behind = origin.to_render(cam.eye() - cam.forward() * 1_000.0);
        let behind_box = (behind - DVec3::ONE, behind + DVec3::ONE);
        assert!(!aabb_intersects_frustum(
            render_vp,
            behind_box.0,
            behind_box.1
        ));

        // The render-space box tested against the MODEL-space matrix is the
        // mistake the composition exists to prevent: at a 9 km origin it sits
        // ~9 km from where the model-space frustum looks, and must NOT be
        // reported visible. (If it ever is, the two matrices stopped differing,
        // which is the regression this arm pins.)
        let model_vp = cam.view_projection(ASPECT);
        assert!(
            !aabb_intersects_frustum(model_vp, render_box.0, render_box.1),
            "the render-space box must be nowhere the model-space frustum looks"
        );
    }

    /// A rotated placement still tests as a box — the predicate's contract is
    /// that the *caller* pushes the local bounds through the placement and
    /// re-encloses (as `ObjectStore::bounds` does for framing), so what arrives
    /// is always axis-aligned in render space. This pins the arithmetic the
    /// renderer will rely on: a box enclosing a rotated mesh is larger than
    /// the mesh and must still cull correctly when wholly outside.
    #[test]
    fn a_rotated_objects_enclosing_box_culls_conservatively() {
        let cam = OrbitCamera::default();
        let vp = cam.view_projection(ASPECT);

        // A 10 x 1 x 1 bar at the pivot, rotated 45 degrees about Z: its
        // render-space AABB grows to ~7.8 m on x and y. Both boxes are drawn,
        // because they straddle the pivot; what this pins is that the
        // *enlarged* box — the conservative one — is what the test reports on,
        // and that it still culls when moved wholly behind the eye.
        let half = 10.0_f64.hypot(1.0) * 0.5;
        let enclosing = (
            cam.target - DVec3::new(half, half, 0.5),
            cam.target + DVec3::new(half, half, 0.5),
        );
        assert!(aabb_intersects_frustum(vp, enclosing.0, enclosing.1));

        let behind = cam.eye() - cam.forward() * 30.0;
        let enclosing_behind = (
            behind - DVec3::new(half, half, 0.5),
            behind + DVec3::new(half, half, 0.5),
        );
        assert!(!aabb_intersects_frustum(
            vp,
            enclosing_behind.0,
            enclosing_behind.1
        ));
    }

    /// A non-finite box fails open: it is drawn, so the defect upstream of it
    /// stays visible rather than being silently culled — the culler's version
    /// of `Ray::new`'s refusal, in the opposite direction.
    #[test]
    fn a_non_finite_box_is_drawn_not_culled() {
        let cam = OrbitCamera::default();
        let vp = cam.view_projection(ASPECT);
        assert!(aabb_intersects_frustum(
            vp,
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::ONE
        ));
        assert!(aabb_intersects_frustum(
            vp,
            DVec3::ZERO,
            DVec3::new(1.0, f64::INFINITY, 1.0)
        ));
    }
}
