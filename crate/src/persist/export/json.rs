//! Enough JSON to write a glTF header, by hand. Task `F4`.
//!
//! glTF's JSON chunk is the one place in the export roster that needs a
//! structured text format, and P2 says the roster needs no dependency — so this
//! is that dependency, at 100 lines, and it is a **writer only**. Nothing here
//! parses JSON: an export has no reader (a mesh is not a B-rep), so the parsing
//! half would be code with one caller, its own tests, and no user.
//!
//! ## What a hand-written encoder gets wrong, and what stops it here
//!
//! - **Unescaped text.** An element named `12" pipe` or one carrying a Windows
//!   path in a property closes the string early and every byte after it is
//!   garbage the viewer reports as "invalid glTF" with no line number.
//!   [`Json::string`] escapes the two characters JSON reserves and every control
//!   character below `0x20`, which is the whole of what RFC 8259 requires;
//!   anything above it is passed through as UTF-8, which JSON allows and
//!   viewers expect.
//! - **A number that is not a JSON number.** JSON has no `NaN`, no `Infinity`
//!   and no `-0`-vs-`0` distinction to lose. A non-finite value would be written
//!   as the bare word `NaN` and refuse to parse, so [`Json::number`] writes
//!   `null` instead: a property whose value is unrepresentable is missing, not a
//!   file that will not open. Coordinates cannot reach this — the walk refuses a
//!   non-finite object before any writer sees it — so the only values that can
//!   are property values off a decoded document.
//! - **A missing or a doubled comma**, which is the failure mode of every
//!   append-as-you-go encoder. The separator is not the caller's to write: every
//!   method here starts by emitting one if the previous thing at this depth was
//!   a value, and `key` clears that state so `{"a":1}` does not become
//!   `{"a":,1}`. The caller's only duty is to close what it opens, and
//!   [`Json::finish`] asserts that in debug builds.
//!
//! Numbers are printed with `{:?}` rather than `{}`: Rust's `Debug` for floats
//! is the shortest decimal that round-trips, and its exponent form (`1e-7`) is a
//! legal JSON number, where `Display` would spell that out as `0.0000001`. The
//! difference matters for a glTF accessor's `min`/`max`, which a viewer compares
//! against the binary data it just read.

use std::fmt::Write as _;

/// An append-only JSON document under construction.
pub(super) struct Json {
    out: String,
    /// Whether a `,` is owed before the next thing written at this position.
    ///
    /// One flag is enough for arbitrary nesting because it is set by *values*
    /// and cleared by keys and by opening a container — the depth never needs to
    /// be remembered, only "did something already appear here".
    separate: bool,
    /// How many containers are open, so [`Json::finish`] can refuse an
    /// unbalanced document in debug builds.
    depth: usize,
}

impl Json {
    /// An empty document.
    pub(super) fn new() -> Self {
        Self {
            out: String::new(),
            separate: false,
            depth: 0,
        }
    }

    /// Start an object. Pair with [`Json::end_object`].
    pub(super) fn begin_object(&mut self) {
        self.separator();
        self.out.push('{');
        self.separate = false;
        self.depth += 1;
    }

    /// Close the object opened by [`Json::begin_object`].
    pub(super) fn end_object(&mut self) {
        self.out.push('}');
        self.separate = true;
        self.depth -= 1;
    }

    /// Start an array. Pair with [`Json::end_array`].
    pub(super) fn begin_array(&mut self) {
        self.separator();
        self.out.push('[');
        self.separate = false;
        self.depth += 1;
    }

    /// Close the array opened by [`Json::begin_array`].
    pub(super) fn end_array(&mut self) {
        self.out.push(']');
        self.separate = true;
        self.depth -= 1;
    }

    /// A member name. The next thing written becomes its value.
    pub(super) fn key(&mut self, key: &str) {
        self.separator();
        self.escaped(key);
        self.out.push(':');
        self.separate = false;
    }

    /// A string value.
    pub(super) fn string(&mut self, value: &str) {
        self.separator();
        self.escaped(value);
        self.separate = true;
    }

    /// An integer value.
    pub(super) fn integer(&mut self, value: usize) {
        self.separator();
        let _ = write!(self.out, "{value}");
        self.separate = true;
    }

