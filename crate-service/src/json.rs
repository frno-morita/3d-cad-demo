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
