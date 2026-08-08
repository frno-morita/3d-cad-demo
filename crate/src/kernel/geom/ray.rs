//! Where a ray meets a surface. Moved here intact by task `0.2c`.
//!
//! **This is a home, not a rewrite**, the same shape `0.2b` gave
//! [`intersect`](super::intersect) and `3.0a` gave ray/segment. `4.0` needed
//! ray/plane for the gumball's planar handles and wrote it privately in
//! `crate/src/gumball.rs`; `3.4` needed the same question for the construction
//! plane, could not reach into another row's file, and wrote it again in
//! `crate/src/command/acquire.rs` — knowingly, and said so in the doc comment
//! this module replaces. Both bodies came across unchanged, both bands are the
//! ones they were written with, and neither call site's tests were edited; had
//! either been necessary, something other than a move had happened.
//!
//! # Why a ray is two vectors here and not a [`Ray`]
//!
//! `crate::camera::Ray` is the type both callers hold, and it is deliberately
//! not used in this signature. `kernel/` imports from outside itself in exactly
//! one place today (`kernel/tess.rs`, into `geometry`, at the GPU boundary it
//! exists to cross), and `camera.rs` says of `Ray` in its own docs that it is
//! "a viewing construct" — so taking one here would put the kernel's lowest
//! layer in debt to a module three layers above it, to save one argument.
//! **D21** is the repo's precedent and it is emphatic: it refused an upward
//! dependency at the cost of duplicating ~100 lines of prism builder. The cost
//! of refusing one here is a documented precondition, below.
//!
//! It also keeps the choice open. The extension this leaves room for (**D12**)
//! is ray/**surface** intersection — `0.5c` left cylinders unbuilt, and a face
//! carrying a `Surface` will want the same question answered against it. Those
//! live here, beside this one, and none of them should have to name a camera to
//! be called from a headless kernel; `SETUP-3` is the row that makes "the
//! kernel is independently consumable" a manifest-level fact rather than a
//! habit.
//!
//! # The precondition, stated once for the whole module
//!
//! **Direction vectors are unit length.** That is not a style rule: the edge-on
//! refusals here compare a dot or cross product against
//! [`Tolerance::angular`](crate::kernel::tol::Tolerance::angular), which is a
//! band on a *sine* and is therefore dimensionless and scale-free — but only
//! while both vectors are unit. Hand in a direction of length 2 and the same
//! band refuses a different set of rays. Callers holding a
//! [`Ray`](crate::camera::Ray) get this from its constructor; a caller building
//! a direction by hand normalises first.
//!
//! Following `geom`'s third convention, a query that cannot be answered **fails
//! closed with `None`** rather than returning a plausible wrong point: an
//! edge-on ray, a non-finite input, or an intersection the ray would have to
//! travel backwards to reach.

use crate::kernel::tol::Tolerance;
use glam::DVec3;

