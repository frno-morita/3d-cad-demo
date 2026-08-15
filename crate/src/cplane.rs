//! Construction planes: `CPlane { origin, x_axis, y_axis }`. Owned by task
//! `5.0`, and self-contained frame math.
//!
//! `from_normal` uses Rhino's arbitrary-axis algorithm so the X axis stays
//! stable as the normal approaches +/-Z. Unified with `model::Level` in Phase 5.
//!
//! # A CPlane is a drafting frame, not a surface
//!
//! [`CPlane`] and [`Plane`](crate::kernel::geom::Plane) look alike and are not
//! interchangeable, so the split is worth stating once:
//!
//! | | `CPlane` (this module) | `Plane` (`0.2`) |
//! | --- | --- | --- |
//! | axes | **orthonormal, right-handed** | any two independent directions |
//! | purpose | the frame the *user* types coordinates in | the carrier surface of a `Face` |
//! | `(u, v)` means | metres along X and Y | whatever the face's parameterisation says |
//!
//! The orthonormality is load-bearing rather than tidiness. When a user types
//! `5,3` at a prompt (`Frame::Cplane` in `command::parser`) they mean five
//! metres along the plane's X and three along its Y; if the axes were scaled or
//! skew, typed distances would not be distances and [`CPlane::from_world`] would
//! not be an isometric inverse of [`CPlane::to_world`]. `Plane` deliberately
//! allows skew axes so a wall's `Face` can carry its own parameterisation —
//! exactly the freedom a CPlane must not have. Converting is a one-liner and
//! always succeeds, since orthonormal axes are independent by construction:
//!
//! ```
//! # use aurora::cplane::CPlane;
//! # use aurora::kernel::geom::Plane;
//! # use aurora::kernel::tol::Tolerance;
//! let tol = Tolerance::default();
//! let cp = CPlane::world();
//! let plane = Plane::new(cp.origin(), cp.x_axis(), cp.y_axis(), &tol).expect("orthonormal");
//! ```
//!
//! No `CPlane -> Plane` method exists here on purpose: it would be a second
//! place where "which axes does this plane have" is decided, which is the same
//! duplication `plane.rs` avoided by refusing to own `from_normal`.
//!
//! # Room left for Phase 5 (**D12**)
//!
//! A `CPlane` carries **no name and no id**. Phase 5 unifies named CPlanes with
//! [`Level`](crate::model::Level), and a `Level` is already a name plus an
//! elevation; a named CPlane is a name plus a frame. Keeping the name out of
//! this type means that unification adds a map from name to `CPlane` rather than
//! changing `CPlane`, and it means a level's frame is derivable today:
//! `CPlane::world().elevate(level.elevation())`. A `name: String` field here
//! would have made every anonymous frame — every `from_three_points` result
//! during a drag — carry an empty string, and would have forced a breaking
//! change the first time two named CPlanes needed to share a frame.

use glam::{DAffine3, DMat3, DVec3};

use crate::kernel::tol::{unit, Tolerance};

/// A right-handed orthonormal frame: an origin and unit X/Y axes, with Z
/// implied as `x_axis × y_axis`.
///
/// Every constructor is fallible and every one of them yields axes that are unit
/// length, mutually perpendicular and right-handed — there is no way to build a
/// skew or left-handed `CPlane`, and no setter that could break the invariant
/// after the fact. The invariant is what lets [`CPlane::from_world`] be a plain
/// transpose instead of a matrix inversion.
///
/// Z is stored rather than recomputed on demand. It is derived once, at
/// construction, from axes that have already been orthonormalised; recomputing
/// `x.cross(y)` per call would re-derive the same value with an extra rounding
/// step each time, and the normal is read far more often than a frame is built
/// (every point resolution, every snap, every grid draw).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CPlane {
    origin: DVec3,
    x_axis: DVec3,
    y_axis: DVec3,
    z_axis: DVec3,
}

/// The DXF/AutoCAD arbitrary-axis threshold, reused unchanged by Rhino.
///
/// A normal whose X *and* Y components are both under this is "near a pole" and
/// takes the world-Y branch of [`CPlane::from_normal`]. The value is a negative
/// power of two, so `|n| < POLE_CONE` is decided exactly in binary floating
/// point and the branch cannot depend on rounding.
const POLE_CONE: f64 = 1.0 / 64.0;

impl CPlane {
    /// The world XY frame: origin at the model origin, X = +X, Y = +Y, Z = +Z.
    ///
    /// This is what `Frame::Cplane` means before any construction plane has been
    /// set (see `command::parser`), which is why it is also [`Default`].
    pub const fn world() -> Self {
        Self {
            origin: DVec3::ZERO,
            x_axis: DVec3::X,
            y_axis: DVec3::Y,
            z_axis: DVec3::Z,
        }
    }

    /// Frame at `origin` whose X axis follows `x_dir` and whose Y axis lies on
    /// the `x_dir`/`y_hint` side of it.
    ///
    /// **`y_hint` is a hint, not the Y axis.** It selects a half-plane; the
    /// stored Y axis is the component of that half-plane perpendicular to X.
    /// Rejecting a non-perpendicular hint instead would make the type unusable:
    /// the three points of `CPlane 3Point` are never perpendicular, and a user
    /// picking them cannot be asked to make them so. What is *not* negotiable is
    /// the result — orthonormal, always.
    ///
    /// `None` unless both hints are finite, have usable length, and are not
    /// parallel within `tol`: the three ways two directions fail to span a
    /// plane. The length check is not redundant with the parallel check —
    /// `Tolerance::parallel` answers *false* for a zero vector, since a zero
    /// vector has no direction, so a zero hint would otherwise pass as "not
    /// parallel".
    ///
    /// The normal follows the right-hand rule from `x_dir` to `y_hint`, matching
    /// `Plane::from_three_points` and the kernel's outward-face-normal
    /// convention for loop winding.
    pub fn new(origin: DVec3, x_dir: DVec3, y_hint: DVec3, tol: &Tolerance) -> Option<Self> {
        if !origin.is_finite() {
            return None;
        }
        // Normalise before the cross product, not after: bounding both operands
        // by 1 keeps every intermediate representable. That is `tol::unit`'s
        // reason for existing, and `tol.rs` crosses in the same order.
        let x_axis = unit(x_dir)?;
        let y_hint = unit(y_hint)?;
        if tol.parallel(x_axis, y_hint) {
            return None;
        }
        let z_axis = unit(x_axis.cross(y_hint))?;
        // Y from Z x X rather than by subtracting the projection of the hint:
        // both are Gram-Schmidt, but this form is perpendicular to X and Z by
        // construction, so no cancellation can leave a residual skew when the
        // hint is nearly parallel to X.
        let y_axis = unit(z_axis.cross(x_axis))?;
        Some(Self {
            origin,
            x_axis,
            y_axis,
            z_axis,
        })
    }

