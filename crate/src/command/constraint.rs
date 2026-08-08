//! Drawing constraints — **Ortho** and **Planar**. Owned by task `3.1`.
//!
//! One pure function, [`Constraints::apply`], turning the raw point a tool just
//! acquired into the point the user meant. Every Phase 3 tool acquires points;
//! this is the stage between "where the pointer is" and "where the vertex goes".
//!
//! Rhino's semantics, both of them **relative to the last picked point**:
//!
//! | Constraint | What it holds |
//! | --- | --- |
//! | Ortho | the direction: onto the nearest CPlane axis through the reference |
//! | Planar | the elevation: on the plane through the reference parallel to the CPlane |
//!
//! # The two act on disjoint components, which is why they are two toggles
//!
//! Written in the CPlane frame relative to the reference, a raw point is
//! `(du, dv, dw)`: two in-plane coordinates and a height above the plane. **Ortho
//! rewrites `(du, dv)` and never touches `dw`; Planar zeroes `dw` and never
//! touches `(du, dv)`.** So the composition order the brief asks for — Planar
//! then Ortho, both in the CPlane frame — is *stated* below and *tested*
//! (`the_two_constraints_commute`), and cannot matter: two maps on disjoint
//! coordinates commute. That is the whole point of implementing it this way
//! rather than as "project the point onto the axis line", which is the reading
//! that looks equivalent and is not: projecting the full 3-D point onto a line
//! through the reference would zero `dw` as a side effect, making Ortho subsume
//! Planar and leaving one of the two status-bar toggles with nothing to do
//! whenever the other was on.
//!
//! # Nothing here reads the CPlane's origin
//!
//! Both constraints are defined against the *reference*, so only the plane's
//! **axes** are used — [`CPlane::x_axis`], [`CPlane::y_axis`], [`CPlane::z_axis`].
//! Two CPlanes with the same axes and different origins constrain identically
//! (`the_cplane_origin_is_not_read`), which is the correct reading of "a plane
//! parallel to the construction plane through the last point" and is also what
//! keeps the arithmetic honest far from the model origin: the whole computation
//! is `reference + axes * (delta measured from the reference)`, so nothing ever
//! subtracts two site-scale coordinates that only differ in their last digits
//! (`0.4h`'s lesson, pinned at 1e4 m by `constraints_hold_at_the_model_bound`).
//!
//! The axes need no validation, and that is [`CPlane`]'s invariant paying for
//! itself: they are orthonormal by construction, with no setter that could break
//! it, so a dot product against them is a coordinate and `x * du + y * dv +
//! z * dw` reconstructs the point.
//!
//! # The 45° boundary is an angular band, not a float equality
//!
//! "Nearest axis" is ambiguous exactly on the diagonal, and the ambiguity is
//! real: the two answers there are a whole `|d|` apart, so *some* rule has to
//! break the tie and no rule makes the result continuous. What this module does
//! **not** do is write that tie as `du.abs() == dv.abs()`, a comparison that
//! essentially never fires on values that came out of a dot product, nor as a
//! *linear* band on `|du| - |dv|`, which would be a tie region whose angular
//! width changes with distance from the reference — 1e-7 m of slack is 1e-4 rad
//! for a point a millimetre away and 1e-11 rad for one at the far edge of the
//! model. The tie is a band on the **direction**, measured through
//! [`Tolerance::parallel`] — the crate's one angular band (`0.1a`) — against the
//! diagonal, and inside it the CPlane X axis wins. Scale invariance is asserted
//! directly in `the_forty_five_degree_tie_is_an_angular_band_at_every_scale`.
//!
//! The band earns its keep a second way, measured rather than argued: deleting
//! it (leaving a bare `|du| >= |dv|`) also reddens `the_two_constraints_commute`
//! at a 45° input. A bare magnitude comparison is decided by the last bit of a
//! dot product, so Planar-then-Ortho and Ortho-then-Planar — which recompute
//! `du` and `dv` from points that differ by an ulp — pick *different axes* and
//! land a full `|d| * sqrt(2)` apart. The band is what makes the tie stable
//! under a rounding-level perturbation, and therefore what makes the two
//! constraints commute in floating point and not merely in algebra.
//!
//! # What this module deliberately does not decide
//!
//! **Acquisition policy.** Whether a snap hit overrides Ortho (in Rhino it does)
//! is a question about the *loop* that gathers a point from pointer, snap and
//! typed input, and that loop is `3.4`'s. This module is handed a raw point and
//! a reference and answers with a point; it does not know where either came
//! from, which is what lets a scripted test drive it with no viewport.
//!
//! # Room left (D12)
//!
//! - **SmartTrack** — the Phase 3 checklist's named stretch — arrives at the
//!   `reference` parameter. An inference engine's job is to *propose* the
//!   reference (an endpoint being tracked, rather than the last picked point);
//!   the math below is unchanged by where the reference came from. Named, not
//!   built.
//! - The `reference` is [`Option`] because the first point of a command has no
//!   last point — the exact shape of `Session::last_point`, which is what the
//!   acquisition loop will hand over.
//! - [`Constraints`]'s fields are **private**, reachable only through
//!   [`Constraints::none`] and the `with_*`/`set_*`/`toggle_*` methods, so a
//!   third mode (Rhino's configurable ortho *angle*, or an axis-hysteresis
//!   state for the tie band) is an added field and not a breaking change. There
//!   is deliberately no `new(bool, bool)`: a pair of positional bools is a call
//!   site nobody can read.

