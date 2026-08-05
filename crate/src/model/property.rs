//! Typed properties, aligned with IFC's `IfcPropertySet` /
//! `IfcPropertySingleValue`. Task `0.6`.
//!
//! Properties are **typed, not stringly typed**, and that is the substance of this
//! module rather than a nicety. Two consequences:
//!
//! 1. A value knows its own **dimension**, so it converts to a display unit by the
//!    right power without the caller having to remember (see [`super::unit`]). An
//!    area stored as a bare `f64` in a `HashMap<String, f64>` has no way to defend
//!    itself against being converted linearly.
//! 2. A type mismatch **reads as absent, never as a coercion**. Asking for the
//!    length of a property that holds the text `"3"` yields `None`. Returning `3.0`
//!    would let a typo in an IFC import become a dimension in a model, and nothing
//!    downstream could tell.
//!
//! Numeric magnitudes are **always in metres** (or m^2 / m^3), like every other
//! stored coordinate — D8. The display unit is applied on the way out, by
//! [`PropertyValue::display_magnitude`].

use std::collections::BTreeMap;

use super::unit::Unit;

/// A single property value.
///
/// Mirrors the useful subset of `IfcValue`. The quantity variants are separate
/// types rather than one `Number` with a dimension field because the dimension is
/// not data the user should be able to get wrong — it is fixed by which
/// constructor was called, and a `Length` can therefore never be silently
/// reinterpreted as an `Area`.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    /// A dimensionless real: a ratio, a U-value, a fire rating in hours.
    Number(f64),
    /// A length, in metres.
    Length(f64),
    /// An area, in square metres.
    Area(f64),
    /// A volume, in cubic metres.
    Volume(f64),
    /// A whole number of things. `i64` rather than `u64` because a count
    /// difference is a legitimate derived quantity.
    Count(i64),
    /// A flag: `IsExternal`, `LoadBearing`.
    Boolean(bool),
    /// Free text: a name, a classification code, a specification reference.
    Text(String),
}