    /// Frame at `origin` with these exact axes, no derivation.
    ///
    /// **`pub(crate)`, because the caller must already hold a valid frame** —
    /// this is how a frame's own operations ([`CPlane::elevate`],
    /// [`crate::model::Placement::translated`]) rebuild `Self { .. }` after a
    /// shift without routing back through the arbitrary-axis rule, which could
    /// resolve a different basis at the new origin. The axes are stored
    /// verbatim: the type's invariant (unit, mutually perpendicular,
    /// right-handed) is the caller's to have established, which every
    /// constructor here does and no setter can break afterwards.
    ///
    /// Not public for [`CPlane::new`]'s reason stated the other way: outside
    /// this crate a caller with three vectors it has not validated wants the
    /// checked constructor, and one that *has* a frame wants the shift methods.
    pub(crate) const fn from_frame_axes(
        origin: DVec3,
        x_axis: DVec3,
        y_axis: DVec3,
        z_axis: DVec3,
    ) -> Self {
        Self {
            origin,
            x_axis,
            y_axis,
            z_axis,
        }
    }

    /// Frame through three points: `a` is the origin, X runs towards `b`, and
    /// `c` chooses the side Y falls on. This is `CPlane 3Point`.
    ///
    /// `None` if the points are collinear or any two are coincident — the cases
    /// where three points do not determine a plane. Note the test is `tol`'s
    /// *angular* one on the resulting directions, so near-collinear points are
    /// rejected before they can produce a wildly unstable normal.
    pub fn from_three_points(a: DVec3, b: DVec3, c: DVec3, tol: &Tolerance) -> Option<Self> {
        Self::new(a, b - a, c - a, tol)
    }

    /// Frame at `origin` with the given normal, X chosen by the **arbitrary-axis
    /// algorithm** (DXF/AutoCAD, adopted unchanged by Rhino).
    ///
    /// `normal` need not be unit length; only its direction is used.
    ///
    /// ```text
    /// if |Nx| < 1/64 and |Ny| < 1/64:  X = normalize(world_Y × N)
    /// otherwise:                       X = normalize(world_Z × N)
    /// Y = N × X
    /// ```
    ///
    /// # Why an arbitrary rule at all
    ///
    /// No continuous choice of X exists for every normal — a continuous unit
    /// tangent field on the sphere is exactly what the hairy-ball theorem
    /// forbids — so *every* implementation has a seam somewhere. The question is
    /// only where the seam sits and whether it is documented. Two properties
    /// make this particular rule the right one:
    ///
    /// - **Off the poles it is the useful answer.** `world_Z × N` is horizontal
    ///   by construction, so the X axis of a tilted plane runs level. That is
    ///   what keeps text, hatching and grid lines upright on a sloped roof
    ///   instead of tipping with it.
    /// - **At the poles it is stable, not merely defined.** The naive fallback
    ///   ("cross with Z, and if that degenerates cross with X instead") is
    ///   continuous nowhere near +/-Z: the cross product's *direction* swings
    ///   through a full turn as the normal wobbles by microradians, so a plane
    ///   that is a hair off horizontal gets a different X axis every frame of a
    ///   drag. Switching on a *cone* rather than on degeneracy replaces that
    ///   with a single jump at a fixed 1/64 boundary, and the frame is
    ///   continuous on both sides of it.
    ///
    /// The threshold is a power of two, so which branch runs is decided exactly
    /// and never by rounding. Matching the DXF constant is also what makes an
    /// imported entity's frame agree with the one AutoCAD or Rhino computed for
    /// it, rather than differing by a rotation that only shows up in text
    /// placement.
    ///
    /// `None` if `normal` is zero, non-finite, or of a magnitude outside the
    /// band `tol::unit` accepts.
    pub fn from_normal(origin: DVec3, normal: DVec3) -> Option<Self> {
        if !origin.is_finite() {
            return None;
        }
        let z_axis = unit(normal)?;
        let reference = if z_axis.x.abs() < POLE_CONE && z_axis.y.abs() < POLE_CONE {
            DVec3::Y
        } else {
            DVec3::Z
        };
        // The branch guarantees `reference` is at least ~1/64 rad off `z_axis`,
        // so this cross product is never near-degenerate and `tol::unit` cannot
        // fail for a normal that reached this point. It is still checked, because
        // "cannot fail" arguments are how silent `NaN`s get into frames.
        let x_axis = unit(reference.cross(z_axis))?;
        let y_axis = unit(z_axis.cross(x_axis))?;
        Some(Self {
            origin,
            x_axis,
            y_axis,
            z_axis,
        })
    }

