//! A STEP Part 21 ("SPF") physical-file writer that knows **no schema at all**.
//!
//! ISO 10303-21 is the exchange encoding under IFC (`.ifc`), and equally under
//! STEP AP242 (`.stp`) — one line-oriented text format, two vocabularies. This
//! module is the encoding half alone: instance numbering, attribute rendering,
//! string escaping, real formatting, the header/footer frame. Everything that
//! *means* something — which entities exist, which attributes they take, in
//! what order — lives in the schema layer above (`ifc.rs` today). That split is
//! the **D12** room PERSISTENCE.md §6.4 names in writing: "STEP AP242 later is
//! the same Part 21 encoding with a different schema", so the AP242 writer
//! arrives as a second consumer of this file, not a fork of the IFC one.
//!
//! Three encoding rules carry all of the correctness weight, and each is a
//! test below:
//!
//! - **Reals always carry a decimal point.** Part 21's `REAL` token requires
//!   one (`1.`, `1.0E300`), and Rust's shortest-round-trip formatter does not
//!   promise one (`1e300`). [`Spf::real`]'s output parses back to the exact
//!   input `f64`, which is what lets the IFC layer promise byte-exact
//!   coordinates and lets a reader recover them bit-for-bit.
//! - **Strings escape by code point, not by byte.** `''` for an apostrophe,
//!   `\\` for a backslash, printable ASCII verbatim, and everything else as
//!   `\X2\…\X0\` (or `\X4\` beyond the BMP) — ISO 10646 code points in
//!   uppercase hex, consecutive characters folded into one directive. A name
//!   like `Wand mit Öffnung` survives, and a control character cannot end a
//!   statement early because it is never written raw.
//! - **Output is a pure function of the calls made.** No clock, no locale, no
//!   hash-ordered iteration: two identical build sequences render identical
//!   bytes, which is the §9 determinism requirement and the property the
//!   GlobalId-stability test upstairs leans on.
//!
//! The builder renders each instance eagerly and hands out [`SpfId`]s in
//! emission order, so every reference in the finished file points backwards.
//! Part 21 permits forward references; not needing them is one less thing a
//! hostile-input reader written later has to be tested against.

use std::fmt::Write as _;

/// A STEP instance name: the `12` of `#12`.
///
/// Minted only by [`Spf::instance`], so holding one is proof the instance is
/// already in the file — the type is what makes dangling references
/// unrepresentable in the schema layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpfId(u32);

/// One attribute value, as Part 21 spells it.
///
/// The vocabulary is the format's, not any schema's: a schema layer says
/// *which* of these to put *where*; this type only knows how each one is
/// written. `Typed` exists for EXPRESS select types — `IFCLENGTHMEASURE(3.5)`
/// — where the target type must be named inline for the reader to know which
/// select branch it is looking at.
#[derive(Clone, Debug)]
pub(super) enum Value {
    /// `$` — an attribute deliberately left unset.
    Unset,
    /// `*` — an attribute the schema derives; written in its position anyway.
    Derived,
    /// `#n` — a reference to an instance already in the file.
    Id(SpfId),
    /// A Part 21 `INTEGER`.
    Int(i64),
    /// A Part 21 `REAL`, formatted to round-trip exactly.
    Real(f64),
    /// A quoted, escaped string.
    Text(String),
    /// `.WORD.` — an EXPRESS enumeration value, passed without the dots.
    Enumeration(&'static str),
    /// `.T.` / `.F.` — an EXPRESS `BOOLEAN`.
    Boolean(bool),
    /// `(a,b,c)` — a `LIST` or `SET`, possibly of further lists.
    List(Vec<Value>),
    /// `NAME(value)` — a value cast to a named defined type (select branches).
    Typed(&'static str, Box<Value>),
}

impl Value {
    /// A `Text` from anything string-like, escaping deferred to render time.
    pub(super) fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }
}

/// The builder: header fields fixed at construction, instances appended in
/// order, one [`Spf::finish`] at the end.
pub(super) struct Spf {
    /// The `FILE_DESCRIPTION` description entry, e.g. an MVD marker.
    description: String,
    /// The `FILE_SCHEMA` schema name, e.g. `IFC4`.
    schema: String,
    /// Rendered `#n=…;` lines, in emission order.
    data: Vec<String>,
    /// The next instance number; `#0` is not a legal instance name.
    next: u32,
}

impl Spf {
    /// A new physical file whose header carries `description` and `schema`.
    ///
    /// The header's name, timestamp, author, organisation and authorisation
    /// fields are written **empty**, deliberately: this writer runs where no
    /// clock and no user identity exist (the same boundary rule
    /// `persist::head` states for [`Head`](crate::persist::Head) minting), and
    /// §9 requires byte-for-byte determinism wherever the format allows it. A
    /// caller that wants a stamped file gains a parameter then — additive —
    /// rather than this layer inventing a time.
    pub(super) fn new(description: &str, schema: &str) -> Self {
        Self {
            description: description.to_string(),
            schema: schema.to_string(),
            data: Vec::new(),
            next: 1,
        }
    }

