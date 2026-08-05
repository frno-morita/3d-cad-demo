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
//! Phase 5 unifies levels with named CPlanes (see `PLAN.md`), so a level will
//! eventually be able to act as a construction plane. That is additive: a CPlane
//! needs a frame, and a horizontal frame is derivable from an elevation alone.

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

    /// Rename the level. Names are labels, not identity — identity is the
    /// [`super::LevelId`] the document issued, so renaming cannot orphan the
    /// elements assigned to this level.
    pub fn rename(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Move the level. Returns `false` and changes nothing if `elevation` is not
    /// finite.
    ///
    /// Moving a level does **not** move the elements assigned to it. Elements carry
    /// their own coordinates; a level is a datum they reference, not a transform
    /// they hang from. Dragging geometry along with a level is a modelling
    /// operation (Phase 3), and conflating the two here would make it impossible to
    /// correct a mistyped elevation without disturbing the model.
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
    use std::cmp::Ordering;

    fn level(name: &str, elevation: f64) -> Level {
        Level::new(name, elevation).expect("finite elevation")
    }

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