    /// Rebuild a frame from axes that were orthonormalised **once, already** —
    /// the loader's constructor, and the only one here that keeps what it is
    /// handed **bit for bit**. Task `F1a`.
    ///
    /// # Why the other constructors cannot do this
    ///
    /// [`CPlane::new`] and [`CPlane::from_normal`] normalise their inputs, and
    /// **normalisation is not idempotent in f64**: `unit(v)` divides by a length
    /// that is itself rounded, and `x × y` for an orthonormal pair lands a bit or
    /// two off the `z` that produced it. Feeding a frame's own stored axes back
    /// through `new` therefore returns a *different* frame — measured over 200 000
    /// random frames, **188 476 came back changed**. That is invisible today
    /// because every placement the crate builds is world-aligned
    /// (`crate/src/command/tools/mint.rs#pub fn placement_on`), and the
    /// world-aligned case is exact; it stops being invisible the moment `F1`
    /// writes a rotated
    /// [`Placement`](crate::model::Placement) to a file and reads it back, since
    /// PERSISTENCE.md §4.3.4 requires `decode(encode(s)) == s` under the type's
    /// own [`PartialEq`].
    ///
    /// So the order here is **validate, then store verbatim**, and it is the whole
    /// point of the function: a version that "tidied up" its input by re-deriving
    /// `y` from `z × x` would have reproduced the defect it exists to fix.
    ///
    /// # Why it is checked at all
    ///
    /// Because its caller is a decoder, and decoding is hostile-input parsing
    /// (PERSISTENCE.md §4.3.3). Every other method on this type — [`from_world`],
    /// [`from_world_transform`], [`project`] — is written on the assumption that
    /// the axes are orthonormal and right-handed, so a file claiming a skew,
    /// scaled or mirrored frame must be **refused** rather than loaded into a
    /// `CPlane` that silently breaks them. `None` unless the origin is finite and
    /// the three axes are unit length, mutually perpendicular and right-handed.
    ///
    /// The band is `tol.angular()` for both tests, and neither is a length:
    /// `|‖a‖ − 1|` is a dimensionless scale error, and `a · b` for unit vectors is
    /// `cos θ`, which near 90° *is* the deviation from perpendicular in radians.
    /// Note that the dot product is the well-conditioned formulation **here**,
    /// which is not a contradiction of `tol.rs`'s warning against it: that warning
    /// is about near-*parallel* vectors, where `1 − cos θ ≈ θ²/2` underflows. A
    /// non-finite axis needs no separate arm — its length is `NaN` or `inf`, and
    /// both fail the comparison rather than passing it.
    ///
    /// `pub(crate)`, deliberately: serialisation is not a licence to publish
    /// representation, and a caller outside the crate holding four loose vectors
    /// is a caller that should be using [`CPlane::new`].
    ///
    /// **D12 — the named further callers** are `F4`–`F6`, the exporters, which
    /// rebuild frames from stored numbers for the same reason, and any later
    /// clipboard or xref that carries a placement across a process boundary.
    ///
    /// # The dead-code licence retired itself, as designed
    ///
    /// `F1a` shipped this constructor a row before its only caller and marked it
    /// `#[cfg_attr(not(test), expect(dead_code, …))]` rather than `allow`,
    /// precisely so the compiler would ask for the attribute back the moment
    /// somebody used it. `F1`'s DOC codec is that caller
    /// (`crate/src/persist/doc.rs#fn take_element`), so the attribute is gone and
    /// the licence did not outlive its reason.
    pub(crate) fn from_parts(
        origin: DVec3,
        x_axis: DVec3,
        y_axis: DVec3,
        z_axis: DVec3,
        tol: &Tolerance,
    ) -> Option<Self> {
        let band = tol.angular();
        let is_unit = |axis: DVec3| (axis.length() - 1.0).abs() <= band;
        let perpendicular = |a: DVec3, b: DVec3| a.dot(b).abs() <= band;

        // Every condition is written in the *accepting* form, so a `NaN` anywhere
        // falls through to `None` instead of skipping a rejection.
        let orthonormal = origin.is_finite()
            && is_unit(x_axis)
            && is_unit(y_axis)
            && is_unit(z_axis)
            && perpendicular(x_axis, y_axis)
            && perpendicular(y_axis, z_axis)
            && perpendicular(z_axis, x_axis)
            // Right-handed. The checks above leave `z` at `+/-(x cross y)` with
            // nothing in between, so the sign of the triple product settles it
            // outright and needs no band of its own.
            && x_axis.cross(y_axis).dot(z_axis) > 0.0;

        orthonormal.then_some(Self {
            origin,
            x_axis,
            y_axis,
            z_axis,
        })
    }

    /// Point at local `(0, 0, 0)`.
    pub const fn origin(&self) -> DVec3 {
        self.origin
    }

    /// Unit X axis: the direction a local `+u` moves in world space.
    pub const fn x_axis(&self) -> DVec3 {
        self.x_axis
    }

    /// Unit Y axis, perpendicular to X.
    pub const fn y_axis(&self) -> DVec3 {
        self.y_axis
    }

    /// Unit Z axis, equal to `x_axis × y_axis`. This is the plane normal; a
    /// local point's `z` is its signed height above the plane.
    pub const fn z_axis(&self) -> DVec3 {
        self.z_axis
    }

    /// Local coordinates to world. `local.z` lifts off the plane along the
    /// normal, so a 2-D input is `DVec3::new(u, v, 0.0)`.
    pub fn to_world(&self, local: DVec3) -> DVec3 {
        self.origin + self.x_axis * local.x + self.y_axis * local.y + self.z_axis * local.z
    }

    /// World coordinates to local. Exact inverse of [`CPlane::to_world`] up to
    /// rounding.
    ///
    /// Three dot products, not a matrix solve: for an orthonormal basis the
    /// inverse *is* the transpose, which is the whole reason this type refuses
    /// skew axes. `Plane::search_nearest_parameter` has to invert a 2x2 Gram
    /// matrix precisely because it does allow them.
    pub fn from_world(&self, world: DVec3) -> DVec3 {
        let w = world - self.origin;
        DVec3::new(w.dot(self.x_axis), w.dot(self.y_axis), w.dot(self.z_axis))
    }

    /// Signed height of `p` above the plane, positive on the [`CPlane::z_axis`]
    /// side. The `z` of [`CPlane::from_world`], without computing the other two
    /// components.
    pub fn signed_distance(&self, p: DVec3) -> f64 {
        (p - self.origin).dot(self.z_axis)
    }

    /// Closest point to `p` on the plane.
    pub fn project(&self, p: DVec3) -> DVec3 {
        p - self.z_axis * self.signed_distance(p)
    }

    /// True when `p` lies on the plane within `linear` tolerance.
    ///
    /// `linear`, not `join`: this is a computational question about geometry,
    /// not a decision about whether two vertices are one vertex — the same
    /// choice `Plane::contains_point` makes.
    pub fn contains_point(&self, p: DVec3, tol: &Tolerance) -> bool {
        tol.near_zero(self.signed_distance(p))
    }

    /// Parallel frame shifted `height` metres **along this plane's normal** —
    /// `CPlane Elevation`.
    ///
    /// Along the normal, not along world Z: on a tilted plane the two differ,
    /// and "elevation" in a drafting tool has always meant the offset the user
    /// would measure perpendicular to the plane they are drawing on. For the
    /// world frame they coincide, which is the case Phase 5 uses to derive a
    /// [`Level`](crate::model::Level)'s frame — `CPlane::world().elevate(z)`.
    ///
    /// The axes are untouched, so this composes additively and never
    /// re-derives a frame that the arbitrary-axis rule might resolve differently
    /// at the new origin.
    ///
    /// `None` if `height` is not finite, or if the shifted origin would not be:
    /// a `NaN` here would poison every coordinate resolved against the plane,
    /// and returning the unshifted frame instead would silently discard the
    /// user's input.
    pub fn elevate(&self, height: f64) -> Option<Self> {
        if !height.is_finite() {
            return None;
        }
        let origin = self.origin + self.z_axis * height;
        origin.is_finite().then_some(Self { origin, ..*self })
    }

    /// Local-to-world as an affine, for callers that transform whole buffers —
    /// the Phase 5 grid, which reuses the ground quad already in object slot 0,
    /// rather than re-tessellating it per frame.
    pub fn to_world_transform(&self) -> DAffine3 {
        DAffine3::from_mat3_translation(
            DMat3::from_cols(self.x_axis, self.y_axis, self.z_axis),
            self.origin,
        )
    }

