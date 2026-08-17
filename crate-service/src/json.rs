//! Ninety lines of JSON writer, so the response body needs no dependency.
//!
//! **Why not serde.** D22 makes fetching a package the one action in this repo
//! that runs somebody else's code on the user's machine, and P2 already decided
//! `persist` writes its own bytes for the same reason. What this module has to
//! emit is four value kinds — object, array, string, unsigned integer — over
//! text this service does not control. That is a page of code with one sharp
//! edge (escaping), and the edge is testable to exhaustion.
//!
//! **No floats, on purpose.** Every measured quantity in a report — a defect's
//! distance, a shell's volume — is already inside a sentence written by the
//! kernel's own `Display`. Nothing here has to decide what `NaN`, `inf` or
//! `1e-7` look like in a format that cannot spell the first two, and the writer
//! has no way to emit a number it cannot round-trip.
//!
//! **Milliunits are the one stated exception, and they are still integers**
//! (`TOOL-286`). A report now carries measured quantities as *values* — a wall's
//! net side area, a group's summed volume — and those are `f64` in the kernel.
//! They do not become floats here: [`milliunits`] multiplies by a thousand and
//! rounds to an `i64`, so what reaches the wire is an integer count of
//! thousandths of the unit the quantity names beside it, and the paragraph above
//! stays literally true — there is no float member on [`Object`], and a value
//! the scale cannot carry is `None` rather than a rounded lie.
//!
//! The unit travels with the number for the same reason IFC's quantity arm
//! leaves its unit attribute unset (`crate/src/persist/export/ifc.rs#fn quantity`):
//! a measure whose unit is implied by context is one a consumer can
//! misinterpret without noticing. There the context is the project's unit
//! assignment; here it is a named field beside the integer, because a report is
//! read by a program that has no project in hand.
//!
//! **The strings are hostile.** A DXF layer name reaches a report verbatim, and
//! it came off an upload: `escape` is the boundary between somebody else's bytes
//! and a caller's parser, and [`tests::well_formed`] is what says so in a way
//! that fails when it stops being true.

/// A JSON object under construction.
///
/// Keys are written in call order and never sorted: a report's field order is
/// its own, and re-ordering it to look tidy would change the bytes for no
/// reader's benefit.
pub(crate) struct Object {
    out: String,
    empty: bool,
}

impl Object {
    /// An empty object.
    pub(crate) fn new() -> Self {
        Self {
            out: String::from("{"),
            empty: true,
        }
    }

    /// A string member, escaped.
    pub(crate) fn string(&mut self, key: &str, value: &str) {
        self.key(key);
        self.out.push_str(&string(value));
    }

    /// An unsigned integer member.
    pub(crate) fn integer(&mut self, key: &str, value: u64) {
        self.key(key);
        self.out.push_str(&value.to_string());
    }

    /// A signed integer member.
    ///
    /// [`Object::integer`] covers every *count* a report holds — nothing is
    /// counted a negative number of times. This one exists for the measures
    /// [`milliunits`] produces, which are signed because the quantities under
    /// them are: `PropertyValue::length` allows a negative metre on purpose (an
    /// offset, an eccentricity, a level difference), and a georeferenced origin
    /// sits west or south of its projection's own as often as not.
    pub(crate) fn signed(&mut self, key: &str, value: i64) {
        self.key(key);
        self.out.push_str(&value.to_string());
    }

    /// A member holding an already-rendered value — an object, an array, or
    /// `null`. The caller owns its well-formedness; every caller in this crate
    /// builds it here.
    pub(crate) fn value(&mut self, key: &str, value: &str) {
        self.key(key);
        self.out.push_str(value);
    }

    /// A `null` member. Present-and-null rather than absent, so a client reads
    /// the same keys from every response and a missing key stays a bug.
    pub(crate) fn null(&mut self, key: &str) {
        self.value(key, "null");
    }

    /// Close the object.
    pub(crate) fn finish(mut self) -> String {
        self.out.push('}');
        self.out
    }

    /// Write the separator and the key.
    fn key(&mut self, key: &str) {
        if !self.empty {
            self.out.push(',');
        }
        self.empty = false;
        self.out.push_str(&string(key));
        self.out.push(':');
    }
}