impl PropertyValue {
    /// A dimensionless real. `None` unless finite.
    pub fn number(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self::Number(value))
    }

    /// A length in metres. `None` unless finite.
    ///
    /// Negative is allowed: an offset, an eccentricity or a level difference is
    /// legitimately signed.
    pub fn length(metres: f64) -> Option<Self> {
        metres.is_finite().then_some(Self::Length(metres))
    }

    /// An area in square metres. `None` unless finite and non-negative.
    ///
    /// Unlike a length, a negative area is always a bug — signed areas are a
    /// winding-order device inside the kernel, never a property of a building
    /// element — so it is rejected here rather than propagated into a schedule.
    pub fn area(square_metres: f64) -> Option<Self> {
        (square_metres.is_finite() && square_metres >= 0.0).then_some(Self::Area(square_metres))
    }

    /// A volume in cubic metres. `None` unless finite and non-negative, for the
    /// same reason as [`PropertyValue::area`].
    pub fn volume(cubic_metres: f64) -> Option<Self> {
        (cubic_metres.is_finite() && cubic_metres >= 0.0).then_some(Self::Volume(cubic_metres))
    }

    /// A count.
    pub const fn count(value: i64) -> Self {
        Self::Count(value)
    }

    /// A flag.
    pub const fn boolean(value: bool) -> Self {
        Self::Boolean(value)
    }

    /// Free text.
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    /// The power of length this value is measured in: 1 for a length, 2 for an
    /// area, 3 for a volume. `None` for anything with no length dimension, which
    /// is not the same as `Some(0)` — a boolean has no magnitude to convert at
    /// all, whereas a dimensionless number has one that happens to be invariant.
    pub const fn dimension(&self) -> Option<i32> {
        match self {
            Self::Number(_) => Some(0),
            Self::Length(_) => Some(1),
            Self::Area(_) => Some(2),
            Self::Volume(_) => Some(3),
            Self::Count(_) | Self::Boolean(_) | Self::Text(_) => None,
        }
    }

    /// The stored magnitude in **metres**, for the variants that have one.
    pub const fn magnitude(&self) -> Option<f64> {
        match self {
            Self::Number(v) | Self::Length(v) | Self::Area(v) | Self::Volume(v) => Some(*v),
            Self::Count(_) | Self::Boolean(_) | Self::Text(_) => None,
        }
    }

    /// The magnitude as it should be **shown** in `unit`, converted by this
    /// value's own dimension. `None` for the non-magnitude variants.
    ///
    /// This is the only supported way to display a quantity. Reading
    /// [`PropertyValue::magnitude`] and multiplying by a factor obtained
    /// elsewhere is how an area gets converted linearly.
    pub fn display_magnitude(&self, unit: Unit) -> Option<f64> {
        let dimension = self.dimension()?;
        let magnitude = self.magnitude()?;
        Some(unit.convert_from_metres(magnitude, dimension))
    }

    /// The stored length in metres, or `None` if this is not a `Length`.
    pub const fn as_length(&self) -> Option<f64> {
        match self {
            Self::Length(v) => Some(*v),
            _ => None,
        }
    }

    /// The stored area in square metres, or `None` if this is not an `Area`.
    pub const fn as_area(&self) -> Option<f64> {
        match self {
            Self::Area(v) => Some(*v),
            _ => None,
        }
    }

    /// The stored volume in cubic metres, or `None` if this is not a `Volume`.
    pub const fn as_volume(&self) -> Option<f64> {
        match self {
            Self::Volume(v) => Some(*v),
            _ => None,
        }
    }

    /// The stored dimensionless number, or `None` if this is not a `Number`.
    pub const fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(v) => Some(*v),
            _ => None,
        }
    }

    /// The stored count, or `None` if this is not a `Count`.
    pub const fn as_count(&self) -> Option<i64> {
        match self {
            Self::Count(v) => Some(*v),
            _ => None,
        }
    }

    /// The stored flag, or `None` if this is not a `Boolean`.
    pub const fn as_boolean(&self) -> Option<bool> {
        match self {
            Self::Boolean(v) => Some(*v),
            _ => None,
        }
    }

    /// The stored text, or `None` if this is not `Text`. In particular a number
    /// does **not** render itself as text here: formatting is a UI concern and
    /// must not masquerade as the stored value.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(v) => Some(v),
            _ => None,
        }
    }
}

/// A named group of properties, as in `IfcPropertySet` — `Pset_WallCommon` and
/// friends.
///
/// Keys are ordered (`BTreeMap`), not hashed. `Document` is the undo snapshot unit
/// (task `1.2`) and will be serialised, so iteration order has to be a function of
/// the contents alone: with a `HashMap`, two documents with identical properties
/// would serialise to different bytes and a snapshot diff would show phantom
/// changes.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertySet {
    name: String,
    properties: BTreeMap<String, PropertyValue>,
}