use glam::DVec3;

use crate::cplane::CPlane;
use crate::kernel::tol::Tolerance;

/// Which drawing constraints are switched on — the state behind the status
/// bar's Ortho and Planar toggles.
///
/// [`Default`] is both off, matching Rhino's shipped state, and is the state in
/// which [`Constraints::apply`] is exactly the identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Constraints {
    ortho: bool,
    planar: bool,
}

impl Constraints {
    /// No constraint: [`Constraints::apply`] returns the raw point unchanged.
    pub const fn none() -> Self {
        Self {
            ortho: false,
            planar: false,
        }
    }

    /// This state with Ortho set as given.
    pub const fn with_ortho(self, on: bool) -> Self {
        Self { ortho: on, ..self }
    }

    /// This state with Planar set as given.
    pub const fn with_planar(self, on: bool) -> Self {
        Self { planar: on, ..self }
    }

    /// Is Ortho on?
    pub const fn ortho(&self) -> bool {
        self.ortho
    }

    /// Is Planar on?
    pub const fn planar(&self) -> bool {
        self.planar
    }

    /// Switch Ortho on or off.
    pub fn set_ortho(&mut self, on: bool) {
        self.ortho = on;
    }

    /// Switch Planar on or off.
    pub fn set_planar(&mut self, on: bool) {
        self.planar = on;
    }

    /// Flip Ortho, returning its new state — what a keyboard toggle or a status
    /// bar click does.
    pub fn toggle_ortho(&mut self) -> bool {
        self.ortho = !self.ortho;
        self.ortho
    }

    /// Flip Planar, returning its new state.
    pub fn toggle_planar(&mut self) -> bool {
        self.planar = !self.planar;
        self.planar
    }

    /// Is any constraint on? `false` means [`Constraints::apply`] is the
    /// identity, which a caller may use to skip work — never to skip the call,
    /// since the identity path still rejects an unusable point.
    pub const fn is_active(&self) -> bool {
        self.ortho || self.planar
    }

