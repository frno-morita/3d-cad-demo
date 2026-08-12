//! Building levels, after IFC's `IfcBuildingStorey`. Task `0.6`.
//!
//! A level is a **named horizontal datum**: a name and an elevation, nothing more.
//! It is deliberately not a plane, a slab, or a container of geometry.
//!
//! The elevation is a model-space Z in **metres** (`AGENTS.md` invariant 5: Z-up,
//! 1 unit = 1 metre), not a height above sea level. Relating it to a survey datum
//! is [`super::MapConversion::orthogonal_height`]'s job — which is D8's whole
//! point, and why a level does not carry a second "real" elevation that could
//! drift out of agreement with the first.
//!
//! Phase 5 unified levels with named CPlanes in task `5.2`, and it was additive
//! exactly as `crate/src/cplane.rs#Room left for Phase 5` predicted: a level's
//! frame is [`Level::frame`] — `CPlane::world().elevate(elevation)` — derived on
//! demand and stored nowhere. A level is still a name plus an elevation, this
//! type gained no field, and [`CPlane`] gained no name. The lookup the rest of
//! Phase 5 reads is [`Document::frame_named`](super::Document::frame_named); every
//! level is one of its entries.

use crate::cplane::CPlane;

/// A named horizontal datum in the building.
///
/// `PartialOrd` is deliberately **not** derived. Ordering levels means ordering
/// them by elevation, which is a comparison of two `f64`s, and deriving would
/// instead order by declaration order of the fields — name first. That would sort
/// "Level 10" below "Level 2" and put a basement wherever its name fell.
/// [`Level::compare_by_elevation`] is the intended ordering.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    name: String,
    elevation: f64,
}

impl Level {
    /// A level at `elevation` metres in model space.
    ///
    /// `None` unless the elevation is finite. A `NaN` elevation is unorderable, so
    /// it would make the level list's sort order depend on comparison order — and
    /// it is always an upstream unit-conversion or parse bug, which substituting a
    /// default would hide.
    pub fn new(name: impl Into<String>, elevation: f64) -> Option<Self> {
        elevation.is_finite().then(|| Self {
            name: name.into(),
            elevation,
        })
    }

    /// The level's name, as shown to the user: `"Ground Floor"`, `"Level 2"`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Model-space Z of the level, in metres.
    pub const fn elevation(&self) -> f64 {
        self.elevation
    }

    /// The level as a construction plane: the world XY frame raised to this
    /// level's elevation. Task `5.2`, and the derivation
    /// `crate/src/cplane.rs#Room left for Phase 5` wrote down a phase early.
    ///
    /// **Derived, never stored** — that is the whole of the unification. A
    /// `CPlane` field beside the elevation would be a second copy of one fact,
    /// and [`Level::set_elevation`] would then have to keep the two in step; the
    /// disagreement that invites is what this method exists to make
    /// unrepresentable. `frame().origin()` is `(0, 0, elevation())` **exactly**,
    /// not within a tolerance, because [`CPlane::elevate`] shifts along the
    /// frame's own normal and the world frame's normal is `+Z`.
    ///
    /// The frame is the world frame's axes at a different origin, so typing
    /// `5,3` on a level means five metres east and three north of the model
    /// origin at that storey's height — the reading a plan view has to have. A
    /// level is the *horizontal* special case of a named CPlane; a tilted named
    /// frame is a frame from another source, which is why
    /// [`Document::named_frames`](super::Document::named_frames) is keyed on a
    /// name and yields a whole [`CPlane`] rather than an elevation.
    pub fn frame(&self) -> CPlane {
        // `elevate` is fallible only for a non-finite height or a non-finite
        // shifted origin, and `Level::new` and `Level::set_elevation` both
        // refuse a non-finite elevation, so the `None` arm is unreachable for
        // any `Level` that exists — `debug_assert` says so where the test suite
        // can hear it. It falls back rather than unwrapping for the reason
        // `crate/src/command/tools/mint.rs#pub fn placement_on` gives: a panic
        // on a path the drawing tools reach takes the canvas down with it, since
        // the wasm boundary has no unwind path.
        let frame = CPlane::world().elevate(self.elevation);
        debug_assert!(
            frame.is_some(),
            "a level's elevation is finite by construction, so its frame is buildable"
        );
        frame.unwrap_or_else(CPlane::world)
    }