    /// World-to-local as an affine. The exact inverse of
    /// [`CPlane::to_world_transform`], built from the transpose rather than by
    /// calling `DAffine3::inverse`, which would run a general 3x3 inversion —
    /// more work and less accurate for a matrix already known to be orthogonal.
    pub fn from_world_transform(&self) -> DAffine3 {
        let inverse_rotation = DMat3::from_cols(self.x_axis, self.y_axis, self.z_axis).transpose();
        DAffine3::from_mat3_translation(inverse_rotation, -(inverse_rotation * self.origin))
    }
}

impl Default for CPlane {
    /// The world XY frame — see [`CPlane::world`].
    fn default() -> Self {
        Self::world()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::Plane;
    use crate::kernel::geotrait::ParametricSurface;

    /// Rounding slack for quantities that are unit-length or orthogonal *by
    /// construction*. Deliberately not `Tolerance::linear` (1e-7): these
    /// assertions are about floating-point error in a handful of dot products,
    /// which is a few ulps, and using the model tolerance would let a genuinely
    /// skew frame pass.
    const EPS: f64 = 1e-14;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// The property every constructor must establish, asserted directly rather
    /// than trusted: unit axes, mutually perpendicular, right-handed.
    #[track_caller]
    fn assert_orthonormal_right_handed(cp: &CPlane) {
        for (name, axis) in [("x", cp.x_axis()), ("y", cp.y_axis()), ("z", cp.z_axis())] {
            assert!(axis.is_finite(), "{name} axis must be finite");
            assert!(
                (axis.length() - 1.0).abs() <= EPS,
                "{name} axis must be unit, got {}",
                axis.length()
            );
        }
        assert!(cp.x_axis().dot(cp.y_axis()).abs() <= EPS, "x . y != 0");
        assert!(cp.y_axis().dot(cp.z_axis()).abs() <= EPS, "y . z != 0");
        assert!(cp.z_axis().dot(cp.x_axis()).abs() <= EPS, "z . x != 0");
        assert!(
            cp.x_axis().cross(cp.y_axis()).distance(cp.z_axis()) <= EPS,
            "frame must be right-handed: x cross y != z"
        );
    }

    /// A spread of frames covering the world plane, a tilt, a vertical plane and
    /// a normal just inside the pole cone. Every general property below is
    /// checked against all of them.
    fn sample_frames() -> Vec<CPlane> {
        let t = tol();
        vec![
            CPlane::world(),
            CPlane::new(
                DVec3::new(3.0, -4.0, 5.0),
                DVec3::new(1.0, 1.0, 0.0),
                DVec3::new(0.0, 1.0, 1.0),
                &t,
            )
            .expect("independent hints"),
            CPlane::from_normal(DVec3::new(-2.0, 7.0, 0.5), DVec3::X).expect("vertical plane"),
            CPlane::from_normal(DVec3::ZERO, DVec3::new(1e-3, -1e-3, 1.0)).expect("near +Z"),
            CPlane::from_three_points(
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(0.0, 1.0, 0.0),
                DVec3::new(0.0, 0.0, 1.0),
                &t,
            )
            .expect("non-collinear"),
        ]
    }

    // -- construction ------------------------------------------------------

    #[test]
    fn the_world_frame_is_the_identity_and_is_the_default() {
        let w = CPlane::world();
        assert_eq!(w.origin(), DVec3::ZERO);
        assert_eq!(w.x_axis(), DVec3::X);
        assert_eq!(w.y_axis(), DVec3::Y);
        assert_eq!(w.z_axis(), DVec3::Z);
        assert_eq!(
            CPlane::default(),
            w,
            "`Frame::Cplane` with no CPlane set means the world XY plane"
        );
        // Exact, not approximate: the world frame must not be a rounded rotation.
        assert_eq!(
            w.to_world(DVec3::new(5.0, 3.0, 2.0)),
            DVec3::new(5.0, 3.0, 2.0)
        );
    }

    #[test]
    fn every_constructor_yields_an_orthonormal_right_handed_frame() {
        for cp in sample_frames() {
            assert_orthonormal_right_handed(&cp);
        }
    }

    /// The point of taking a *hint*: the caller's Y is neither unit nor
    /// perpendicular, and the frame is still exactly the world XY plane.
    #[test]
    fn new_orthonormalises_a_skew_scaled_hint() {
        let cp = CPlane::new(
            DVec3::ZERO,
            DVec3::X * 7.0,
            DVec3::new(9.0, 2.0, 0.0),
            &tol(),
        )
        .expect("independent");
        assert_orthonormal_right_handed(&cp);
        assert!(cp.x_axis().distance(DVec3::X) <= EPS);
        assert!(cp.y_axis().distance(DVec3::Y) <= EPS);
        assert!(cp.z_axis().distance(DVec3::Z) <= EPS);
    }

    /// Scaling either hint changes nothing: hints are directions, and a user
    /// picking points a millimetre apart must get the same frame as one picking
    /// them a kilometre apart.
    #[test]
    fn hint_magnitude_does_not_affect_the_frame() {
        let t = tol();
        let (x, y) = (DVec3::new(1.0, 2.0, 3.0), DVec3::new(-3.0, 1.0, 0.5));
        let base = CPlane::new(DVec3::ZERO, x, y, &t).expect("independent");
        for scale in [1e-3, 1.0, 1e3, 1e6] {
            let scaled = CPlane::new(DVec3::ZERO, x * scale, y * scale, &t).expect("independent");
            assert!(scaled.x_axis().distance(base.x_axis()) <= EPS);
            assert!(scaled.y_axis().distance(base.y_axis()) <= EPS);
            assert!(scaled.z_axis().distance(base.z_axis()) <= EPS);
        }
    }

    #[test]
    fn new_rejects_hints_that_do_not_span_a_plane() {
        let t = tol();
        let o = DVec3::ZERO;
        let cases: [(&str, DVec3, DVec3); 8] = [
            ("zero x", DVec3::ZERO, DVec3::Y),
            ("zero y", DVec3::X, DVec3::ZERO),
            ("both zero", DVec3::ZERO, DVec3::ZERO),
            ("parallel", DVec3::X, DVec3::X * 3.0),
            ("antiparallel", DVec3::X, DVec3::X * -3.0),
            ("nan", DVec3::new(f64::NAN, 0.0, 0.0), DVec3::Y),
            ("infinite", DVec3::new(f64::INFINITY, 0.0, 0.0), DVec3::Y),
            // Outside the band `length()` can square: `tol.parallel` already
            // fails closed here, but so must construction.
            ("overflowing magnitude", DVec3::X * 1e200, DVec3::Y * 1e200),
        ];
        for (name, x, y) in cases {
            assert!(
                CPlane::new(o, x, y, &t).is_none(),
                "{name} must be rejected"
            );
        }
        assert!(
            CPlane::new(DVec3::new(f64::NAN, 0.0, 0.0), DVec3::X, DVec3::Y, &t).is_none(),
            "a non-finite origin must be rejected too"
        );
    }

    /// Just outside the angular tolerance is accepted, just inside is not. This
    /// is the boundary that stops a near-collinear pick producing a normal whose
    /// direction is dominated by rounding.
    #[test]
    fn new_rejects_hints_within_the_angular_tolerance() {
        let t = tol();
        let angular = t.angular();
        let near = |theta: f64| DVec3::new(theta.cos(), theta.sin(), 0.0);
        assert!(CPlane::new(DVec3::ZERO, DVec3::X, near(angular * 0.5), &t).is_none());
        assert!(CPlane::new(DVec3::ZERO, DVec3::X, near(angular * 100.0), &t).is_some());
    }

    /// The winding convention: `a -> b -> c` counter-clockwise seen from the
    /// normal side, matching `Plane::from_three_points` and the kernel's outward
    /// face normal.
    #[test]
    fn from_three_points_normal_follows_the_right_hand_rule() {
        let t = tol();
        let (a, b, c) = (
            DVec3::new(1.0, 1.0, 2.0),
            DVec3::new(4.0, 1.0, 2.0),
            DVec3::new(1.0, 3.0, 2.0),
        );
        let cp = CPlane::from_three_points(a, b, c, &t).expect("non-collinear");
        assert_eq!(cp.origin(), a, "the first point is the origin");
        assert!(cp.x_axis().distance(DVec3::X) <= EPS, "X runs a -> b");
        assert!(cp.z_axis().distance(DVec3::Z) <= EPS);
        // Reversing the winding reverses the normal.
        let flipped = CPlane::from_three_points(a, c, b, &t).expect("non-collinear");
        assert!(flipped.z_axis().distance(-DVec3::Z) <= EPS);
    }

    /// The two modules must agree on which way a plane faces, or a face built
    /// from a CPlane would be inside out. `plane.rs` points at this module for
    /// its axes; this is the test that pins the agreement.
    #[test]
    fn a_cplane_and_a_plane_agree_on_the_normal() {
        let t = tol();
        let (a, b, c) = (
            DVec3::new(0.0, 0.0, 1.0),
            DVec3::new(2.0, 0.5, 1.0),
            DVec3::new(0.0, 3.0, 4.0),
        );
        let cp = CPlane::from_three_points(a, b, c, &t).expect("non-collinear");
        let plane = Plane::from_three_points(a, b, c, &t).expect("non-collinear");
        assert!(cp.z_axis().distance(plane.normal(0.0, 0.0)) <= EPS);
        // And the documented conversion really does always succeed for a CPlane:
        // orthonormal axes are independent, which is all `Plane::new` demands.
        for frame in sample_frames() {
            let built = Plane::new(frame.origin(), frame.x_axis(), frame.y_axis(), &t)
                .expect("orthonormal axes always span a plane");
            assert!(built.normal(0.0, 0.0).distance(frame.z_axis()) <= EPS);
        }
    }

    #[test]
    fn from_three_points_rejects_degenerate_triangles() {
        let t = tol();
        let a = DVec3::new(1.0, 2.0, 3.0);
        for (name, b, c) in [
            ("collinear", a + DVec3::X, a + DVec3::X * 2.0),
            ("b coincident with a", a, a + DVec3::Y),
            ("c coincident with a", a + DVec3::X, a),
            ("all coincident", a, a),
        ] {
            assert!(
                CPlane::from_three_points(a, b, c, &t).is_none(),
                "{name} must be rejected"
            );
        }
    }

    // -- arbitrary-axis algorithm ------------------------------------------

    #[test]
    fn from_normal_of_world_z_is_the_world_frame() {
        let cp = CPlane::from_normal(DVec3::ZERO, DVec3::Z).expect("unit normal");
        assert_eq!(
            cp,
            CPlane::world(),
            "+Z must reproduce the world frame exactly"
        );
    }

    /// The mirror case, pinned against the DXF definition rather than intuition:
    /// `world_Y × -Z = -X`, so a downward-facing plane has X pointing to world
    /// -X and Y still pointing to world +Y. Getting this wrong yields a
    /// left-handed frame that looks right until something is mirrored.
    #[test]
    fn from_normal_of_minus_z_matches_the_dxf_definition() {
        let cp = CPlane::from_normal(DVec3::ZERO, -DVec3::Z).expect("unit normal");
        assert_eq!(cp.x_axis(), -DVec3::X);
        assert_eq!(cp.y_axis(), DVec3::Y);
        assert_eq!(cp.z_axis(), -DVec3::Z);
        assert_orthonormal_right_handed(&cp);
    }

    /// The reason for the `world_Z × N` branch: off the poles the X axis is
    /// exactly horizontal, so text and grid lines on a sloped plane stay level.
    /// `world_Z × N` has a zero Z component algebraically, and normalising
    /// preserves a zero, so this is an equality and not a tolerance test.
    #[test]
    fn away_from_the_poles_the_x_axis_is_exactly_horizontal() {
        for normal in [
            DVec3::X,
            DVec3::Y,
            DVec3::new(1.0, 1.0, 1.0),
            DVec3::new(0.3, -0.4, 8.0),
            DVec3::new(-5.0, 2.0, -1.0),
        ] {
            let cp = CPlane::from_normal(DVec3::ZERO, normal).expect("usable normal");
            assert_eq!(cp.x_axis().z, 0.0, "X must be level for normal {normal}");
            assert_orthonormal_right_handed(&cp);
        }
    }

    /// The branch is taken on a *cone*, not on degeneracy, and the boundary is
    /// the documented 1/64. The two branches are distinguishable without
    /// inspecting the implementation: `world_Z × N` has a zero Z component,
    /// `world_Y × N = (Nz, 0, -Nx)` has a zero Y component.
    #[test]
    fn the_pole_cone_boundary_is_one_sixty_fourth() {
        let inside = DVec3::new(POLE_CONE * 0.5, 0.0, 1.0).normalize();
        assert!(inside.x.abs() < POLE_CONE);
        let cp_inside = CPlane::from_normal(DVec3::ZERO, inside).expect("usable");
        assert_eq!(cp_inside.x_axis().y, 0.0, "inside the cone: world_Y branch");

        // Scaled so the *unit* normal's x component lands just outside 1/64.
        let outside = DVec3::new(POLE_CONE * 2.0, 0.0, 1.0).normalize();
        assert!(outside.x.abs() >= POLE_CONE);
        let cp_outside = CPlane::from_normal(DVec3::ZERO, outside).expect("usable");
        assert_eq!(
            cp_outside.x_axis().z,
            0.0,
            "outside the cone: world_Z branch"
        );
    }

    /// The failure the cone exists to prevent. Inside the pole region the frame
    /// varies smoothly with the normal, so a plane a hair off horizontal does
    /// not get a different X axis every frame of a drag. A "cross with Z unless
    /// it degenerates" implementation fails this outright.
    #[test]
    fn the_frame_is_continuous_near_the_poles() {
        let base = CPlane::from_normal(DVec3::ZERO, DVec3::Z).expect("usable");
        for wobble in [1e-12, 1e-9, 1e-6, 1e-3] {
            let cp =
                CPlane::from_normal(DVec3::ZERO, DVec3::new(wobble, -wobble, 1.0)).expect("usable");
            assert!(
                cp.x_axis().distance(base.x_axis()) < 10.0 * wobble,
                "a {wobble} rad wobble must not swing the X axis"
            );
            assert!(cp.y_axis().distance(base.y_axis()) < 10.0 * wobble);
            assert_orthonormal_right_handed(&cp);
        }
    }

    /// Only the direction of `normal` matters, and the stored Z reproduces it.
    #[test]
    fn from_normal_preserves_the_normal_direction_at_any_magnitude() {
        let t = tol();
        for normal in [
            DVec3::Z,
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(-4.0, 0.0, 0.25),
        ] {
            for scale in [1e-6, 1.0, 1e6] {
                let cp = CPlane::from_normal(DVec3::ZERO, normal * scale).expect("usable");
                assert!(t.same_dir(cp.z_axis(), normal), "scale {scale} changed Z");
            }
        }
    }

    #[test]
    fn from_normal_rejects_a_normal_with_no_direction() {
        for normal in [
            DVec3::ZERO,
            DVec3::new(f64::NAN, 0.0, 1.0),
            DVec3::new(0.0, f64::INFINITY, 1.0),
            DVec3::splat(1e200),
            DVec3::splat(1e-200),
        ] {
            assert!(
                CPlane::from_normal(DVec3::ZERO, normal).is_none(),
                "{normal} must be rejected"
            );
        }
        assert!(CPlane::from_normal(DVec3::splat(f64::NAN), DVec3::Z).is_none());
    }

    /// The two **entry points** to the "vector has no usable direction" rule
    /// must agree. Until `0.1a` the rule was written twice — `tol.rs`'s
    /// `sin_angle_between`, behind `Tolerance::same_dir`, and a private `unit`
    /// here, behind `CPlane::from_normal` — and nothing compared them, so the
    /// first edit to either could have moved one band without the other.
    ///
    /// `same_dir(v, v)` is true exactly when `v` has a usable direction (`u x u`
    /// is exactly zero, and `v . v` is never negative), and `from_normal`
    /// succeeds exactly then, so the two answers must match at every magnitude —
    /// including the band edges, where a divergence would appear first. The
    /// counters keep the sweep honest: a band that accepted or rejected
    /// everything would satisfy the equality vacuously.
    #[test]
    fn the_direction_rule_agrees_across_both_entry_points() {
        let t = tol();
        let (mut accepted, mut rejected) = (0, 0);
        for dir in [
            DVec3::X,
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(-4.0, 0.0, 0.25),
            DVec3::splat(1.0),
        ] {
            for m in [
                1e-200, 1e-160, 1e-154, 1e-100, 1e-6, 1.0, 1e6, 1e100, 1e154, 1e160, 1e200,
            ] {
                let v = dir * m;
                let usable = t.same_dir(v, v);
                assert_eq!(
                    usable,
                    CPlane::from_normal(DVec3::ZERO, v).is_some(),
                    "{dir} at magnitude {m}: the two entry points disagree"
                );
                if usable {
                    accepted += 1;
                } else {
                    rejected += 1;
                }
            }
        }
        assert!(
            accepted > 0 && rejected > 0,
            "the sweep must cross the band edge in both directions \
             ({accepted} accepted, {rejected} rejected)"
        );
        // The other two ways a vector is directionless, agreed on the same way.
        for v in [
            DVec3::ZERO,
            DVec3::new(f64::NAN, 1.0, 0.0),
            DVec3::new(f64::INFINITY, 1.0, 0.0),
            DVec3::new(0.0, f64::NEG_INFINITY, 1.0),
        ] {
            assert!(!t.same_dir(v, v), "{v} has no direction");
            assert!(CPlane::from_normal(DVec3::ZERO, v).is_none());
        }
    }

    // -- the frame map -----------------------------------------------------

    #[test]
    fn to_world_and_from_world_are_inverses() {
        let locals = [
            DVec3::ZERO,
            DVec3::new(5.0, 3.0, 0.0),
            DVec3::new(-2.5, 0.75, 12.0),
            DVec3::new(1e4, -1e4, 1e-3),
        ];
        for cp in sample_frames() {
            for local in locals {
                let round_trip = cp.from_world(cp.to_world(local));
                assert!(
                    round_trip.distance(local) <= 1e-9,
                    "local round trip drifted: {local} -> {round_trip}"
                );
                let world = cp.to_world(local);
                assert!(cp.to_world(cp.from_world(world)).distance(world) <= 1e-9);
            }
        }
    }

    /// The invariant orthonormality buys: the frame map is a rigid motion, so a
    /// distance typed on the CPlane is that distance in the model. A skew or
    /// scaled frame would fail this, which is why `CPlane` is not just a `Plane`
    /// with a nicer name.
    #[test]
    fn the_frame_map_is_an_isometry() {
        let a = DVec3::new(1.0, 2.0, -3.0);
        let b = DVec3::new(-4.0, 0.5, 6.0);
        let local_distance = a.distance(b);
        for cp in sample_frames() {
            let world_distance = cp.to_world(a).distance(cp.to_world(b));
            assert!(
                (world_distance - local_distance).abs() <= 1e-12,
                "distance {local_distance} became {world_distance}"
            );
        }
    }

    #[test]
    fn the_local_z_is_the_signed_distance_to_the_plane() {
        for cp in sample_frames() {
            for p in [
                DVec3::ZERO,
                DVec3::new(3.0, -1.0, 4.0),
                cp.origin() + cp.z_axis() * 2.5,
            ] {
                assert!((cp.from_world(p).z - cp.signed_distance(p)).abs() <= 1e-12);
            }
            // Positive on the normal side, negative behind, zero on it.
            assert!(cp.signed_distance(cp.origin() + cp.z_axis()) > 0.0);
            assert!(cp.signed_distance(cp.origin() - cp.z_axis()) < 0.0);
            assert!(cp.signed_distance(cp.origin()).abs() <= EPS);
        }
    }

    #[test]
    fn project_lands_on_the_plane_and_keeps_the_in_plane_position() {
        let t = tol();
        for cp in sample_frames() {
            for p in [DVec3::new(7.0, -2.0, 3.0), cp.origin() + cp.z_axis() * 9.0] {
                let projected = cp.project(p);
                assert!(
                    cp.contains_point(projected, &t),
                    "projection must be on the plane"
                );
                // Projection only removes the normal component.
                let (a, b) = (cp.from_world(p), cp.from_world(projected));
                assert!((a.x - b.x).abs() <= 1e-9 && (a.y - b.y).abs() <= 1e-9);
                // Idempotent, as any projection must be.
                assert!(cp.project(projected).distance(projected) <= 1e-12);
            }
        }
    }

    #[test]
    fn contains_point_uses_the_linear_tolerance() {
        let t = tol();
        let cp = CPlane::world();
        assert!(cp.contains_point(DVec3::new(1e4, -1e4, 0.0), &t));
        assert!(cp.contains_point(DVec3::Z * (t.linear() * 0.5), &t));
        assert!(
            !cp.contains_point(DVec3::Z * (t.linear() * 2.0), &t),
            "linear, not join: 2e-7 m off the plane is not on it"
        );
        assert!(
            !cp.contains_point(DVec3::Z * (t.join() * 0.5), &t),
            "the coarser join tolerance must not be used here"
        );
    }

    #[test]
    fn the_affine_transforms_agree_with_the_point_methods() {
        let locals = [
            DVec3::ZERO,
            DVec3::new(5.0, 3.0, 0.0),
            DVec3::new(-1.0, 2.0, 7.0),
        ];
        for cp in sample_frames() {
            let to = cp.to_world_transform();
            let from = cp.from_world_transform();
            for local in locals {
                assert!(to.transform_point3(local).distance(cp.to_world(local)) <= 1e-12);
                let world = cp.to_world(local);
                assert!(from.transform_point3(world).distance(cp.from_world(world)) <= 1e-12);
                // And they really are inverses of each other.
                assert!((from * to).transform_point3(local).distance(local) <= 1e-12);
            }
        }
    }

    // -- elevation ---------------------------------------------------------

    /// On a tilted plane, "elevate" is along the plane's own normal. Using world
    /// Z instead would move the frame *off* its own axis and silently change
    /// what a subsequent `from_world` reports.
    #[test]
    fn elevate_moves_along_the_normal_not_world_z() {
        let cp = CPlane::from_normal(DVec3::new(1.0, 2.0, 3.0), DVec3::new(1.0, 0.0, 1.0))
            .expect("usable");
        let raised = cp.elevate(2.0).expect("finite height");
        assert!(raised.origin().distance(cp.origin() + cp.z_axis() * 2.0) <= 1e-12);
        assert_ne!(
            raised.origin().z - cp.origin().z,
            2.0,
            "a tilted plane's elevation is not a world-Z shift"
        );
        assert!((raised.signed_distance(cp.origin()) + 2.0).abs() <= 1e-12);
    }

    #[test]
    fn elevate_preserves_the_axes_and_composes_additively() {
        for cp in sample_frames() {
            let stepwise = cp
                .elevate(1.5)
                .and_then(|c| c.elevate(-4.0))
                .expect("finite");
            let direct = cp.elevate(-2.5).expect("finite");
            assert_eq!(
                stepwise.x_axis(),
                cp.x_axis(),
                "axes must not be re-derived"
            );
            assert_eq!(stepwise.y_axis(), cp.y_axis());
            assert_eq!(stepwise.z_axis(), cp.z_axis());
            assert!(stepwise.origin().distance(direct.origin()) <= 1e-12);
            assert_eq!(cp.elevate(0.0).expect("finite"), cp);
        }
    }

    /// The Phase 5 tie to `model::Level`: a level is a name plus an elevation,
    /// and its frame is the world plane raised by that elevation. Pinned here so
    /// the unification does not need a second, divergent definition.
    #[test]
    fn a_world_frame_elevation_is_a_plain_z_shift() {
        let cp = CPlane::world().elevate(3.25).expect("finite");
        assert_eq!(cp.origin(), DVec3::new(0.0, 0.0, 3.25));
        assert_eq!(cp.z_axis(), DVec3::Z);
        assert_eq!(
            cp.to_world(DVec3::new(5.0, 3.0, 0.0)),
            DVec3::new(5.0, 3.0, 3.25)
        );
        assert_eq!(cp.signed_distance(DVec3::ZERO), -3.25);
    }

    #[test]
    fn elevate_rejects_a_height_that_would_break_the_frame() {
        let cp = CPlane::world();
        for height in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(cp.elevate(height).is_none(), "{height} must be rejected");
        }
        assert!(
            cp.elevate(f64::MAX).is_some_and(|c| c.origin().is_finite()),
            "a finite result stays finite"
        );
    }