    /// The constrained point: `raw`, pulled onto whatever the active
    /// constraints allow, measured from `reference` in `cplane`'s frame.
    ///
    /// With **Ortho** on, the result lies on the CPlane axis through the
    /// reference that the raw point is nearest to — four directions, `±X` and
    /// `±Y` of the plane, not of the world. With **Planar** on, the result lies
    /// at the reference's height above the plane. With both, both; the two
    /// commute (see the module docs).
    ///
    /// `reference` is `None` for the first point of a command, where there is
    /// no last point: neither constraint has a line or a plane to hold the
    /// point against, so both are inapplicable and the raw point is returned.
    /// Rhino behaves the same way — before the first pick there is nothing for
    /// Ortho to be orthogonal *to*.
    ///
    /// # Failure
    ///
    /// `None` when `raw`, or a `reference` that was supplied, is not finite, or
    /// in the (unreachable-by-construction) case that the result is not. The
    /// reference is checked even when no constraint would read it: a non-finite
    /// last point means the command state upstream is already corrupt, and an
    /// answer that is only wrong once the user switches Ortho on is the kind of
    /// bug that gets blamed on Ortho.
    ///
    /// ```
    /// # use aurora::command::constraint::Constraints;
    /// # use aurora::cplane::CPlane;
    /// # use aurora::kernel::tol::Tolerance;
    /// # use glam::DVec3;
    /// let (tol, cplane) = (Tolerance::default(), CPlane::world());
    /// let reference = DVec3::new(1.0, 2.0, 3.0);
    /// let raw = reference + DVec3::new(5.0, 0.4, -0.25);
    /// let ortho = Constraints::none().with_ortho(true);
    /// // X dominates, so the point lands on the X axis through the reference --
    /// // and its height is untouched, because Planar is off.
    /// assert!(ortho
    ///     .apply(raw, Some(reference), &cplane, &tol)
    ///     .expect("finite")
    ///     .abs_diff_eq(DVec3::new(6.0, 2.0, 2.75), 1e-12));
    /// ```
    pub fn apply(
        &self,
        raw: DVec3,
        reference: Option<DVec3>,
        cplane: &CPlane,
        tol: &Tolerance,
    ) -> Option<DVec3> {
        if !raw.is_finite() {
            return None;
        }
        let reference = match reference {
            Some(reference) if reference.is_finite() => reference,
            // A supplied reference must be usable even if unused; see above.
            Some(_) => return None,
            None => return Some(raw),
        };
        if !self.is_active() {
            // Returned unrounded, not round-tripped through the frame: the
            // acquisition loop calls this on every pointer move, and the
            // no-constraint answer must be the point it was handed, bit for bit.
            return Some(raw);
        }

        // Coordinates of the raw point in the CPlane's axes, measured from the
        // reference. The plane's origin never enters.
        let delta = raw - reference;
        let (x_axis, y_axis, z_axis) = (cplane.x_axis(), cplane.y_axis(), cplane.z_axis());
        let (mut du, mut dv) = (delta.dot(x_axis), delta.dot(y_axis));
        let dw = if self.planar { 0.0 } else { delta.dot(z_axis) };
        if self.ortho {
            // Exactly one in-plane coordinate survives, which is what puts the
            // result on an axis rather than merely near one.
            if takes_x_axis(du, dv, tol) {
                dv = 0.0;
            } else {
                du = 0.0;
            }
        }

        let point = reference + x_axis * du + y_axis * dv + z_axis * dw;
        point.is_finite().then_some(point)
    }
}