    /// Rename the level. Names are labels, not identity — identity is the
    /// [`super::LevelId`] the document issued, so renaming cannot orphan the
    /// elements assigned to this level.
    pub fn rename(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Move the level. Returns `false` and changes nothing if `elevation` is not
    /// finite.
    ///
    /// **Moving a level moves the elements assigned to it** — **D43**, which is
    /// Revit's behaviour and IFC's `IfcLocalPlacement` chain: an element's world
    /// pose is its level's frame composed with its own
    /// [`Placement`](super::Placement), so re-elevating from `e` to `e'` shifts
    /// every element on the level by exactly `e' - e`.
    ///
    /// This method still writes one number and touches no element, and that is
    /// not a contradiction: under **D49** a tool authors its solid in model
    /// space and stores `(0, 0, -e)` as the element's placement
    /// (`crate/src/command/tools/mint.rs#pub fn placement_on`), so the shift is
    /// a *reading* of that chain rather than a rewrite of coordinates. Nothing
    /// composes the chain yet — Phase 7's regeneration is what will — which is
    /// why correcting a mistyped elevation is still safe today.
    ///
    /// This comment asserted the opposite until `5.2` ("moving a level does not
    /// move the elements assigned to it; a level is a datum they reference, not
    /// a transform they hang from"), which was the pre-D43 reading. D43 is
    /// user-directed and later, and it settled the question the other way; what
    /// changed here is the documented meaning, not the behaviour.
    pub fn set_elevation(&mut self, elevation: f64) -> bool {
        if !elevation.is_finite() {
            return false;
        }
        self.elevation = elevation;
        true
    }

    /// Total order by elevation, then by name to break ties.
    ///
    /// Total rather than partial, which [`Level::new`] earns by refusing a `NaN`
    /// elevation: without that guarantee `partial_cmp` could return `None` and the
    /// sort order would depend on the comparison order. Two levels at the same
    /// elevation are legitimate — an architectural and a structural datum on one
    /// floor — so the tie-break exists to make the ordering deterministic rather
    /// than to forbid the case.
    pub fn compare_by_elevation(&self, other: &Self) -> std::cmp::Ordering {
        self.elevation
            .partial_cmp(&other.elevation)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| self.name.cmp(&other.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use std::cmp::Ordering;

    fn level(name: &str, elevation: f64) -> Level {
        Level::new(name, elevation).expect("finite elevation")
    }

    /// Every elevation a `Level` can hold, including the ends of the range and
    /// the values where a naive `elevate` would be tempted to overflow.
    const ELEVATIONS: [f64; 11] = [
        0.0,
        -0.0,
        3.25,
        -3.5,
        40.0,
        1e-9,
        f64::MIN_POSITIVE,
        5e-324, // the smallest subnormal: still finite, still a legal elevation
        1e9,
        f64::MAX,
        f64::MIN,
    ];

    #[test]
    fn a_level_is_a_name_and_a_model_space_elevation() {
        let ground = level("Ground Floor", 0.0);
        assert_eq!(ground.name(), "Ground Floor");
        assert_eq!(ground.elevation(), 0.0);
        // Below the project base point is ordinary, not an error.
        assert_eq!(level("Basement", -3.5).elevation(), -3.5);
    }

    /// Ordering is by elevation, which is the ordering a user means by "the levels".
    /// Sorting by name would put Level 10 between Level 1 and Level 2, and a
    /// derived `PartialOrd` on this struct would do exactly that.
    #[test]
    fn levels_order_by_elevation_not_by_name() {
        let mut levels = [
            level("Level 2", 7.0),
            level("Basement", -3.5),
            level("Level 10", 35.0),
            level("Ground Floor", 0.0),
        ];
        levels.sort_by(Level::compare_by_elevation);
        let names: Vec<&str> = levels.iter().map(Level::name).collect();
        assert_eq!(names, ["Basement", "Ground Floor", "Level 2", "Level 10"]);
    }

    /// Two datums at one elevation are legitimate, so the ordering must be a total
    /// order rather than rejecting the case — and it must be deterministic, since
    /// the level list is part of a serialised document.
    #[test]
    fn levels_at_equal_elevation_order_deterministically() {
        let architectural = level("Level 2", 7.0);
        let structural = level("Level 2 Structural", 7.0);
        assert_eq!(
            architectural.compare_by_elevation(&structural),
            Ordering::Less
        );
        assert_eq!(
            structural.compare_by_elevation(&architectural),
            Ordering::Greater
        );
        assert_eq!(
            architectural.compare_by_elevation(&architectural),
            Ordering::Equal
        );

        // Two different input orders must sort alike.
        let sorted = |mut levels: Vec<Level>| -> Vec<String> {
            levels.sort_by(Level::compare_by_elevation);
            levels.iter().map(|l| l.name().to_string()).collect()
        };
        let forwards = sorted(vec![
            architectural.clone(),
            structural.clone(),
            level("Roof", 40.0),
        ]);
        let backwards = sorted(vec![
            level("Roof", 40.0),
            structural.clone(),
            architectural.clone(),
        ]);
        assert_eq!(forwards, backwards);
    }

    /// The ordering must be a genuine total order: antisymmetric and transitive
    /// across every pair, or `sort_by` is free to produce anything.
    #[test]
    fn the_ordering_is_antisymmetric_and_transitive() {
        let levels = [
            level("Basement", -3.5),
            level("Ground Floor", 0.0),
            level("Level 2", 7.0),
            level("Level 2 Structural", 7.0),
            level("Roof", 40.0),
        ];
        for a in &levels {
            for b in &levels {
                assert_eq!(
                    a.compare_by_elevation(b),
                    b.compare_by_elevation(a).reverse(),
                    "{} vs {}",
                    a.name(),
                    b.name()
                );
                for c in &levels {
                    if a.compare_by_elevation(b) != Ordering::Greater
                        && b.compare_by_elevation(c) != Ordering::Greater
                    {
                        assert_ne!(
                            a.compare_by_elevation(c),
                            Ordering::Greater,
                            "{} <= {} <= {}",
                            a.name(),
                            b.name(),
                            c.name()
                        );
                    }
                }
            }
        }
    }

    /// A `NaN` elevation is unorderable, so it is refused at construction rather
    /// than making the level list's order depend on comparison order.
    #[test]
    fn a_non_finite_elevation_is_refused() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Level::new("Bad", bad).is_none(), "{bad}");
        }
        let mut ground = level("Ground Floor", 0.0);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!ground.set_elevation(bad), "{bad}");
            assert_eq!(ground.elevation(), 0.0, "a refused move changes nothing");
        }
        assert!(ground.set_elevation(3.25));
        assert_eq!(ground.elevation(), 3.25);
    }

    /// The unification, asserted as arithmetic rather than trusted to the
    /// comment that predicted it: a level's frame is the world plane raised to
    /// its elevation, so plan coordinates read the same on every storey and only
    /// the height moves.
    #[test]
    fn a_levels_frame_is_the_world_plane_raised_to_its_elevation() {
        let frame = level("Level 2", 3.25).frame();
        assert_eq!(frame.origin(), DVec3::new(0.0, 0.0, 3.25));
        // Exactly the world axes: `elevate` moves the origin and re-derives
        // nothing, which is what keeps a level's frame from rotating.
        assert_eq!(frame.x_axis(), DVec3::X);
        assert_eq!(frame.y_axis(), DVec3::Y);
        assert_eq!(frame.z_axis(), DVec3::Z);
        // Typing `5,3` on this level means five east, three north, at 3.25 m.
        assert_eq!(
            frame.to_world(DVec3::new(5.0, 3.0, 0.0)),
            DVec3::new(5.0, 3.0, 3.25)
        );
        assert_eq!(frame.signed_distance(DVec3::ZERO), -3.25);
        // And the world plane itself is what a level at zero yields.
        assert_eq!(level("Ground Floor", 0.0).frame(), CPlane::world());
    }

    /// **The invariant the unification has to earn**: the frame and the
    /// elevation are one fact, so they cannot disagree — for every elevation a
    /// `Level` can hold, before and after a move. Exact equality, not a
    /// tolerance: the derivation shifts along `+Z` and adds nothing to X or Y.
    #[test]
    fn a_levels_frame_and_its_elevation_cannot_disagree() {
        for elevation in ELEVATIONS {
            let level = level("Datum", elevation);
            let frame = level.frame();
            assert_eq!(
                frame.origin(),
                DVec3::new(0.0, 0.0, elevation),
                "frame origin disagrees with elevation {elevation}"
            );
            assert_eq!(frame.origin().z, level.elevation());
            assert_eq!(frame.z_axis(), DVec3::Z, "at elevation {elevation}");
            // The fallback in `Level::frame` is unreachable, and this is the
            // sweep that says so: `elevate` is total over the elevations
            // `Level::new` accepts.
            assert!(
                CPlane::world().elevate(elevation).is_some(),
                "a constructible level must have a buildable frame ({elevation})"
            );
        }

        // A move carries the frame with it, because there is only one number.
        let mut moving = level("Level 2", 7.0);
        for elevation in ELEVATIONS {
            assert!(moving.set_elevation(elevation));
            assert_eq!(moving.frame().origin().z, elevation);
        }
        // A *refused* move leaves the frame where it was, for the same reason.
        let before = moving.frame();
        assert!(!moving.set_elevation(f64::NAN));
        assert_eq!(moving.frame(), before);
    }

    /// A frame carries no name (`crate/src/cplane.rs#Room left for Phase 5`), so
    /// renaming a level cannot change it and two datums on one floor share a
    /// frame exactly. This is what makes the name-to-`CPlane` lookup a map built
    /// over levels rather than a field inside one.
    #[test]
    fn a_frame_is_the_elevation_alone_and_carries_no_name() {
        let architectural = level("Level 2", 7.0);
        let structural = level("Level 2 Structural", 7.0);
        assert_eq!(architectural.frame(), structural.frame());
        assert_ne!(architectural, structural);

        let mut renamed = architectural.clone();
        renamed.rename("Second Floor");
        assert_eq!(renamed.frame(), architectural.frame());
    }

    /// Names are labels, not identity: renaming must not disturb the elevation, and
    /// identity lives in the id the document issued.
    #[test]
    fn renaming_a_level_leaves_its_elevation_untouched() {
        let mut ground = level("Ground Floor", 0.0);
        ground.rename("Level 0");
        assert_eq!(ground.name(), "Level 0");
        assert_eq!(ground.elevation(), 0.0);
        // Two levels may share a name; nothing here treats a name as unique.
        assert_ne!(level("Level 0", 0.0), level("Level 0", 3.0));
    }
}