    // -- exact rebuild, `F1a` ------------------------------------------------

    /// Numerical Recipes' LCG, seeded: a frame that cannot be reproduced is a
    /// failure nobody can debug. Mirrors the generator `pick.rs`'s tests use.
    struct Lcg(u64);

    impl Lcg {
        fn next_unit(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }

        fn next_signed(&mut self) -> f64 {
            self.next_unit() * 2.0 - 1.0
        }

        fn next_vec(&mut self) -> DVec3 {
            DVec3::new(self.next_signed(), self.next_signed(), self.next_signed())
        }
    }

    /// A spread of genuinely rotated frames — the population the drift was
    /// measured over, and the one `sample_frames` is too small and too
    /// axis-aligned to stand in for.
    fn random_frames(count: usize) -> Vec<CPlane> {
        let t = tol();
        let mut rng = Lcg(0x5eed_f1a0);
        let mut frames = Vec::with_capacity(count);
        while frames.len() < count {
            let origin = rng.next_vec() * 1000.0;
            if let Some(frame) = CPlane::new(origin, rng.next_vec(), rng.next_vec(), &t) {
                frames.push(frame);
            }
        }
        frames
    }

    /// **The property the row exists for.** A frame handed its own stored axes
    /// comes back as the *same* frame, under the `PartialEq` that
    /// PERSISTENCE.md §4.3.4 makes the identity notion for a round trip.
    #[test]
    fn a_frame_rebuilds_from_its_own_axes_exactly() {
        let t = tol();
        for cp in sample_frames().into_iter().chain(random_frames(20_000)) {
            let rebuilt =
                CPlane::from_parts(cp.origin(), cp.x_axis(), cp.y_axis(), cp.z_axis(), &t)
                    .expect("an orthonormal frame is accepted");
            assert_eq!(rebuilt, cp, "a stored frame must return unchanged");
        }
    }