/// Does Ortho project onto the CPlane's X axis, given the in-plane offset from
/// the reference? `false` means the Y axis.
///
/// The nearest axis is the one whose coordinate dominates. On the 45° diagonal
/// neither does, and the tie is detected as an **angular** band against that
/// diagonal — [`Tolerance::parallel`], the crate's single angular test, so this
/// band is the same band every other "is this direction that direction"
/// question in the crate uses — and resolved to X.
///
/// X rather than Y is a fixed choice, not a better one: on the diagonal the two
/// candidate points are `|d| * sqrt(2)` apart however the tie breaks, so the
/// requirement is that the rule be *stated* and *deterministic* rather than an
/// artefact of the last bit of a dot product. Both degenerate offsets take this
/// branch harmlessly: a zero in-plane offset has no direction, so `parallel` is
/// false (`0.1a` fails closed) and `0 >= 0` selects X, which yields the
/// reference point itself — the same answer either axis would have given.
fn takes_x_axis(du: f64, dv: f64, tol: &Tolerance) -> bool {
    let offset = DVec3::new(du, dv, 0.0);
    // `signum` picks the diagonal of the quadrant the offset is in; `parallel`
    // is sign-insensitive, so the other three diagonals answer the same way.
    let diagonal = DVec3::new(du.signum(), dv.signum(), 0.0);
    tol.parallel(offset, diagonal) || du.abs() >= dv.abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rounding slack for a point rebuilt from three dot products against
    /// orthonormal axes at unit scale: a handful of ulps, not a model
    /// tolerance. Deliberately far finer than `Tolerance::linear` (1e-7), which
    /// would let a genuinely wrong axis choice through at short range.
    const EPS: f64 = 1e-12;

    /// The same slack at the 1e4 m model bound (D8), where an ulp is ~2e-12 m.
    const EPS_FAR: f64 = 1e-9;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// World, rotated-in-plane, tilted and vertical frames, each with an origin
    /// deliberately far from the reference points the tests use — nothing here
    /// may depend on the plane's origin.
    fn sample_frames() -> Vec<CPlane> {
        let t = tol();
        vec![
            CPlane::world(),
            CPlane::new(
                DVec3::new(-120.0, 40.0, 3.0),
                DVec3::new(3.0_f64.sqrt() / 2.0, 0.5, 0.0),
                DVec3::Y,
                &t,
            )
            .expect("independent hints"),
            CPlane::from_normal(DVec3::new(5.0, -2.0, 1.0), DVec3::new(1.0, 0.0, 2.0))
                .expect("usable normal"),
            CPlane::from_normal(DVec3::new(0.0, 8.0, -3.0), DVec3::X).expect("vertical plane"),
        ]
    }

    /// A point at CPlane coordinates `(du, dv, dw)` measured from `reference`.
    /// Tests state their inputs in the frame, so every assertion below is
    /// frame-agnostic and runs against all of [`sample_frames`].
    fn offset(cplane: &CPlane, reference: DVec3, du: f64, dv: f64, dw: f64) -> DVec3 {
        reference + cplane.x_axis() * du + cplane.y_axis() * dv + cplane.z_axis() * dw
    }

    /// The `(du, dv, dw)` of `p` in `cplane`'s axes, measured from `reference`.
    fn coords(cplane: &CPlane, reference: DVec3, p: DVec3) -> DVec3 {
        let d = p - reference;
        DVec3::new(
            d.dot(cplane.x_axis()),
            d.dot(cplane.y_axis()),
            d.dot(cplane.z_axis()),
        )
    }

    fn ortho() -> Constraints {
        Constraints::none().with_ortho(true)
    }

    fn planar() -> Constraints {
        Constraints::none().with_planar(true)
    }

    fn both() -> Constraints {
        Constraints::none().with_ortho(true).with_planar(true)
    }

    #[track_caller]
    fn apply(c: Constraints, raw: DVec3, reference: DVec3, cplane: &CPlane) -> DVec3 {
        c.apply(raw, Some(reference), cplane, &tol())
            .expect("finite inputs must produce a point")
    }

    // -- the state ---------------------------------------------------------

    #[test]
    fn nothing_is_constrained_by_default() {
        let c = Constraints::default();
        assert_eq!(c, Constraints::none(), "Rhino ships both toggles off");
        assert!(!c.ortho() && !c.planar());
        assert!(!c.is_active());
        assert!(ortho().is_active() && planar().is_active() && both().is_active());
    }

    #[test]
    fn a_toggle_flips_one_constraint_and_reports_the_new_state() {
        let mut c = Constraints::none();
        assert!(c.toggle_ortho(), "the toggle returns the state it moved to");
        assert_eq!(c, ortho(), "and only Ortho moved");
        assert!(!c.toggle_ortho(), "two flips are the identity");
        assert_eq!(c, Constraints::none());

        c.set_planar(true);
        assert_eq!(c, planar());
        c.set_ortho(true);
        assert_eq!(c, both());
        // Setting a state it already holds is not a toggle.
        c.set_ortho(true);
        assert_eq!(c, both());
    }

    // -- the identity ------------------------------------------------------

    /// With nothing switched on the acquired point must come back **bit for
    /// bit**, not merely within tolerance: the acquisition loop runs this on
    /// every pointer move, and a frame round trip would let a point drift by an
    /// ulp per motion event for as long as the pointer hovers.
    #[test]
    fn no_constraint_returns_the_raw_point_exactly() {
        let t = tol();
        let reference = DVec3::new(1.0, 2.0, 3.0);
        for cplane in sample_frames() {
            for raw in [
                reference,
                DVec3::new(-7.25, 0.5, 12.0),
                DVec3::new(1e4, -1e4, 1e-3),
            ] {
                assert_eq!(
                    Constraints::none().apply(raw, Some(reference), &cplane, &t),
                    Some(raw)
                );
                assert_eq!(
                    Constraints::none().apply(raw, None, &cplane, &t),
                    Some(raw),
                    "and with no reference either"
                );
            }
        }
    }

    /// Before the first pick there is nothing to be orthogonal to and no plane
    /// to be held on, so every constraint is inapplicable — including the
    /// combination. This is the first point of every Phase 3 tool.
    #[test]
    fn without_a_reference_no_constraint_applies() {
        let t = tol();
        let raw = DVec3::new(3.0, -4.0, 5.0);
        for cplane in sample_frames() {
            for c in [Constraints::none(), ortho(), planar(), both()] {
                assert_eq!(
                    c.apply(raw, None, &cplane, &t),
                    Some(raw),
                    "{c:?} has no reference to measure from"
                );
            }
        }
    }

    // -- Ortho -------------------------------------------------------------

    /// The four directions, stated in the CPlane frame so this runs against a
    /// tilted and a vertical plane too. The dominant in-plane coordinate
    /// survives, the other is gone, and the height is untouched.
    #[test]
    fn ortho_projects_onto_the_nearest_cplane_axis() {
        let reference = DVec3::new(2.0, -1.0, 4.0);
        for cplane in sample_frames() {
            for (du, dv, expect_du, expect_dv) in [
                (5.0, 1.0, 5.0, 0.0),
                (-5.0, 1.0, -5.0, 0.0),
                (1.0, 5.0, 0.0, 5.0),
                (1.0, -5.0, 0.0, -5.0),
                (-0.75, -0.25, -0.75, 0.0),
            ] {
                let raw = offset(&cplane, reference, du, dv, 0.6);
                let got = apply(ortho(), raw, reference, &cplane);
                let want = offset(&cplane, reference, expect_du, expect_dv, 0.6);
                assert!(
                    got.distance(want) <= EPS,
                    "({du}, {dv}) -> {got}, wanted {want}"
                );
            }
        }
    }

    /// Rhino semantics: the axes are the **CPlane's**. On a plane rotated 30° in
    /// its own XY the constrained direction is 30° off world X, and a world-axis
    /// implementation — the obvious wrong one — lands somewhere else entirely.
    #[test]
    fn ortho_uses_the_cplane_axes_not_the_world_axes() {
        let t = tol();
        let cplane = CPlane::new(
            DVec3::new(-120.0, 40.0, 3.0),
            DVec3::new(3.0_f64.sqrt() / 2.0, 0.5, 0.0),
            DVec3::Y,
            &t,
        )
        .expect("independent hints");
        let reference = DVec3::new(1.0, 1.0, 0.0);
        let raw = offset(&cplane, reference, 4.0, 0.5, 0.0);
        let got = apply(ortho(), raw, reference, &cplane);

        assert!(
            t.same_dir(got - reference, cplane.x_axis()),
            "the offset must run along the plane's X axis"
        );
        let world_answer = DVec3::new(raw.x, reference.y, reference.z);
        assert!(
            got.distance(world_answer) > 0.1,
            "a world-axis implementation would return {world_answer}"
        );
    }

    /// The design decision this module turns on. Ortho constrains *direction*;
    /// if it also flattened the point onto the reference's plane it would be
    /// Planar as well, and one of the two toggles would be dead whenever the
    /// other was on.
    #[test]
    fn ortho_alone_leaves_the_height_above_the_plane_alone() {
        let reference = DVec3::new(-3.0, 6.0, 2.0);
        for cplane in sample_frames() {
            for dw in [-2.5, 0.0, 7.0] {
                let raw = offset(&cplane, reference, 3.0, 1.0, dw);
                let got = apply(ortho(), raw, reference, &cplane);
                assert!(
                    (coords(&cplane, reference, got).z - dw).abs() <= EPS,
                    "Ortho must not move the point off its own height"
                );
            }
        }
    }

    /// "Nearest" is the whole claim, so it is asserted against the alternative
    /// rather than against a hand-computed answer: the point Ortho returns is
    /// never further from the raw point than the other axis's would be. Swept
    /// through a full turn, skipping the diagonals where the two are equal by
    /// definition.
    #[test]
    fn the_chosen_axis_is_always_the_nearer_of_the_two() {
        let reference = DVec3::new(0.5, -2.0, 1.0);
        for cplane in sample_frames() {
            for step in 0..64 {
                // Offset by half a step so no sample lands on a diagonal.
                let theta = (step as f64 + 0.5) * std::f64::consts::TAU / 64.0;
                let (du, dv) = (3.0 * theta.cos(), 3.0 * theta.sin());
                let raw = offset(&cplane, reference, du, dv, 0.0);
                let got = apply(ortho(), raw, reference, &cplane);
                let alternative = if got.distance(offset(&cplane, reference, du, 0.0, 0.0)) <= EPS {
                    offset(&cplane, reference, 0.0, dv, 0.0)
                } else {
                    offset(&cplane, reference, du, 0.0, 0.0)
                };
                assert!(
                    got.distance(raw) <= alternative.distance(raw) + EPS,
                    "at {theta} rad the other axis was nearer"
                );
            }
        }
    }

    /// Ortho is a projection, so applying it to its own output changes nothing.
    /// A rule that re-picked the axis from the *constrained* offset each time
    /// would still pass at 3 o'clock and fail near the diagonals.
    #[test]
    fn ortho_is_idempotent() {
        let reference = DVec3::new(4.0, 4.0, -1.0);
        for cplane in sample_frames() {
            for step in 0..32 {
                let theta = step as f64 * std::f64::consts::TAU / 32.0;
                let raw = offset(
                    &cplane,
                    reference,
                    2.0 * theta.cos(),
                    2.0 * theta.sin(),
                    1.5,
                );
                for c in [ortho(), planar(), both()] {
                    let once = apply(c, raw, reference, &cplane);
                    let twice = apply(c, once, reference, &cplane);
                    assert!(twice.distance(once) <= EPS, "{c:?} is not idempotent");
                }
            }
        }
    }

    /// A raw point on the reference, or straight above it, has no in-plane
    /// direction to choose an axis from. Both axes give the same answer there,
    /// so the result is determined even though the choice is not.
    #[test]
    fn a_degenerate_in_plane_offset_still_has_one_answer() {
        let reference = DVec3::new(2.0, 3.0, 4.0);
        for cplane in sample_frames() {
            let on_top = apply(ortho(), reference, reference, &cplane);
            assert!(on_top.distance(reference) <= EPS);

            let above = offset(&cplane, reference, 0.0, 0.0, 9.0);
            assert!(
                apply(ortho(), above, reference, &cplane).distance(above) <= EPS,
                "a pure height offset is already on both axes"
            );
            assert!(
                apply(both(), above, reference, &cplane).distance(reference) <= EPS,
                "and Planar brings it back down to the reference"
            );
        }
    }

    // -- the 45 degree tie -------------------------------------------------

    /// The tie is a band on the **direction**, so the same angle decides the
    /// same way at a millimetre and at the model bound. The two scales bracket
    /// the implementations this rules out: a linear band on `|du| - |dv|` calls
    /// the 1e-6 rad case a tie at 1e-3 m (the coordinates differ by ~1.4e-9 m,
    /// inside `linear`) and calls the 5e-10 rad case decisive at 1e4 m (they
    /// differ by ~7e-6 m, outside it) — wrong in both directions.
    #[test]
    fn the_forty_five_degree_tie_is_an_angular_band_at_every_scale() {
        let t = tol();
        let inside = t.angular() * 0.5;
        let outside = 1e-6;
        let reference = DVec3::new(1.0, -2.0, 0.5);
        for cplane in sample_frames() {
            for radius in [1e-3, 1.0, 1e4] {
                let at = |theta: f64| {
                    let raw = offset(
                        &cplane,
                        reference,
                        radius * f64::cos(theta),
                        radius * f64::sin(theta),
                        0.0,
                    );
                    coords(&cplane, reference, apply(ortho(), raw, reference, &cplane))
                };
                let eighth = std::f64::consts::FRAC_PI_4;
                // Inside the band the X axis wins on both sides of the diagonal,
                // including the side where Y's coordinate is the larger.
                for theta in [eighth - inside, eighth, eighth + inside] {
                    let got = at(theta);
                    assert!(
                        got.y.abs() <= radius * 1e-9,
                        "at radius {radius}, {theta} rad is a tie and must take X, got {got}"
                    );
                }
                // Outside it, the dominant coordinate decides, at every radius.
                assert!(at(eighth - outside).y.abs() <= radius * 1e-9, "X dominates");
                assert!(at(eighth + outside).x.abs() <= radius * 1e-9, "Y dominates");
                // And the same, a quadrant round, where both coordinates are
                // negative: the tie band is not a first-quadrant special case.
                let fifth_eighth = eighth + std::f64::consts::PI;
                assert!(at(fifth_eighth).y.abs() <= radius * 1e-9);
                assert!(at(fifth_eighth - outside).y.abs() <= radius * 1e-9);
                assert!(at(fifth_eighth + outside).x.abs() <= radius * 1e-9);
            }
        }
    }

    // -- Planar ------------------------------------------------------------

    /// Planar holds the *height above the CPlane*, which on a tilted plane is
    /// not a world-Z shift — the same distinction `CPlane::elevate` makes.
    #[test]
    fn planar_holds_the_reference_height_and_nothing_else() {
        let reference = DVec3::new(-2.0, 5.0, 3.0);
        for cplane in sample_frames() {
            for (du, dv, dw) in [(4.0, 2.0, 6.0), (-1.5, 0.25, -3.0), (0.0, 0.0, 1.0)] {
                let raw = offset(&cplane, reference, du, dv, dw);
                let got = coords(&cplane, reference, apply(planar(), raw, reference, &cplane));
                assert!(got.z.abs() <= EPS, "the height must be the reference's");
                assert!(
                    (got.x - du).abs() <= EPS && (got.y - dv).abs() <= EPS,
                    "and the in-plane position must be untouched: {got}"
                );
            }
        }
    }

    /// The plane Planar holds the point on is the one through the *reference*,
    /// parallel to the CPlane — so a CPlane elevated away from the reference
    /// changes nothing at all.
    #[test]
    fn planar_holds_the_plane_through_the_reference_not_the_cplane() {
        let cplane = CPlane::world();
        let reference = DVec3::new(1.0, 1.0, 7.0);
        let raw = DVec3::new(4.0, 2.0, -3.0);
        let got = apply(planar(), raw, reference, &cplane);
        assert!(got.distance(DVec3::new(4.0, 2.0, 7.0)) <= EPS);
        assert!(
            !cplane.contains_point(got, &tol()),
            "the point is held at the reference's elevation, not dropped onto the CPlane"
        );
    }

    // -- composition -------------------------------------------------------

    /// The composition order the brief names — Planar then Ortho, both in the
    /// CPlane frame — cannot disagree with the other order, because the two act
    /// on disjoint coordinates. Asserted by running them in both orders and
    /// against the combined state, rather than argued.
    #[test]
    fn the_two_constraints_commute() {
        let reference = DVec3::new(3.0, -7.0, 2.5);
        for cplane in sample_frames() {
            for (du, dv, dw) in [
                (5.0, 1.0, 4.0),
                (1.0, 5.0, -4.0),
                (-2.0, -6.0, 0.5),
                (3.0, 3.0, 2.0),
            ] {
                let raw = offset(&cplane, reference, du, dv, dw);
                let planar_then_ortho = apply(
                    ortho(),
                    apply(planar(), raw, reference, &cplane),
                    reference,
                    &cplane,
                );
                let ortho_then_planar = apply(
                    planar(),
                    apply(ortho(), raw, reference, &cplane),
                    reference,
                    &cplane,
                );
                let combined = apply(both(), raw, reference, &cplane);
                assert!(planar_then_ortho.distance(combined) <= EPS);
                assert!(ortho_then_planar.distance(combined) <= EPS);
            }
        }
    }

    // -- the frame -------------------------------------------------------

    /// Only the axes are read. Two frames with the same axes and different
    /// origins — including one produced by `elevate`, which is exactly that —
    /// must constrain identically, because both constraints are defined against
    /// the reference.
    #[test]
    fn the_cplane_origin_is_not_read() {
        let t = tol();
        let reference = DVec3::new(2.0, -3.0, 1.0);
        for cplane in sample_frames() {
            let moved = CPlane::new(
                cplane.origin() + DVec3::new(500.0, -250.0, 90.0),
                cplane.x_axis(),
                cplane.y_axis(),
                &t,
            )
            .expect("orthonormal axes are independent");
            let elevated = cplane.elevate(12.0).expect("finite");
            for (du, dv, dw) in [(4.0, 1.0, 2.0), (1.0, 4.0, -2.0), (-3.0, -3.0, 0.0)] {
                let raw = offset(&cplane, reference, du, dv, dw);
                for c in [ortho(), planar(), both()] {
                    let base = apply(c, raw, reference, &cplane);
                    assert!(apply(c, raw, reference, &moved).distance(base) <= EPS);
                    assert!(apply(c, raw, reference, &elevated).distance(base) <= EPS);
                }
            }
        }
    }

    /// `0.4h`'s lesson: at the far edge of the model's coordinate range (±1e4 m,
    /// D8) the answer must still be the answer. Everything is measured from the
    /// reference, so the error here is a few ulps of 1e4 rather than of the
    /// distance to the CPlane's origin.
    #[test]
    fn constraints_hold_at_the_model_bound() {
        let reference = DVec3::new(9_000.0, -8_500.0, 1_200.0);
        for cplane in sample_frames() {
            let raw = offset(&cplane, reference, 12.0, 0.75, -3.5);
            let got = coords(&cplane, reference, apply(both(), raw, reference, &cplane));
            assert!(
                (got.x - 12.0).abs() <= EPS_FAR && got.y.abs() <= EPS_FAR && got.z.abs() <= EPS_FAR,
                "constrained coordinates drifted at the model bound: {got}"
            );
            // A millimetre of in-plane offset is still resolved at that range --
            // this is the case an f32 pipeline (~1.2 mm at 1e4 m, D30) loses.
            let fine = offset(&cplane, reference, 5.0, 1e-3, 0.0);
            let ortho_fine = coords(&cplane, reference, apply(ortho(), fine, reference, &cplane));
            assert!((ortho_fine.x - 5.0).abs() <= EPS_FAR && ortho_fine.y.abs() <= EPS_FAR);
            let planar_fine = coords(
                &cplane,
                reference,
                apply(planar(), fine, reference, &cplane),
            );
            assert!(
                (planar_fine.y - 1e-3).abs() <= EPS_FAR,
                "Planar must preserve a 1 mm in-plane offset at 1e4 m"
            );
        }
    }

    // -- failure -----------------------------------------------------------

    /// Every constraint fails closed on an unusable point, and so does the
    /// identity path: a non-finite reference is a corrupt command state, and
    /// answering happily until Ortho is switched on hides where the bug is.
    #[test]
    fn a_non_finite_input_is_rejected_by_every_state() {
        let t = tol();
        let cplane = CPlane::world();
        let good = DVec3::new(1.0, 2.0, 3.0);
        let bad = [
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::new(0.0, f64::INFINITY, 0.0),
            DVec3::new(0.0, 0.0, f64::NEG_INFINITY),
            DVec3::splat(f64::NAN),
        ];
        for c in [Constraints::none(), ortho(), planar(), both()] {
            for p in bad {
                assert!(
                    c.apply(p, Some(good), &cplane, &t).is_none(),
                    "{c:?} must reject a raw {p}"
                );
                assert!(
                    c.apply(good, Some(p), &cplane, &t).is_none(),
                    "{c:?} must reject a reference {p}"
                );
                assert!(
                    c.apply(p, None, &cplane, &t).is_none(),
                    "{c:?} must reject a raw {p} with no reference"
                );
            }
        }
    }

    /// Coordinates beyond the model's domain must not produce a non-finite
    /// point through the reconstruction. They are far outside D8's ±1e4 m, and
    /// the result is either a usable point or nothing.
    #[test]
    fn extreme_but_finite_coordinates_stay_finite_or_fail() {
        let t = tol();
        let cplane = CPlane::world();
        for (raw, reference) in [
            (DVec3::splat(f64::MAX), DVec3::ZERO),
            (DVec3::ZERO, DVec3::splat(f64::MAX)),
            (DVec3::splat(-f64::MAX), DVec3::splat(f64::MAX)),
            (DVec3::splat(1e300), DVec3::splat(-1e300)),
        ] {
            for c in [ortho(), planar(), both()] {
                assert!(
                    c.apply(raw, Some(reference), &cplane, &t)
                        .is_none_or(|p| p.is_finite()),
                    "{c:?} returned a non-finite point for {raw} from {reference}"
                );
            }
        }
    }

    /// The tolerance is a parameter, not a constant (invariant 4): a coarser
    /// angular band widens the 45° tie region, and that is observable.
    #[test]
    fn the_angular_band_comes_from_the_supplied_tolerance() {
        let cplane = CPlane::world();
        let reference = DVec3::ZERO;
        let theta = std::f64::consts::FRAC_PI_4 + 1e-6;
        let raw = DVec3::new(f64::cos(theta), f64::sin(theta), 0.0);

        let fine = tol();
        assert!(
            ortho()
                .apply(raw, Some(reference), &cplane, &fine)
                .expect("finite")
                .x
                .abs()
                <= 1e-9,
            "at 1e-9 rad this is not a tie: Y dominates"
        );

        let coarse = Tolerance::new(Tolerance::DEFAULT_LINEAR, 1e-4, Tolerance::DEFAULT_JOIN)
            .expect("valid");
        assert!(
            ortho()
                .apply(raw, Some(reference), &cplane, &coarse)
                .expect("finite")
                .y
                .abs()
                <= 1e-9,
            "at 1e-4 rad the same direction is inside the tie band: X wins"
        );
    }
}