    /// Append `NAME(attributes…)` as the next instance; returns its `#n`.
    pub(super) fn instance(&mut self, entity: &str, attributes: Vec<Value>) -> SpfId {
        let id = SpfId(self.next);
        self.next += 1;
        let mut line = format!("#{}={entity}(", id.0);
        render_list(&mut line, &attributes);
        line.push_str(");");
        self.data.push(line);
        id
    }

    /// The whole file: header, every instance in emission order, footer.
    pub(super) fn finish(self) -> String {
        let mut out = String::new();
        out.push_str("ISO-10303-21;\nHEADER;\n");
        let _ = writeln!(
            out,
            "FILE_DESCRIPTION(({}),'2;1');",
            quote(&self.description)
        );
        out.push_str("FILE_NAME('','',(''),(''),'Aurora','Aurora','');\n");
        let _ = writeln!(out, "FILE_SCHEMA(({}));", quote(&self.schema));
        out.push_str("ENDSEC;\nDATA;\n");
        for line in &self.data {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        out
    }

    /// Format one `REAL` so that it parses back to exactly the input.
    ///
    /// Rust's `{:?}` is the shortest representation that round-trips, but Part
    /// 21 additionally requires the decimal point (`REAL = [sign] digits "."
    /// [digits] ["E" [sign] digits]`), and Rust writes neither the point in
    /// `1e300` nor an uppercase `E`. Both fixes are textual, so the round-trip
    /// guarantee survives them untouched.
    ///
    /// Callers keep non-finite values out — every `f64` this crate exports is
    /// validated at construction (tolerances, levels, map conversions,
    /// property values) or checked per element (vertex coordinates), and a
    /// `NaN` here would write a token no reader accepts.
    pub(super) fn real(value: f64) -> String {
        debug_assert!(value.is_finite(), "a non-finite real reached the writer");
        let mut text = format!("{value:?}");
        if let Some(e) = text.find(['e', 'E']) {
            if !text[..e].contains('.') {
                text.replace_range(e..=e, ".0E");
            } else {
                let upper = text[e..=e].to_ascii_uppercase();
                text.replace_range(e..=e, &upper);
            }
        } else if !text.contains('.') {
            text.push('.');
        }
        text
    }
}

/// Render a comma-separated attribute list into `out` (no surrounding parens).
fn render_list(out: &mut String, values: &[Value]) {
    for (i, value) in values.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        render(out, value);
    }
}

/// Render one [`Value`].
fn render(out: &mut String, value: &Value) {
    match value {
        Value::Unset => out.push('$'),
        Value::Derived => out.push('*'),
        Value::Id(id) => {
            let _ = write!(out, "#{}", id.0);
        }
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Real(r) => out.push_str(&Spf::real(*r)),
        Value::Text(t) => out.push_str(&quote(t)),
        Value::Enumeration(word) => {
            let _ = write!(out, ".{word}.");
        }
        Value::Boolean(b) => out.push_str(if *b { ".T." } else { ".F." }),
        Value::List(items) => {
            out.push('(');
            render_list(out, items);
            out.push(')');
        }
        Value::Typed(name, inner) => {
            out.push_str(name);
            out.push('(');
            render(out, inner);
            out.push(')');
        }
    }
}

/// Quote and escape one string, code point by code point.
///
/// Printable ASCII is written as itself (apostrophe doubled, backslash
/// doubled); every other code point — controls included, so no character can
/// terminate the record early — is written as an ISO 10646 directive:
/// `\X2\XXXX…\X0\` for the BMP, `\X4\XXXXXXXX…\X0\` beyond it, uppercase hex,
/// with consecutive code points of the same width folded into one directive.
fn quote(text: &str) -> String {
    /// Which escape regime a character falls in, so runs can be folded.
    #[derive(PartialEq)]
    enum Mode {
        Ascii,
        Bmp,
        Full,
    }

    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    let mut mode = Mode::Ascii;
    for c in text.chars() {
        let next = match c {
            ' '..='~' => Mode::Ascii,
            _ if (c as u32) <= 0xFFFF => Mode::Bmp,
            _ => Mode::Full,
        };
        if next != mode && mode != Mode::Ascii {
            out.push_str("\\X0\\");
        }
        match next {
            Mode::Ascii => match c {
                '\'' => out.push_str("''"),
                '\\' => out.push_str("\\\\"),
                _ => out.push(c),
            },
            Mode::Bmp => {
                if mode != Mode::Bmp {
                    out.push_str("\\X2\\");
                }
                let _ = write!(out, "{:04X}", c as u32);
            }
            Mode::Full => {
                if mode != Mode::Full {
                    out.push_str("\\X4\\");
                }
                let _ = write!(out, "{:08X}", c as u32);
            }
        }
        mode = next;
    }
    if mode != Mode::Ascii {
        out.push_str("\\X0\\");
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one property everything upstairs stakes on [`Spf::real`]: whatever
    /// the spelling, parsing it back recovers the exact bits that went in.
    #[test]
    fn a_real_round_trips_exactly_through_its_text() {
        let cases = [
            0.0,
            -0.0,
            1.0,
            -1.5,
            0.1,
            1.0e-7,
            3.5e-323,
            1.0e300,
            -2.2250738585072014e-308,
            12_345.678_9,
            f64::MAX,
            f64::MIN_POSITIVE,
            std::f64::consts::PI,
            6_179_876.543,
        ];
        for value in cases {
            let text = Spf::real(value);
            let back: f64 = text.parse().expect(&text);
            assert!(
                back == value && back.is_sign_positive() == value.is_sign_positive(),
                "{value:?} -> {text} -> {back:?}"
            );
        }
    }

    /// Part 21's `REAL` token requires the decimal point and an uppercase `E`;
    /// Rust's shortest form provides neither for `1e300`.
    #[test]
    fn a_real_always_carries_a_decimal_point() {
        for (value, expected) in [
            (1.0, "1.0"),
            (1.0e300, "1.0E300"),
            (-1.5e-9, "-1.5E-9"),
            (0.5, "0.5"),
            (-0.0, "-0.0"),
        ] {
            assert_eq!(Spf::real(value), expected);
        }
    }

    /// The escaping table, one row per regime: doubled quote, doubled
    /// backslash, BMP directive, astral directive, control character — and
    /// runs folded so `Öff` costs one directive, not three.
    #[test]
    fn strings_escape_by_code_point() {
        let cases = [
            ("plain", "'plain'"),
            ("it's", "'it''s'"),
            ("a\\b", "'a\\\\b'"),
            ("Öl", "'\\X2\\00D6\\X0\\l'"),
            ("Wand mit Öffnung", "'Wand mit \\X2\\00D6\\X0\\ffnung'"),
            ("äö", "'\\X2\\00E400F6\\X0\\'"),
            ("a\nb", "'a\\X2\\000A\\X0\\b'"),
            ("\u{1F600}", "'\\X4\\0001F600\\X0\\'"),
            ("", "''"),
        ];
        for (given, expected) in cases {
            assert_eq!(quote(given), expected, "for {given:?}");
        }
    }

    /// The whole frame: sections in order, instances numbered from `#1` in
    /// emission order, references rendered as `#n`, and every value form
    /// spelled the way Part 21 spells it.
    #[test]
    fn a_file_renders_its_frame_and_every_value_form() {
        let mut spf = Spf::new("ViewDefinition [ReferenceView_V1.2]", "IFC4");
        let first = spf.instance(
            "IFCCARTESIANPOINT",
            vec![Value::List(vec![
                Value::Real(0.0),
                Value::Real(-2.5),
                Value::Real(3.0),
            ])],
        );
        spf.instance(
            "IFCTHING",
            vec![
                Value::Id(first),
                Value::Unset,
                Value::Derived,
                Value::Enumeration("METRE"),
                Value::Boolean(true),
                Value::Boolean(false),
                Value::Int(-7),
                Value::Typed("IFCLENGTHMEASURE", Box::new(Value::Real(3.5))),
                Value::text("name"),
            ],
        );
        let text = spf.finish();

        assert!(text.starts_with("ISO-10303-21;\nHEADER;\n"));
        assert!(text.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
        assert!(text.contains("FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');"));
        assert!(text.contains("FILE_SCHEMA(('IFC4'));"));
        assert!(text.contains("#1=IFCCARTESIANPOINT((0.0,-2.5,3.0));"));
        assert!(
            text.contains("#2=IFCTHING(#1,$,*,.METRE.,.T.,.F.,-7,IFCLENGTHMEASURE(3.5),'name');")
        );
    }

    /// Determinism, the §9 property: the same build sequence renders the same
    /// bytes, because nothing in the writer reads a clock, a locale or a
    /// hash-ordered container.
    #[test]
    fn identical_build_sequences_render_identical_bytes() {
        let build = || {
            let mut spf = Spf::new("d", "S");
            let a = spf.instance("A", vec![Value::Real(0.1), Value::text("x")]);
            spf.instance("B", vec![Value::Id(a)]);
            spf.finish()
        };
        assert_eq!(build(), build());
    }
}
