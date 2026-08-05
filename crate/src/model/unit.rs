//! Display units. Task `0.6`, per decision **D8**.
//!
//! **Storage is always metres.** This type drives the UI and command parsing
//! only; changing it must never rewrite a stored coordinate. That is not a style
//! preference — a document whose coordinates depend on the unit the user happened
//! to be viewing in cannot round-trip through IFC, and every tolerance in the
//! kernel is stated in metres (`kernel::tol`).
//!
//! The trap this module exists to close: **a quantity converts by the factor
//! raised to its dimension**. One square metre is 10.7639 square feet, not
//! 3.2808 — converting an area with a linear factor is the classic
//! quantity-takeoff bug, and it is silent because the number looks plausible. So
//! conversion is not exposed as a bare factor; it goes through
//! [`Unit::convert_from_metres`] with an explicit dimension, and
//! `PropertyValue` (see [`super::property`]) supplies that dimension from the
//! value's own type rather than from the caller.

/// A unit for displaying and entering lengths.
///
/// Imperial factors are the international definitions — `1 in = 0.0254 m` and
/// `1 ft = 0.3048 m` exactly, both exact by definition since 1959. The US survey
/// foot (1200/3937 m) is deliberately absent: it differs from the international
/// foot by 2 ppm, which at 1e4 m is 2 cm — well above the 1e-5 m join tolerance,
/// so the two cannot be conflated. Adding it later is an additive variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Unit {
    /// Millimetres. The usual working unit for architectural drawings in metric
    /// practice.
    Millimetre,
    /// Centimetres.
    Centimetre,
    /// Metres — the storage unit, and therefore the default.
    #[default]
    Metre,
    /// Kilometres.
    Kilometre,
    /// International inches (0.0254 m exactly).
    Inch,
    /// International feet (0.3048 m exactly).
    Foot,
}

impl Unit {
    /// Every unit, for exhaustive tests and for populating a UI. Adding a variant
    /// without extending this list makes the round-trip tests fail, which is the
    /// intent.
    pub const ALL: [Self; 6] = [
        Self::Millimetre,
        Self::Centimetre,
        Self::Metre,
        Self::Kilometre,
        Self::Inch,
        Self::Foot,
    ];

    /// How many metres one of this unit is. Always finite and strictly positive.
    pub const fn metres_per_unit(&self) -> f64 {
        match self {
            Self::Millimetre => 1e-3,
            Self::Centimetre => 1e-2,
            Self::Metre => 1.0,
            Self::Kilometre => 1e3,
            Self::Inch => 0.0254,
            Self::Foot => 0.3048,
        }
    }