/// `value` as a quoted, escaped JSON string.
///
/// RFC 8259 §7: the quote, the backslash and every code point below `U+0020`
/// must be escaped, and nothing else has to be. So nothing else is — `/` is left
/// alone (escaping it is a legend about HTML), and non-ASCII text passes through
/// as the UTF-8 it already is, because a German layer name is not an encoding
/// problem.
pub(crate) fn string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                // The general escape, for the control characters with no short
                // form. Four hex digits exactly: `\u1` is not JSON.
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `value` as an integer count of thousandths — the only way a measured `f64`
/// crosses into a report (`TOOL-286`).
///
/// **The scale is a thousandth of the quantity's own unit, not a millimetre.** A
/// length in metres becomes millimetres, an area in m² becomes thousandths of a
/// square metre, a volume in m³ becomes litres. One rule for every measure, so a
/// consumer divides by a thousand once and reads the named unit for what it then
/// holds — as against a per-dimension scale, which is three rules a client gets
/// two of right.
///
/// Rounding is [`f64::round`]'s, half away from zero, so a quantity is reported
/// to the *nearest* thousandth rather than truncated towards zero: a 1.4995 m²
/// area reads 1500, not 1499.
///
/// `None` unless the result is exactly an `i64`. A non-finite value has no
/// integer form at all, and one past the range would saturate on the cast into a
/// number that is not the measurement — an absence a caller renders as `null` is
/// the honest answer to both, and the same absence the quantities engine itself
/// returns for a solid it cannot measure.
pub(crate) fn milliunits(value: f64) -> Option<i64> {
    if !value.is_finite() {
        return None;
    }
    let scaled = (value * 1000.0).round();
    // `i64::MAX as f64` rounds UP to 2^63, so a comparison against it would
    // admit the one value the cast then saturates. 2^63 is exact in `f64`, and
    // the interval is half-open at the top and closed at the bottom for exactly
    // the same reason `i64` is: `-2^63` is a value, `2^63` is not.
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if !(-LIMIT..LIMIT).contains(&scaled) {
        return None;
    }
    Some(scaled as i64)
}