/// Where a ray meets the plane through `plane_origin` with normal
/// `plane_normal`, or `None` if it does not meet it usefully.
///
/// A point and a normal rather than a [`Plane`](super::Plane) or a
/// `CPlane`: both callers intersect planes they derive on the fly — the gumball
/// builds one per handle from an `Axis`, the acquisition loop has a `CPlane`
/// already — and demanding a checked frame would make the one that has no frame
/// construct a throwaway per drag frame. A free function over a point and a
/// normal is also what ray/surface generalises from (**D12**); a method on a
/// frame type is not.
///
/// Both `ray_direction` and `plane_normal` must be **unit length** — see the
/// module docs, which is where that precondition's teeth are.
///
/// `None` in three cases, each of which is a refusal rather than a substitution:
///
/// - **Edge-on.** With both vectors unit, `ray_direction . plane_normal` *is*
///   the sine of the angle between ray and plane, so `tol.angular()` is the
///   scale-free band to refuse at — the same test
///   [`ray_triangle`](crate::pick::ray_triangle) uses, and it does not drift
///   with how far away the plane is or how large the widget is on screen. A ray
///   in the plane meets it everywhere or nowhere and there is no point to
///   return.
/// - **Behind the pointer.** Under perspective everything past the vanishing
///   line solves to a negative `t`; accepting it would put the result on the
///   opposite side of the model from the cursor, which reads as a bug in the
///   tool rather than in the view. `t == 0` — the ray starting on the plane —
///   is a hit, not a refusal.
/// - **Non-finite arithmetic**, including a point that overflows on the way out
///   at a grazing angle the band admitted.
pub fn ray_plane(
    ray_origin: DVec3,
    ray_direction: DVec3,
    plane_origin: DVec3,
    plane_normal: DVec3,
    tol: &Tolerance,
) -> Option<DVec3> {
    let denominator = ray_direction.dot(plane_normal);
    if !denominator.is_finite() || denominator.abs() <= tol.angular() {
        return None;
    }
    let t = (plane_origin - ray_origin).dot(plane_normal) / denominator;
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    let point = ray_origin + ray_direction * t;
    point.is_finite().then_some(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// The answer is a point *on* the plane, asserted as the plane equation
    /// rather than against a hand-computed coordinate: that is the invariant a
    /// caller depends on, and it holds for planes that are not axis-aligned.
    #[test]
    fn the_hit_lies_on_the_plane_and_on_the_ray() {
        let normal = DVec3::new(1.0, 2.0, -3.0).normalize();
        let plane_origin = DVec3::new(0.5, -1.0, 4.0);
        let ray_origin = DVec3::new(-7.0, 3.0, 2.0);
        let direction = DVec3::new(2.0, -0.5, 1.0).normalize();

        let hit = ray_plane(ray_origin, direction, plane_origin, normal, &tol())
            .expect("a ray aimed across a plane meets it");

        assert!(
            (hit - plane_origin).dot(normal).abs() < 1e-9,
            "on the plane: {hit}"
        );
        // On the ray, and in front of it: the residual after projecting the
        // offset back onto the direction is zero, and the projection positive.
        let offset = hit - ray_origin;
        let along = offset.dot(direction);
        assert!(along > 0.0, "in front of the ray origin");
        assert!(
            (offset - direction * along).length() < 1e-9,
            "on the ray: {hit}"
        );
    }

    /// Which way the normal points is a description of the plane, not of the
    /// intersection, so flipping it must not move the answer by a single ulp.
    /// A sign error in the numerator or the denominator alone breaks this;
    /// flipping both is what makes it exact.
    #[test]
    fn the_normals_sign_does_not_move_the_hit() {
        let normal = DVec3::new(0.0, 0.0, 1.0);
        let origin = DVec3::new(1.0, 2.0, 3.0);
        let ray_origin = DVec3::new(1.0, 2.0, 10.0);
        let direction = DVec3::new(0.3, -0.2, -1.0).normalize();

        let up = ray_plane(ray_origin, direction, origin, normal, &tol());
        let down = ray_plane(ray_origin, direction, origin, -normal, &tol());
        assert_eq!(up, down, "the plane is the same plane either way");
        assert!(up.is_some());
    }

    /// A ray starting on the plane hits it at `t = 0`, exactly where it starts.
    /// The refusal is `t < 0`, and moving it to `t <= 0` would silently break
    /// the pointer at the moment it crosses the construction plane.
    #[test]
    fn a_ray_starting_on_the_plane_hits_it_where_it_starts() {
        let start = DVec3::new(2.0, -3.0, 0.0);
        let hit = ray_plane(start, DVec3::Z, DVec3::ZERO, DVec3::Z, &tol());
        assert_eq!(hit, Some(start));
    }

    /// The edge-on band is `tol.angular()` on the sine, and it is **scale-free**
    /// — the property the dot-product form exists for. The same grazing angle is
    /// refused whether the plane is a metre away or ten kilometres away, so a
    /// gumball drag does not become acquirable by zooming out.
    #[test]
    fn the_edge_on_band_is_an_angle_and_does_not_drift_with_distance() {
        let angular = tol().angular();
        let plane_normal = DVec3::Z;
        for distance in [1.0, 1e2, 1e4] {
            let ray_origin = DVec3::new(0.0, 0.0, distance);
            // Sine of the angle to the plane is exactly `sine` by construction:
            // the direction's Z component is what the dot product reads.
            for sine in [0.0, angular * 0.5, angular] {
                let direction = DVec3::new((1.0 - sine * sine).sqrt(), 0.0, -sine);
                assert_eq!(
                    ray_plane(ray_origin, direction, DVec3::ZERO, plane_normal, &tol()),
                    None,
                    "a ray {sine} off a plane {distance} m away is edge-on"
                );
            }
            // Ten times the band is decided, at every distance.
            let sine = angular * 10.0;
            let direction = DVec3::new((1.0 - sine * sine).sqrt(), 0.0, -sine);
            assert!(
                ray_plane(ray_origin, direction, DVec3::ZERO, plane_normal, &tol()).is_some(),
                "a ray {sine} off a plane {distance} m away meets it"
            );
        }
    }

    /// A plane behind the ray is not acquirable, and the test is on the ray's
    /// direction rather than on any coordinate: the same plane is a hit or a
    /// miss depending only on which way the ray points.
    #[test]
    fn a_plane_behind_the_ray_is_refused() {
        let plane_origin = DVec3::new(0.0, 0.0, -5.0);
        let ray_origin = DVec3::ZERO;
        assert_eq!(
            ray_plane(ray_origin, DVec3::Z, plane_origin, DVec3::Z, &tol()),
            None,
            "the plane is behind the ray"
        );
        assert!(
            ray_plane(ray_origin, -DVec3::Z, plane_origin, DVec3::Z, &tol()).is_some(),
            "and in front of it when the ray turns round"
        );
    }

    /// Non-finite input is refused, never answered with a plausible point. `inf`
    /// is the dangerous half: unlike `NaN` it survives arithmetic that looks
    /// like it succeeded, and a caller would place geometry at it.
    #[test]
    fn non_finite_input_is_never_answered_with_a_point() {
        let good = (DVec3::new(0.0, 0.0, 5.0), -DVec3::Z, DVec3::ZERO, DVec3::Z);
        assert!(
            ray_plane(good.0, good.1, good.2, good.3, &tol()).is_some(),
            "the control case is a hit"
        );
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let poison = DVec3::new(bad, 0.0, 0.0);
            for spoiled in [
                (poison, good.1, good.2, good.3),
                (good.0, poison, good.2, good.3),
                (good.0, good.1, poison, good.3),
                (good.0, good.1, good.2, poison),
            ] {
                assert_eq!(
                    ray_plane(spoiled.0, spoiled.1, spoiled.2, spoiled.3, &tol()),
                    None,
                    "{bad} in any argument leaves no point to return"
                );
            }
        }
    }

    /// The ray and the plane are not interchangeable, which is the one mistake
    /// four same-typed vector arguments invite. Both transpositions a call site
    /// can make are *detectable* — neither silently returns the right answer —
    /// which is what makes the argument order a contract rather than a hope.
    ///
    /// Note the second one especially: a dot product is symmetric, so swapping
    /// the direction with the normal leaves the edge-on denominator identical
    /// and only the point moves. A test that checked the refusals alone would
    /// pass with those two arguments crossed.
    #[test]
    fn neither_transposition_of_the_arguments_is_silent() {
        let ray_origin = DVec3::new(0.0, 0.0, 6.0);
        let direction = DVec3::new(0.0, 0.6, -0.8);
        let plane_origin = DVec3::new(1.0, 2.0, 3.0);
        let normal = DVec3::Z;

        let right = ray_plane(ray_origin, direction, plane_origin, normal, &tol());
        assert!(right.is_some(), "the control case is a hit");
        assert_ne!(
            ray_plane(plane_origin, direction, ray_origin, normal, &tol()),
            right,
            "the two origins are not interchangeable"
        );
        assert_ne!(
            ray_plane(ray_origin, normal, plane_origin, direction, &tol()),
            right,
            "the direction and the normal are not interchangeable"
        );
    }
}