    /// A number, or `null` when it is not one JSON can hold.
    pub(super) fn number(&mut self, value: f64) {
        self.separator();
        if value.is_finite() {
            let _ = write!(self.out, "{value:?}");
        } else {
            self.out.push_str("null");
        }
        self.separate = true;
    }

    /// A boolean value.
    pub(super) fn boolean(&mut self, value: bool) {
        self.separator();
        self.out.push_str(if value { "true" } else { "false" });
        self.separate = true;
    }

    /// An array of numbers, the shape glTF uses for every vector it carries.
    pub(super) fn numbers(&mut self, values: impl IntoIterator<Item = f64>) {
        self.begin_array();
        for value in values {
            self.number(value);
        }
        self.end_array();
    }

    /// The finished text.
    ///
    /// # Panics
    ///
    /// In debug builds, if a container was left open — a caller bug that would
    /// otherwise ship as a file no viewer can read.
    pub(super) fn finish(self) -> String {
        debug_assert_eq!(self.depth, 0, "a JSON container was left open");
        self.out
    }

    /// Emit the comma owed to whatever was written before.
    fn separator(&mut self) {
        if self.separate {
            self.out.push(',');
        }
    }

    /// Append `value` as a quoted, escaped JSON string.
    fn escaped(&mut self, value: &str) {
        self.out.push('"');
        for c in value.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                '\u{8}' => self.out.push_str("\\b"),
                '\u{c}' => self.out.push_str("\\f"),
                // The rest of the C0 range has no short form and must not be
                // passed through: a raw control character in a string is invalid
                // JSON, however tolerant the viewer.
                c if (c as u32) < 0x20 => {
                    let _ = write!(self.out, "\\u{:04x}", c as u32);
                }
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}

#[cfg(test)]
pub(super) mod read {
    //! A JSON **reader**, for tests only.
    //!
    //! The writer above has no production reader and should not grow one: an
    //! export is lossy and nothing re-opens one. A test is a different question.
    //! `gltf.rs` writes a header a viewer must parse, and the only assertion
    //! worth making about hand-written JSON is that it *parses* — every other
    //! check (the accessor offsets, the node tree, the `extras`) is downstream of
    //! that and reads better through a parsed value than through substring
    //! matching, which passes on a file with an unbalanced brace.
    //!
    //! Strict on purpose: it panics with a position on anything that is not
    //! JSON, so a writer bug fails a test rather than being absorbed by a
    //! tolerant reader. It does not implement surrogate pairs, because the writer
    //! never emits an escape above `\u001f`.

    use std::fmt::Write as _;

    /// A parsed JSON value, plus the absence a lookup can return.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Value {
        /// No such member. Distinct from `Null`, which is a value that is there.
        Missing,
        Null,
        Boolean(bool),
        Number(f64),
        Text(String),
        Array(Vec<Value>),
        /// Members in the order they were written, because that order is part of
        /// what determinism means for this writer.
        Object(Vec<(String, Value)>),
    }

    static MISSING: Value = Value::Missing;

    impl Value {
        /// Parse a whole JSON document, trailing whitespace and glTF's space
        /// padding included.
        ///
        /// # Panics
        ///
        /// On anything that is not JSON — that is the assertion.
        pub fn parse(text: &str) -> Self {
            let bytes = text.as_bytes();
            let mut at = 0;
            let value = parse_value(bytes, &mut at);
            skip_space(bytes, &mut at);
            assert_eq!(at, bytes.len(), "trailing bytes after the JSON document");
            value
        }

        /// The named member, or [`Value::Missing`].
        pub fn get(&self, key: &str) -> &Self {
            match self {
                Self::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map_or(&MISSING, |(_, value)| value),
                _ => &MISSING,
            }
        }

        /// The elements, panicking if this is not an array.
        pub fn array(&self) -> &[Self] {
            match self {
                Self::Array(values) => values,
                other => panic!("expected an array, found {other:?}"),
            }
        }

        /// The string, panicking if this is not one.
        pub fn text(&self) -> &str {
            match self {
                Self::Text(value) => value,
                other => panic!("expected a string, found {other:?}"),
            }
        }

        /// The number, panicking if this is not one.
        pub fn number(&self) -> f64 {
            match self {
                Self::Number(value) => *value,
                other => panic!("expected a number, found {other:?}"),
            }
        }