    /// And the same for the frames [`CPlane::from_normal`] produces, whose axes
    /// come from the arbitrary-axis rule rather than from a caller's hints —
    /// including inside the pole cone, where that rule takes its other branch.
    #[test]
    fn an_arbitrary_axis_frame_rebuilds_from_its_own_axes_exactly() {
        let t = tol();
        let mut rng = Lcg(0x5eed_f1a1);
        for _ in 0..20_000 {
            let normal = rng.next_vec();
            // Half the sample forced inside the 1/64 pole cone, which is the
            // branch a uniform sample almost never reaches.
            let normal = if rng.next_unit() < 0.5 {
                DVec3::new(normal.x * 1e-3, normal.y * 1e-3, normal.z.signum())
            } else {
                normal
            };
            let Some(cp) = CPlane::from_normal(rng.next_vec() * 100.0, normal) else {
                continue;
            };
            let rebuilt =
                CPlane::from_parts(cp.origin(), cp.x_axis(), cp.y_axis(), cp.z_axis(), &t)
                    .expect("an orthonormal frame is accepted");
            assert_eq!(rebuilt, cp);
        }
    }

    /// **Why the row is not "just call `new`".** Re-normalising a frame's own
    /// axes changes them, so `CPlane::new` loses a rotated frame — this is the
    /// measurement that justified the constructor, kept as a test so nobody
    /// deletes it as redundant. The assertion is one-sided on purpose: the exact
    /// count depends on the sample, but that the drift is *common* and that
    /// `from_parts` never drifts are both properties of the code.
    #[test]
    fn re_normalising_a_stored_frame_is_what_loses_it() {
        let t = tol();
        let frames = random_frames(20_000);
        let drifted = frames
            .iter()
            .filter(|cp| CPlane::new(cp.origin(), cp.x_axis(), cp.y_axis(), &t) != Some(**cp))
            .count();

        assert!(
            drifted * 2 > frames.len(),
            "expected `new` to lose most rotated frames, lost {drifted} of {}",
            frames.len()
        );
        assert!(
            frames.iter().all(|cp| CPlane::from_parts(
                cp.origin(),
                cp.x_axis(),
                cp.y_axis(),
                cp.z_axis(),
                &t
            ) == Some(*cp)),
            "`from_parts` must lose none"
        );

        // The world frame is the case that hides the defect: it survives both.
        let w = CPlane::world();
        assert_eq!(CPlane::new(w.origin(), w.x_axis(), w.y_axis(), &t), Some(w));
    }