/// Already-rendered values as a JSON array.
pub(crate) fn array<I: IntoIterator<Item = String>>(items: I) -> String {
    let mut out = String::from("[");
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&item);
    }
    out.push(']');
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Whether `text` is one well-formed JSON value and nothing after it.
    ///
    /// A reader written to check a writer, which is worth having only because it
    /// shares no code with it: this one walks the bytes and knows the grammar,
    /// where the writer knows the report. Other modules' tests call it on real
    /// reports — that is why it is `pub(crate)`.
    ///
    /// It is deliberately strict about the one thing that matters here: inside a
    /// string, a raw control character or a `\u` escape that is not four hex
    /// digits is a *failure*, not something to be lenient about.
    pub(crate) fn well_formed(text: &str) -> bool {
        let mut chars = text.chars().peekable();
        let ok = value(&mut chars);
        skip_space(&mut chars);
        ok && chars.next().is_none()
    }

    /// Whether `text` holds no floating-point number anywhere outside a string.
    ///
    /// The companion property to [`well_formed`], and the one the milliunit
    /// encoding exists to keep true (`TOOL-286`): this writer has no float
    /// member, so *every* body it produces must be free of one, and a report
    /// that grew a measured quantity is exactly where that would stop being so.
    /// `pub(crate)` for [`well_formed`]'s reason — `report.rs` asserts it over
    /// real reports, which is where the encoding could actually break.
    ///
    /// A decimal point outside a string fails, and so does an exponent
    /// **immediately after a digit** — the narrower rule, because `true` and
    /// `false` carry an `e` of their own and a rule that rejected every `e`
    /// would reject them. `NaN` and `Infinity` need no arm: they are bare words
    /// no JSON grammar admits, and [`well_formed`]'s literal check already
    /// refuses them.
    pub(crate) fn float_free(text: &str) -> bool {
        let mut in_string = false;
        let mut escaped = false;
        let mut prev_digit = false;
        for c in text.chars() {
            if in_string {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '"' => in_string = false,
                    _ => {}
                }
                continue;
            }
            match c {
                '.' => return false,
                'e' | 'E' if prev_digit => return false,
                '"' => {
                    in_string = true;
                    prev_digit = false;
                }
                c => prev_digit = c.is_ascii_digit(),
            }
        }
        true
    }

    type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

    fn skip_space(chars: &mut Chars<'_>) {
        while chars.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            chars.next();
        }
    }

    fn value(chars: &mut Chars<'_>) -> bool {
        skip_space(chars);
        match chars.peek() {
            Some('{') => object(chars),
            Some('[') => array_value(chars),
            Some('"') => string_value(chars),
            Some(c) if c.is_ascii_digit() || *c == '-' => number(chars),
            Some(_) => literal(chars),
            None => false,
        }
    }

    fn object(chars: &mut Chars<'_>) -> bool {
        if chars.next() != Some('{') {
            return false;
        }
        skip_space(chars);
        if chars.peek() == Some(&'}') {
            chars.next();
            return true;
        }
        loop {
            skip_space(chars);
            if !string_value(chars) {
                return false;
            }
            skip_space(chars);
            if chars.next() != Some(':') {
                return false;
            }
            if !value(chars) {
                return false;
            }
            skip_space(chars);
            match chars.next() {
                Some(',') => continue,
                Some('}') => return true,
                _ => return false,
            }
        }
    }

    fn array_value(chars: &mut Chars<'_>) -> bool {
        if chars.next() != Some('[') {
            return false;
        }
        skip_space(chars);
        if chars.peek() == Some(&']') {
            chars.next();
            return true;
        }
        loop {
            if !value(chars) {
                return false;
            }
            skip_space(chars);
            match chars.next() {
                Some(',') => continue,
                Some(']') => return true,
                _ => return false,
            }
        }
    }

    fn string_value(chars: &mut Chars<'_>) -> bool {
        if chars.next() != Some('"') {
            return false;
        }
        loop {
            match chars.next() {
                None => return false,
                Some('"') => return true,
                Some('\\') => match chars.next() {
                    Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => {}
                    Some('u') => {
                        for _ in 0..4 {
                            if !chars.next().is_some_and(|c| c.is_ascii_hexdigit()) {
                                return false;
                            }
                        }
                    }
                    _ => return false,
                },
                // The whole point of the escaper: a raw control character inside
                // a string is not JSON, however it got there.
                Some(c) if (c as u32) < 0x20 => return false,
                Some(_) => {}
            }
        }
    }

    fn number(chars: &mut Chars<'_>) -> bool {
        let mut digits = 0;
        if chars.peek() == Some(&'-') {
            chars.next();
        }
        while chars
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == 'e' || *c == 'E')
        {
            digits += 1;
            chars.next();
        }
        digits > 0
    }

    fn literal(chars: &mut Chars<'_>) -> bool {
        let mut word = String::new();
        while chars.peek().is_some_and(char::is_ascii_alphabetic) {
            word.push(chars.next().unwrap_or_default());
        }
        matches!(word.as_str(), "true" | "false" | "null")
    }

    /// Every code point below `U+0020` leaves as an escape, and the reader
    /// agrees. Exhaustive over the range that has to be escaped, because "we
    /// handled the common ones" is exactly the bug this class of writer ships
    /// with.
    #[test]
    fn every_control_character_is_escaped() {
        for code in 0u32..0x20 {
            let c = char::from_u32(code).expect("a C0 control is a character");
            let text = string(&format!("before{c}after"));
            assert!(
                !text.chars().any(|c| (c as u32) < 0x20),
                "U+{code:04X} survived raw: {text:?}"
            );
            assert!(well_formed(&text), "U+{code:04X} produced {text:?}");
        }
    }

    /// The two characters that would end or extend the string early, and the
    /// short forms, spelled exactly as RFC 8259 does.
    #[test]
    fn quotes_and_backslashes_cannot_escape_the_string() {
        assert_eq!(string(r#"a"b"#), r#""a\"b""#);
        assert_eq!(string(r"a\b"), r#""a\\b""#);
        assert_eq!(string("a\nb\tc\rd"), r#""a\nb\tc\rd""#);
        assert_eq!(string("\u{8}\u{c}"), r#""\b\f""#);
        // A string that is nothing but an attempted break-out.
        assert!(well_formed(&string(r#""}]:,\"#)));
        // ...and `/` is left alone: escaping it is a legend, not a rule.
        assert_eq!(string("a/b"), r#""a/b""#);
    }

    /// Text this service did not write passes through as the UTF-8 it is.
    #[test]
    fn non_ascii_text_is_not_mangled() {
        for text in ["Wände Süd", "фундамент", "地下一階", "🏛"] {
            let written = string(text);
            assert!(written.contains(text), "{text} was rewritten: {written}");
            assert!(well_formed(&written));
        }
    }

    /// Objects and arrays nest, separate and close — including the empty ones,
    /// which is where a hand-written comma lands wrong.
    #[test]
    fn objects_and_arrays_are_built_well_formed() {
        assert!(well_formed(&Object::new().finish()));
        assert!(well_formed(&array(Vec::new())));

        let mut inner = Object::new();
        inner.string("subject", "solid 1v0");
        inner.integer("count", 42);
        let inner = inner.finish();

        let mut outer = Object::new();
        outer.string("outcome", "findings");
        outer.null("refusal");
        outer.value("findings", &array([inner.clone(), inner]));
        outer.integer("total", 2);
        let text = outer.finish();

        assert!(well_formed(&text), "{text}");
        assert!(text.starts_with(r#"{"outcome":"findings","refusal":null,"#));
        assert!(text.ends_with(r#""total":2}"#));
    }

    /// A measured `f64` becomes an integer count of thousandths, or nothing at
    /// all. The rounding is to the nearest thousandth in both directions, and
    /// every value with no exact `i64` form is refused rather than clamped —
    /// which is the difference between a report that omits a number and one that
    /// states a wrong one.
    #[test]
    fn a_measured_float_crosses_as_an_integer_count_of_thousandths() {
        assert_eq!(milliunits(0.0), Some(0));
        assert_eq!(milliunits(1.0), Some(1000));
        assert_eq!(milliunits(-2.5), Some(-2500));
        // Half away from zero, symmetrically: neither side truncates.
        assert_eq!(milliunits(0.0015), Some(2));
        assert_eq!(milliunits(-0.0015), Some(-2));
        // ...and a thousandth is the resolution, not a rounding of one.
        assert_eq!(milliunits(12.345_6), Some(12_346));
        assert_eq!(milliunits(0.000_4), Some(0));
        for refused in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e300,
            -1e300,
            // Exactly the bound the cast would saturate at.
            9_223_372_036_854_775_808.0,
        ] {
            assert_eq!(milliunits(refused), None, "{refused} produced a number");
        }
    }

    /// A signed member is written as an integer and nothing else: no plus sign,
    /// no decimal point, no exponent — and the reader agrees it is JSON.
    #[test]
    fn a_signed_member_is_an_integer_on_the_wire() {
        let mut object = Object::new();
        object.signed("milliunits", -12_345);
        object.signed("zero", 0);
        object.integer("count", 3);
        let text = object.finish();
        assert_eq!(text, r#"{"milliunits":-12345,"zero":0,"count":3}"#);
        assert!(well_formed(&text));
        assert!(float_free(&text));
    }

    /// The float detector is strict where it must be and blind where it must be:
    /// a point or an exponent in a *number* fails, the same characters inside a
    /// string do not, and the two literals that carry an `e` still pass.
    #[test]
    fn the_float_detector_catches_a_float_and_nothing_else() {
        for floated in [
            r#"{"a":1.5}"#,
            r#"{"a":1e5}"#,
            r#"{"a":-2.0E-7}"#,
            r#"{"a":[0,1.0]}"#,
        ] {
            assert!(!float_free(floated), "accepted {floated}");
        }
        for integral in [
            r#"{"a":-12345,"b":false,"c":true,"d":null}"#,
            // A layer name and an escaped quote are not numbers.
            r#"{"subject":"floor 1.5e3 \"north\"","milliunits":-1}"#,
            &string("1.5e3"),
        ] {
            assert!(float_free(integral), "rejected {integral}");
        }
    }

    /// The reader is strict, or the tests above prove nothing. Each of these is
    /// a way the writer could break, and each must be rejected.
    #[test]
    fn the_reader_rejects_what_a_broken_writer_would_emit() {
        for broken in [
            "",
            "{",
            "}",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\":1,}",
            "[1,]",
            "[1 2]",
            "\"unterminated",
            "\"a\\q\"",
            "\"a\\u12\"",
            "\"raw\ttab\"",
            "{\"a\":1}trailing",
            "nul",
        ] {
            assert!(!well_formed(broken), "accepted {broken:?}");
        }
        for good in ["null", "true", "-12", "[]", "{}", "[{\"a\":[null,false]}]"] {
            assert!(well_formed(good), "rejected {good:?}");
        }
    }
}