        /// The boolean, panicking if this is not one.
        pub fn boolean(&self) -> bool {
            match self {
                Self::Boolean(value) => *value,
                other => panic!("expected a boolean, found {other:?}"),
            }
        }

        /// An array of numbers as a `Vec`, the shape glTF uses for vectors.
        pub fn numbers(&self) -> Vec<f64> {
            self.array().iter().map(Self::number).collect()
        }
    }

    fn skip_space(bytes: &[u8], at: &mut usize) {
        while matches!(bytes.get(*at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            *at += 1;
        }
    }

    fn expect(bytes: &[u8], at: &mut usize, byte: u8) {
        assert_eq!(
            bytes.get(*at).copied(),
            Some(byte),
            "expected `{}` at byte {at}",
            byte as char
        );
        *at += 1;
    }

    fn parse_value(bytes: &[u8], at: &mut usize) -> Value {
        skip_space(bytes, at);
        match bytes.get(*at) {
            Some(b'{') => parse_object(bytes, at),
            Some(b'[') => parse_array(bytes, at),
            Some(b'"') => Value::Text(parse_string(bytes, at)),
            Some(b't') => {
                parse_word(bytes, at, "true");
                Value::Boolean(true)
            }
            Some(b'f') => {
                parse_word(bytes, at, "false");
                Value::Boolean(false)
            }
            Some(b'n') => {
                parse_word(bytes, at, "null");
                Value::Null
            }
            Some(_) => Value::Number(parse_number(bytes, at)),
            None => panic!("the document ended where a value was expected"),
        }
    }

    fn parse_word(bytes: &[u8], at: &mut usize, word: &str) {
        let end = *at + word.len();
        assert!(
            end <= bytes.len() && &bytes[*at..end] == word.as_bytes(),
            "expected `{word}` at byte {at}"
        );
        *at = end;
    }

    fn parse_object(bytes: &[u8], at: &mut usize) -> Value {
        expect(bytes, at, b'{');
        let mut members = Vec::new();
        skip_space(bytes, at);
        if bytes.get(*at) == Some(&b'}') {
            *at += 1;
            return Value::Object(members);
        }
        loop {
            skip_space(bytes, at);
            let key = parse_string(bytes, at);
            skip_space(bytes, at);
            expect(bytes, at, b':');
            members.push((key, parse_value(bytes, at)));
            skip_space(bytes, at);
            match bytes.get(*at) {
                Some(b',') => *at += 1,
                Some(b'}') => {
                    *at += 1;
                    return Value::Object(members);
                }
                other => panic!("expected `,` or `}}` at byte {at}, found {other:?}"),
            }
        }
    }

    fn parse_array(bytes: &[u8], at: &mut usize) -> Value {
        expect(bytes, at, b'[');
        let mut values = Vec::new();
        skip_space(bytes, at);
        if bytes.get(*at) == Some(&b']') {
            *at += 1;
            return Value::Array(values);
        }
        loop {
            values.push(parse_value(bytes, at));
            skip_space(bytes, at);
            match bytes.get(*at) {
                Some(b',') => *at += 1,
                Some(b']') => {
                    *at += 1;
                    return Value::Array(values);
                }
                other => panic!("expected `,` or `]` at byte {at}, found {other:?}"),
            }
        }
    }

    fn parse_string(bytes: &[u8], at: &mut usize) -> String {
        expect(bytes, at, b'"');
        let mut out = String::new();
        loop {
            let byte = *bytes.get(*at).expect("an unterminated string");
            *at += 1;
            match byte {
                b'"' => return out,
                b'\\' => {
                    let escape = *bytes.get(*at).expect("a trailing backslash");
                    *at += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(&bytes[*at..*at + 4]).expect("hex");
                            *at += 4;
                            let code = u32::from_str_radix(hex, 16).expect("four hex digits");
                            out.push(char::from_u32(code).expect("not a surrogate"));
                        }
                        other => panic!("unknown escape `\\{}`", other as char),
                    }
                }
                byte => {
                    assert!(byte >= 0x20, "a raw control character in a string");
                    // Multi-byte UTF-8 passes through a byte at a time; the
                    // continuation bytes are all above 0x7f and none of them can
                    // be a quote or a backslash, so scanning bytes is safe.
                    let start = *at - 1;
                    let len = utf8_len(byte);
                    *at = start + len;
                    let text = std::str::from_utf8(&bytes[start..*at]).expect("valid UTF-8");
                    out.push_str(text);
                }
            }
        }
    }

    const fn utf8_len(lead: u8) -> usize {
        match lead {
            0x00..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            _ => 4,
        }
    }

    fn parse_number(bytes: &[u8], at: &mut usize) -> f64 {
        let start = *at;
        while matches!(
            bytes.get(*at),
            Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        ) {
            *at += 1;
        }
        let text = std::str::from_utf8(&bytes[start..*at]).expect("ASCII");
        let mut message = String::new();
        let _ = write!(message, "`{text}` at byte {start} is not a number");
        text.parse().expect(&message)
    }
}