impl PropertySet {
    /// An empty set with the given name — conventionally an IFC pset name such as
    /// `Pset_WallCommon`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            properties: BTreeMap::new(),
        }
    }

    /// The set's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Rename the set.
    pub fn rename(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Insert or replace a property, returning the previous value if there was
    /// one. Replacing a property with one of a *different* type is allowed — an
    /// import may legitimately correct a type — and the return value is what lets
    /// a caller notice it happened.
    pub fn set(&mut self, key: impl Into<String>, value: PropertyValue) -> Option<PropertyValue> {
        self.properties.insert(key.into(), value)
    }

    /// Look a property up by key.
    pub fn get(&self, key: &str) -> Option<&PropertyValue> {
        self.properties.get(key)
    }

    /// Remove a property, returning it.
    pub fn remove(&mut self, key: &str) -> Option<PropertyValue> {
        self.properties.remove(key)
    }

    /// Whether a property with this key exists, whatever its type.
    pub fn contains(&self, key: &str) -> bool {
        self.properties.contains_key(key)
    }

    /// Number of properties.
    pub fn len(&self) -> usize {
        self.properties.len()
    }

    /// Whether the set holds no properties.
    pub fn is_empty(&self) -> bool {
        self.properties.is_empty()
    }

    /// Properties in key order. Deterministic — see the type-level note.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &PropertyValue)> {
        self.properties.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// A length in metres, or `None` if the key is absent **or holds another
    /// type**. The two cases are deliberately indistinguishable to the caller:
    /// both mean "this set does not give me a length", and the only alternative —
    /// coercing — is the failure this module exists to prevent.
    pub fn length(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_length()
    }

    /// An area in square metres, subject to the same rule as
    /// [`PropertySet::length`].
    pub fn area(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_area()
    }

    /// A volume in cubic metres.
    pub fn volume(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_volume()
    }

    /// A dimensionless number.
    pub fn number(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_number()
    }

    /// A count.
    pub fn count(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_count()
    }

    /// A flag.
    pub fn boolean(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_boolean()
    }

    /// Text.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    fn every_variant() -> Vec<PropertyValue> {
        vec![
            PropertyValue::number(0.75).expect("finite"),
            PropertyValue::length(2.4).expect("finite"),
            PropertyValue::area(12.5).expect("finite and non-negative"),
            PropertyValue::volume(30.0).expect("finite and non-negative"),
            PropertyValue::count(3),
            PropertyValue::boolean(true),
            PropertyValue::text("EI60"),
        ]
    }

    /// The core rule: a typed read of a differently-typed property is absent, not
    /// coerced. A `Text("3")` reading as `3.0` would turn an import typo into a
    /// dimension with nothing downstream able to detect it.
    #[test]
    fn a_typed_read_never_coerces_another_type() {
        let mut set = PropertySet::new("Pset_Test");
        set.set("three", PropertyValue::text("3"));
        assert_eq!(set.text("three"), Some("3"));
        assert!(set.contains("three"), "the property does exist");
        assert_eq!(set.number("three"), None);
        assert_eq!(set.length("three"), None);
        assert_eq!(set.count("three"), None);
        assert_eq!(set.boolean("three"), None);

        // And the same in the other direction: a number is not text.
        set.set("width", PropertyValue::length(3.0).expect("finite"));
        assert_eq!(set.length("width"), Some(3.0));
        assert_eq!(set.text("width"), None);
        assert_eq!(set.number("width"), None, "a Length is not a bare Number");
        assert_eq!(set.area("width"), None, "a Length is not an Area");
    }

    /// The dangerous half of the rule above, and the one a `Text`-only test misses:
    /// the *quantity* variants all carry an `f64`, so a getter implemented as
    /// "return the magnitude" would coerce an area into a length and hand back a
    /// number that is wrong by a whole dimension rather than obviously absent.
    /// Every non-matching accessor must refuse, on the set as well as on the value.
    #[test]
    fn a_quantity_is_unreachable_through_another_quantitys_accessor() {
        let mut set = PropertySet::new("Pset_Test");
        for value in every_variant() {
            set.set("subject", value.clone());
            let reads = [
                set.length("subject").is_some(),
                set.area("subject").is_some(),
                set.volume("subject").is_some(),
                set.number("subject").is_some(),
                set.count("subject").is_some(),
                set.boolean("subject").is_some(),
                set.text("subject").is_some(),
            ];
            assert_eq!(
                reads.iter().filter(|answered| **answered).count(),
                1,
                "{value:?} answered {reads:?}"
            );
            // Spelled out for the pair that actually loses a dimension.
            match value {
                PropertyValue::Area(_) => {
                    assert_eq!(set.length("subject"), None, "an area is not a length");
                    assert_eq!(set.volume("subject"), None, "nor a volume");
                }
                PropertyValue::Length(_) => {
                    assert_eq!(set.area("subject"), None, "a length is not an area");
                    assert_eq!(set.number("subject"), None, "nor a bare number");
                }
                PropertyValue::Number(_) => {
                    assert_eq!(set.length("subject"), None, "a ratio is not a length");
                }
                _ => {}
            }
        }
    }

    /// Each quantity type must be reachable only through its own accessor, or the
    /// dimension carried by the type is not actually load-bearing.
    #[test]
    fn each_variant_answers_only_its_own_accessor() {
        for value in every_variant() {
            let answered = [
                value.as_length().is_some(),
                value.as_area().is_some(),
                value.as_volume().is_some(),
                value.as_number().is_some(),
                value.as_count().is_some(),
                value.as_boolean().is_some(),
                value.as_text().is_some(),
            ]
            .into_iter()
            .filter(|answered| *answered)
            .count();
            assert_eq!(answered, 1, "{value:?} answered {answered} accessors");
        }
    }

    /// The dimension comes from the type, and the display conversion uses it. This
    /// is what stops an area being converted with a linear factor.
    #[test]
    fn a_quantity_displays_by_the_power_of_its_own_dimension() {
        let ft = Unit::Foot;
        let linear = 1.0 / 0.3048;

        let length = PropertyValue::length(1.0).expect("finite");
        let area = PropertyValue::area(1.0).expect("valid");
        let volume = PropertyValue::volume(1.0).expect("valid");

        assert_eq!(length.dimension(), Some(1));
        assert_eq!(area.dimension(), Some(2));
        assert_eq!(volume.dimension(), Some(3));

        assert!(close(
            length.display_magnitude(ft).expect("has one"),
            linear
        ));
        assert!(close(
            area.display_magnitude(ft).expect("has one"),
            linear * linear
        ));
        assert!(close(
            volume.display_magnitude(ft).expect("has one"),
            linear * linear * linear
        ));

        // The three must be pairwise different, which is the whole hazard: a
        // linear conversion of an area is wrong by a factor of 3.28 here.
        let shown = |v: &PropertyValue| v.display_magnitude(ft).expect("has one");
        assert!(shown(&length) < shown(&area) && shown(&area) < shown(&volume));
    }

    /// A dimensionless number is the same in every unit, and the non-magnitude
    /// variants have nothing to display at all — a count of 3 doors is 3 doors in
    /// feet.
    #[test]
    fn unit_independent_values_do_not_convert() {
        let number = PropertyValue::number(0.25).expect("finite");
        assert_eq!(number.dimension(), Some(0));
        for unit in Unit::ALL {
            assert_eq!(number.display_magnitude(unit), Some(0.25));
        }
        for value in [
            PropertyValue::count(3),
            PropertyValue::boolean(false),
            PropertyValue::text("x"),
        ] {
            assert_eq!(value.dimension(), None);
            assert_eq!(value.magnitude(), None);
            for unit in Unit::ALL {
                assert_eq!(value.display_magnitude(unit), None);
            }
        }
    }

    /// Storage is metres (**D8**), so a value must display in metres unchanged.
    #[test]
    fn display_in_metres_is_the_stored_magnitude() {
        for value in every_variant() {
            assert_eq!(value.display_magnitude(Unit::Metre), value.magnitude());
        }
    }

    /// Round-tripping a display magnitude back through the unit must recover the
    /// stored value, or editing a dimension in a non-metric unit would drift it.
    #[test]
    fn a_displayed_magnitude_converts_back_to_the_stored_one() {
        for value in every_variant() {
            let Some(dimension) = value.dimension() else {
                continue;
            };
            let stored = value.magnitude().expect("a dimension implies a magnitude");
            for unit in Unit::ALL {
                let shown = value.display_magnitude(unit).expect("has a magnitude");
                let back = unit.convert_to_metres(shown, dimension);
                assert!(close(back, stored), "{value:?} via {unit:?}: {back}");
            }
        }
    }

    /// Non-finite magnitudes are rejected at construction rather than stored and
    /// discovered later — a NaN area silently poisons every schedule that sums it.
    #[test]
    fn non_finite_magnitudes_are_rejected() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(PropertyValue::number(bad).is_none(), "{bad}");
            assert!(PropertyValue::length(bad).is_none(), "{bad}");
            assert!(PropertyValue::area(bad).is_none(), "{bad}");
            assert!(PropertyValue::volume(bad).is_none(), "{bad}");
        }
    }

    /// A negative area or volume is always a bug; a negative length is not. Signed
    /// areas exist in the kernel as a winding device, never as a property of a
    /// building element.
    #[test]
    fn negative_areas_and_volumes_are_rejected_but_lengths_are_not() {
        assert!(PropertyValue::area(-1e-9).is_none());
        assert!(PropertyValue::volume(-1e-9).is_none());
        assert!(
            PropertyValue::area(0.0).is_some(),
            "zero is degenerate, not wrong"
        );
        assert!(PropertyValue::volume(0.0).is_some());
        assert_eq!(
            PropertyValue::length(-0.25).and_then(|v| v.as_length()),
            Some(-0.25),
            "an offset is legitimately signed"
        );
        assert!(PropertyValue::number(-3.0).is_some());
    }

    /// Equal contents must iterate equally regardless of insertion order, because
    /// `Document` snapshots are compared and serialised. A `HashMap` would make two
    /// identical property sets differ.
    #[test]
    fn iteration_order_depends_only_on_the_contents() {
        let build = |keys: [&str; 3]| {
            let mut set = PropertySet::new("Pset_WallCommon");
            for (n, key) in keys.iter().enumerate() {
                set.set(*key, PropertyValue::count(n as i64));
            }
            set
        };
        let forwards = build(["IsExternal", "LoadBearing", "FireRating"]);
        let backwards = build(["FireRating", "LoadBearing", "IsExternal"]);

        let keys =
            |set: &PropertySet| -> Vec<String> { set.iter().map(|(k, _)| k.to_string()).collect() };
        assert_eq!(keys(&forwards), keys(&backwards));
        assert_eq!(
            keys(&forwards),
            ["FireRating", "IsExternal", "LoadBearing"],
            "key order, not insertion order"
        );
        // Values differ (the counts follow insertion order), so this is an
        // ordering claim, not an equality accident.
        assert_ne!(forwards, backwards);
        assert_eq!(forwards.len(), 3);
    }

    #[test]
    fn setting_a_key_twice_replaces_and_returns_the_previous_value() {
        let mut set = PropertySet::new("Pset_Test");
        assert!(set.is_empty());
        let first = PropertyValue::length(2.0).expect("finite");
        assert_eq!(set.set("height", first.clone()), None);
        assert_eq!(set.len(), 1);

        let second = PropertyValue::length(3.0).expect("finite");
        assert_eq!(set.set("height", second.clone()), Some(first));
        assert_eq!(set.len(), 1, "replacement, not accumulation");
        assert_eq!(set.get("height"), Some(&second));

        assert_eq!(set.remove("height"), Some(second));
        assert!(set.is_empty());
        assert_eq!(set.remove("height"), None);
    }

    #[test]
    fn an_absent_key_yields_nothing_from_any_accessor() {
        let set = PropertySet::new("Pset_Test");
        assert!(!set.contains("nope"));
        assert_eq!(set.get("nope"), None);
        assert_eq!(set.length("nope"), None);
        assert_eq!(set.area("nope"), None);
        assert_eq!(set.volume("nope"), None);
        assert_eq!(set.number("nope"), None);
        assert_eq!(set.count("nope"), None);
        assert_eq!(set.boolean("nope"), None);
        assert_eq!(set.text("nope"), None);
    }

    /// A clone must be independent, since property sets ride along in `Document`
    /// snapshots.
    #[test]
    fn a_clone_is_an_independent_snapshot() {
        let mut set = PropertySet::new("Pset_WallCommon");
        set.set("IsExternal", PropertyValue::boolean(true));
        let snapshot = set.clone();
        assert_eq!(set, snapshot);

        set.set("IsExternal", PropertyValue::boolean(false));
        set.rename("Pset_Other");
        assert_eq!(snapshot.boolean("IsExternal"), Some(true));
        assert_eq!(snapshot.name(), "Pset_WallCommon");
        assert_ne!(set, snapshot);
    }
}