    /// Short form for display and for command echo.
    pub const fn abbreviation(&self) -> &'static str {
        match self {
            Self::Millimetre => "mm",
            Self::Centimetre => "cm",
            Self::Metre => "m",
            Self::Kilometre => "km",
            Self::Inch => "in",
            Self::Foot => "ft",
        }
    }

    /// Parse an abbreviation, ASCII-case-insensitively. `None` for anything else.
    ///
    /// Only the abbreviations in [`Unit::abbreviation`] are accepted, and that is
    /// deliberate (**D12**): accepting a new spelling later is backwards
    /// compatible, whereas withdrawing one that documents in the wild already use
    /// is not. The command parser (task `1.0`) owns the surrounding syntax — how a
    /// unit suffix attaches to a number is its decision, not this module's.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|unit| text.eq_ignore_ascii_case(unit.abbreviation()))
    }

    /// Convert a magnitude **from metres** into this unit, for a quantity of the
    /// given `dimension`: 1 for a length, 2 for an area, 3 for a volume.
    ///
    /// The factor is raised to `dimension`, which is the entire point — see the
    /// module header. `dimension` may be 0 (a dimensionless count converts to
    /// itself, since `factor^0 == 1`) and may be negative, so a density in
    /// `kg/m^3` is expressible without a second code path.
    pub fn convert_from_metres(&self, magnitude: f64, dimension: i32) -> f64 {
        magnitude / self.metres_per_unit().powi(dimension)
    }

    /// Convert a magnitude in this unit **to metres**, for a quantity of the given
    /// `dimension`. The exact inverse of [`Unit::convert_from_metres`].
    pub fn convert_to_metres(&self, magnitude: f64, dimension: i32) -> f64 {
        magnitude * self.metres_per_unit().powi(dimension)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relative comparison, since none of the imperial factors is a power of two:
    /// exact-equality assertions on these would be testing f64 rounding rather
    /// than the conversion (see the `0.1` session log on power-of-two tolerances).
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn every_factor_is_finite_and_positive() {
        // A zero or negative factor would make conversion non-invertible, and a
        // non-finite one would poison every coordinate it touched.
        for unit in Unit::ALL {
            let factor = unit.metres_per_unit();
            assert!(factor.is_finite() && factor > 0.0, "{unit:?} -> {factor}");
        }
    }

    /// The storage unit must be the identity, or "storage is always metres" is
    /// merely a comment.
    #[test]
    fn metres_are_the_identity_at_every_dimension() {
        assert_eq!(Unit::Metre.metres_per_unit(), 1.0);
        for dimension in [-3, -1, 0, 1, 2, 3] {
            for magnitude in [0.0, 1.0, -2.5, 1e4] {
                assert_eq!(
                    Unit::Metre.convert_from_metres(magnitude, dimension),
                    magnitude
                );
                assert_eq!(
                    Unit::Metre.convert_to_metres(magnitude, dimension),
                    magnitude
                );
            }
        }
    }

    #[test]
    fn conversion_round_trips_through_every_unit_and_dimension() {
        for unit in Unit::ALL {
            for dimension in [0, 1, 2, 3] {
                for magnitude in [0.0, 1.0, 2.5, 1e-4, 1e4] {
                    let there = unit.convert_from_metres(magnitude, dimension);
                    let back = unit.convert_to_metres(there, dimension);
                    assert!(
                        close(back, magnitude),
                        "{unit:?}^{dimension}: {magnitude} -> {there} -> {back}"
                    );
                }
            }
        }
    }

    /// The bug this module exists to prevent. A linear factor applied to an area
    /// is wrong by the factor itself — here by 3.28x, which is large enough to
    /// matter and plausible enough to ship.
    #[test]
    fn a_quantity_converts_by_the_power_of_its_dimension() {
        let ft = Unit::Foot;
        // 1 m = 1/0.3048 ft
        let linear = 1.0 / 0.3048;
        assert!(close(ft.convert_from_metres(1.0, 1), linear));
        assert!(close(ft.convert_from_metres(1.0, 2), linear * linear));
        assert!(close(
            ft.convert_from_metres(1.0, 3),
            linear * linear * linear
        ));

        // Spelled out against the published conversions, so a wrong exponent is
        // visible as a wrong number rather than as a wrong formula.
        assert!(close(ft.convert_from_metres(1.0, 1), 3.280_839_895_013_123));
        assert!(close(
            ft.convert_from_metres(1.0, 2),
            10.763_910_416_709_722
        ));
        assert!(close(ft.convert_from_metres(1.0, 3), 35.314_666_721_488_59));

        // And the metric case, where the exponent is easy to see by eye: a square
        // metre is a million square millimetres, not a thousand.
        assert!(close(Unit::Millimetre.convert_from_metres(1.0, 2), 1e6));
        assert!(close(Unit::Millimetre.convert_from_metres(1.0, 3), 1e9));
    }

    /// A dimensionless quantity is unaffected by the display unit — `factor^0` is
    /// 1 for every unit, so counts and ratios need no special case.
    #[test]
    fn a_dimensionless_quantity_is_unit_independent() {
        for unit in Unit::ALL {
            assert_eq!(unit.convert_from_metres(7.0, 0), 7.0);
            assert_eq!(unit.convert_to_metres(7.0, 0), 7.0);
        }
    }

    /// Conversion must compose: metres to feet to metres to inches must equal
    /// metres to inches. Otherwise the UI accumulates drift as the user changes
    /// display units.
    #[test]
    fn conversions_compose_through_an_intermediate_unit() {
        for dimension in [1, 2, 3] {
            let direct = Unit::Inch.convert_from_metres(2.5, dimension);
            let via_feet = Unit::Inch.convert_from_metres(
                Unit::Foot
                    .convert_to_metres(Unit::Foot.convert_from_metres(2.5, dimension), dimension),
                dimension,
            );
            assert!(close(direct, via_feet), "dimension {dimension}");
        }
        // 12 inches to the foot, at every dimension.
        for dimension in [1, 2, 3] {
            let inches_per_foot = 12f64.powi(dimension);
            let one_foot_in_inches = Unit::Inch
                .convert_from_metres(Unit::Foot.convert_to_metres(1.0, dimension), dimension);
            assert!(close(one_foot_in_inches, inches_per_foot));
        }
    }

    /// Ordering is monotonic in size, so a UI listing `Unit::ALL` sorted reads
    /// smallest-to-largest rather than in declaration order by accident.
    #[test]
    fn units_are_ordered_by_magnitude_within_each_system() {
        let metric = [
            Unit::Millimetre,
            Unit::Centimetre,
            Unit::Metre,
            Unit::Kilometre,
        ];
        for pair in metric.windows(2) {
            assert!(pair[0].metres_per_unit() < pair[1].metres_per_unit());
            assert!(pair[0] < pair[1]);
        }
        assert!(Unit::Inch.metres_per_unit() < Unit::Foot.metres_per_unit());
        assert!(Unit::Inch < Unit::Foot);
    }

    #[test]
    fn parsing_round_trips_every_abbreviation_case_insensitively() {
        for unit in Unit::ALL {
            let abbreviation = unit.abbreviation();
            assert_eq!(Unit::parse(abbreviation), Some(unit));
            assert_eq!(Unit::parse(&abbreviation.to_uppercase()), Some(unit));
        }
        // Abbreviations must be distinct, or parsing is ambiguous.
        let mut seen = Vec::new();
        for unit in Unit::ALL {
            assert!(
                !seen.contains(&unit.abbreviation()),
                "duplicate abbreviation {}",
                unit.abbreviation()
            );
            seen.push(unit.abbreviation());
        }
    }

    #[test]
    fn parsing_rejects_anything_not_an_abbreviation() {
        for text in ["", " m", "m ", "metre", "meters", "'", "\"", "mmm", "yd"] {
            assert!(Unit::parse(text).is_none(), "{text:?} must be rejected");
        }
    }

    #[test]
    fn the_default_display_unit_is_the_storage_unit() {
        assert_eq!(Unit::default(), Unit::Metre);
    }
}