#[cfg(test)]
mod tests {
    use super::read::Value;
    use super::*;

    /// Nesting, separators and the whole value vocabulary in one document —
    /// asserted as text, because the point is the exact bytes a viewer parses
    /// and re-reading them through this same writer would prove nothing.
    #[test]
    fn a_nested_document_is_written_with_the_commas_in_the_right_places() {
        let mut json = Json::new();
        json.begin_object();
        json.key("asset");
        json.begin_object();
        json.key("version");
        json.string("2.0");
        json.end_object();
        json.key("nodes");
        json.begin_array();
        json.begin_object();
        json.key("mesh");
        json.integer(0);
        json.key("translation");
        json.numbers([1.5, 0.0, -2.0]);
        json.end_object();
        json.begin_object();
        json.end_object();
        json.end_array();
        json.key("flag");
        json.boolean(true);
        json.end_object();

        assert_eq!(
            json.finish(),
            r#"{"asset":{"version":"2.0"},"nodes":[{"mesh":0,"translation":[1.5,0.0,-2.0]},{}],"flag":true}"#
        );
    }

    /// The escape table, including the C0 characters with no short form. An
    /// element name is whatever the user typed, so this is reachable from the
    /// keyboard rather than only from a corrupt file.
    #[test]
    fn every_character_json_reserves_is_escaped() {
        let mut json = Json::new();
        json.string("q\"b\\s/n\nr\rt\tb\u{8}f\u{c}u\u{1}\u{1f}ok Ö 壁");
        assert_eq!(
            json.finish(),
            "\"q\\\"b\\\\s/n\\nr\\rt\\tb\\bf\\fu\\u0001\\u001fok Ö 壁\""
        );
    }

    /// JSON has no `NaN` and no `Infinity`. Writing one produces a file that
    /// does not parse at all, so an unrepresentable number becomes an absent one.
    #[test]
    fn a_number_json_cannot_hold_becomes_null() {
        let mut json = Json::new();
        json.numbers([f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0, 1.0e-7]);
        assert_eq!(json.finish(), "[null,null,null,-0.0,1e-7]");
    }

    /// The pairing that matters: what the writer emits parses, and parses back
    /// to what went in. A text assertion alone cannot say that — `{"a":,1}` is a
    /// string somebody could have written on purpose — and the reader is strict,
    /// so this is where an escape or a separator bug is caught.
    #[test]
    fn what_the_writer_produces_parses_back_to_what_went_in() {
        let awkward = "a \"quoted\" \\ path\nand a tab\there";
        let mut json = Json::new();
        json.begin_object();
        json.key(awkward);
        json.begin_array();
        json.string(awkward);
        json.number(1.0e-7);
        json.number(-0.0);
        json.boolean(false);
        json.begin_object();
        json.end_object();
        json.end_array();
        json.key("empty");
        json.begin_array();
        json.end_array();
        json.end_object();
        let text = json.finish();

        let value = Value::parse(&text);
        let items = value.get(awkward).array();
        assert_eq!(items[0].text(), awkward);
        assert_eq!(items[1].number(), 1.0e-7);
        assert_eq!(items[2].number(), 0.0);
        assert!(!items[3].boolean());
        assert_eq!(items[4], Value::Object(Vec::new()));
        assert_eq!(value.get("empty").array().len(), 0);
        assert_eq!(*value.get("nothing here"), Value::Missing);

        // Trailing space padding is what glTF's JSON chunk carries.
        assert_eq!(Value::parse(&format!("{text}   ")), value);
    }
}