    /// A decoder is hostile-input parsing (PERSISTENCE.md §4.3.3): every way a
    /// stored frame can fail to be orthonormal and right-handed is refused, not
    /// repaired. Each case is one bad file.
    #[test]
    fn a_frame_that_is_not_orthonormal_is_refused() {
        let t = tol();
        let (o, x, y, z) = (DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z);
        let cases: [(&str, DVec3, DVec3, DVec3, DVec3); 12] = [
            ("scaled x", o, x * 2.0, y, z),
            ("scaled y", o, x, y * 0.5, z),
            ("scaled z", o, x, y, z * 3.0),
            (
                "skew: y not perpendicular to x",
                o,
                x,
                DVec3::new(1.0, 1.0, 0.0).normalize(),
                z,
            ),
            (
                "skew: z not perpendicular to x",
                o,
                x,
                y,
                DVec3::new(1.0, 0.0, 1.0).normalize(),
            ),
            ("mirrored: left-handed", o, x, y, -z),
            ("z is x cross y negated by swapping x and y", o, y, x, z),
            ("zero axis", o, DVec3::ZERO, y, z),
            ("nan axis", o, DVec3::new(f64::NAN, 0.0, 0.0), y, z),
            (
                "infinite axis",
                o,
                DVec3::new(f64::INFINITY, 0.0, 0.0),
                y,
                z,
            ),
            ("overflowing magnitude", o, x * 1e200, y, z),
            ("non-finite origin", DVec3::new(f64::NAN, 0.0, 0.0), x, y, z),
        ];

        for (name, origin, x_axis, y_axis, z_axis) in cases {
            assert!(
                CPlane::from_parts(origin, x_axis, y_axis, z_axis, &t).is_none(),
                "{name} must be refused"
            );
        }

        // The control: the same origin and axes, unmolested, are accepted.
        assert!(CPlane::from_parts(o, x, y, z, &t).is_some());
    }

    /// The band is `tol.angular()` and it is applied, not approximated: a
    /// deviation well inside it is accepted and one well outside is not. Without
    /// this the check could be a no-op, or tight enough to reject frames the
    /// other constructors legitimately produce.
    #[test]
    fn the_orthonormality_band_is_the_angular_tolerance() {
        let t = tol();
        let angular = t.angular();
        let tilted = |theta: f64| DVec3::new(theta.sin(), theta.cos(), 0.0);

        assert!(
            CPlane::from_parts(DVec3::ZERO, DVec3::X, tilted(angular * 0.5), DVec3::Z, &t)
                .is_some(),
            "a deviation inside the band is a rounded frame, not a broken one"
        );
        assert!(
            CPlane::from_parts(DVec3::ZERO, DVec3::X, tilted(angular * 100.0), DVec3::Z, &t)
                .is_none(),
            "a deviation outside the band is skew"
        );
    }

    /// What the constructor stores is what it was handed — not a cleaned-up
    /// version of it. The frame accepted just inside the band above is skew by a
    /// hair, and it must come back skew by exactly that hair: a constructor that
    /// silently re-derived `y` would pass every test above and still lose the
    /// round trip it exists to keep.
    #[test]
    fn an_accepted_frame_is_stored_verbatim() {
        let t = tol();
        let y = DVec3::new((t.angular() * 0.5).sin(), (t.angular() * 0.5).cos(), 0.0);
        let origin = DVec3::new(1.5, -2.5, 3.5);
        let cp = CPlane::from_parts(origin, DVec3::X, y, DVec3::Z, &t).expect("inside the band");

        assert_eq!(cp.origin(), origin);
        assert_eq!(cp.x_axis(), DVec3::X);
        assert_eq!(cp.y_axis(), y, "the stored axis must not be re-derived");
        assert_eq!(cp.z_axis(), DVec3::Z);
    }
}
