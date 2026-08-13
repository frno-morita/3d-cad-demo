//! Command-line input parsing: absolute `12,4,0`, relative `r5,0`, angle `<45`,
//! bare distances with an optional unit suffix (`3500mm`), and `Option=value`
//! pairs. Owned by task `1.0`; unit suffixes by `1.6`, the tag that says which
//! numbers they converted by `1.7`.
//!
//! This module is **purely lexical**. It answers "what shape of thing did the
//! user type?" and nothing else. Three resolutions it deliberately does *not*
//! perform, because each needs state this layer must not see:
//!
//! - **Relative points** need the last point — [`Origin::Relative`] is recorded
//!   and left for `1.1`'s session.
//! - **CPlane points** need the active construction plane — [`Frame`] is
//!   recorded and resolved via `cplane.rs` (`5.0`).
//! - **Abbreviations** (`h=3` -> `Height`) need the command's option list, which
//!   lives in [`super::registry`]. The key is returned as typed.
//!
//! ## Unit suffixes (`1.6`)
//!
//! A number in a **length** position — a coordinate component, a polar
//! distance, a bare number — may carry one of [`Unit`]'s abbreviations as a
//! suffix, and arrives converted to metres: `3500mm` is the number `3.5`, and
//! `1200mm,600mm` is the point `(1.2, 0.6, 0)`. The conversion is stateless — a
//! fixed table, applied per number — so it belongs to this lexical layer the
//! way degrees-to-radians already does. Two things it is not:
//!
//! - **An angle takes no suffix.** `5<45` is degrees by grammar; `5mm<45`
//!   converts the distance and `5<45mm` is refused, because a length unit on an
//!   angle is a typo, not an input.
//! - **A bare number is not read here at all.** `3500` means 3500 of the
//!   document's *display unit*, and reading it needs the document, which this
//!   layer must not see — that resolution is the session's, like the three
//!   above. What this layer does instead is **say which numbers it converted**:
//!   every number in a length position leaves as a [`Length`], tagged
//!   [`Length::Metres`] when a suffix named its unit and [`Length::Unitless`]
//!   when nothing did (`1.7`). Without the tag `3500mm` and `3.5` are the same
//!   `f64` and the session would convert the suffixed one twice.
//!
//! Carrying `Frame` and `Origin` on every point rather than returning a bare
//! `DVec3` is deliberate (**D12**): `PLAN.md` already warns that hardcoding
//! `z = 0` means rewriting all six Phase 3 tools, and a frameless point hardcodes
//! the same assumption one level up. Both enums default to what a user with no
//! CPlane set and no prior point means, so today's caller can ignore them.
//!
//! ## One submission, one input
//!
//! [`parse`] consumes an entire submission as a **single** input, and never
//! splits on whitespace. That is Rhino's model — the prompt asks for one thing
//! at a time — and it is why an option value may contain spaces
//! (`Name=North Wall`). Quotes are stripped from a value if present, so a future
//! multi-token line parser can require quoting without changing what today's
//! inputs mean.
//!
//! ## What a command name may look like
//!
//! [`is_command_word`] is the predicate, and it is defined by exclusion: a word
//! may not contain the grammar's sigils (`,` `<` `=` `"` `'`) or whitespace, and
//! may not *start* with anything that begins a number (`0`-`9` `+` `-` `.`), or
//! with `<`, or with `@`. `@` is reserved: AutoCAD spells relative coordinates
//! `@5,0` and we may want to accept it later, so it is rejected now with
//! [`ParseError::ReservedPrefix`] rather than being allowed to become a command
//! name we would have to break. `super::registry` enforces the stronger form of
//! this rule — every registered name must round-trip through [`parse`] as a
//! [`ParsedInput::Word`] — so a registered command is typable by construction.

use crate::model::unit::Unit;
use std::fmt;

/// Which frame the typed coordinates are measured in.
///
/// Defaults to [`Frame::Cplane`]: with no construction plane set, the CPlane is
/// world, so an unprefixed point means the same thing either way.
///
/// [`Frame::Map`] is the projected CRS the document's georeference names — a
/// survey coordinate typed at a point prompt (`TOOL-127`). Its resolution is
/// the session's, through `MapConversion::model_from_map`; this layer records
/// it and never converts, for the module header's reason: the georeference is
/// document state, and this layer sees no document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Frame {
    /// The active construction plane. Prefix: none.
    #[default]
    Cplane,
    /// World axes, overriding any active CPlane. Prefix: `w`.
    World,
    /// The projected CRS the document georeference names. Prefix: `m`.
    ///
    /// Reserved by `F7b`, added by `TOOL-127`. A point only — polar input
    /// carrying this frame is refused at the session: `m5<45` has no agreed
    /// meaning (is the distance projected or model? the angle from grid east
    /// or the rotated site X?), and refusing it now is the additive direction
    /// (**D12**).
    Map,
}

/// Whether the coordinates are measured from the frame origin or from the last
/// point the session recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Origin {
    /// From the frame origin. Prefix: none.
    #[default]
    Absolute,
    /// From the last point. Prefix: `r`.
    Relative,
}

/// An angle, stored in radians.
///
/// A newtype rather than a bare `f64` field because input is in **degrees**
/// (`<45`) while every consumer downstream — the kernel, `cplane.rs`,
/// `camera.rs` — works in radians. A `f64` here would make the unit a matter of
/// remembering a field name; this makes the conversion the only way to get one.
/// It also leaves room for grads or DMS input without changing [`ParsedInput`].
///
/// Constructors are checked and reject non-finite values, matching
/// `kernel::tol::Tolerance::new`: a `NaN` angle silently poisons every rotation
/// it reaches, so it is refused at the boundary instead of clamped.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Angle {
    radians: f64,
}

impl Angle {
    /// From degrees, as typed at the command line. `None` unless finite.
    pub fn from_degrees(degrees: f64) -> Option<Self> {
        Self::from_radians(degrees.to_radians())
    }

    /// From radians. `None` unless finite.
    pub fn from_radians(radians: f64) -> Option<Self> {
        radians.is_finite().then_some(Self { radians })
    }

    /// Radians — the form every downstream consumer wants.
    pub const fn radians(self) -> f64 {
        self.radians
    }

    /// Degrees, for echoing back to the user.
    pub fn degrees(self) -> f64 {
        self.radians.to_degrees()
    }
}

/// A number typed in a **length** position, and how far this layer could
/// resolve it.
///
/// The two cases have to stay distinguishable all the way to the session, which
/// is the whole reason the type exists (`1.7`). `3500mm` and `3500` carry the
/// same digits and, under a millimetre document, the same length — but the
/// first is already 3.5 metres by the time it leaves this module, so a session
/// that scaled both by the display unit would turn it into 3.5 *millimetres*.
/// One `f64` cannot say which happened; this can.
///
/// **D12 room.** Composite imperial input (`5'6"`) resolves its own units too,
/// so it lands in [`Length::Metres`] and adds no case here: the rule the tag
/// states is "the parser marks what it converted, the session scales what it
/// did not", not "a suffix was present".
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Length {
    /// The input named its own unit, so this is **metres** and no display unit
    /// applies to it.
    Metres(f64),
    /// The input named no unit. The magnitude is exactly as typed; which unit it
    /// is measured in is the document's display unit — see the module docs.
    Unitless(f64),
}

impl Length {
    /// The magnitude carried: metres for [`Length::Metres`], the number as typed
    /// for [`Length::Unitless`].
    ///
    /// For echoing input back and for naming it in a refusal — **not** for
    /// measuring, since the two cases are magnitudes in different units. Use
    /// [`Length::metres_in`] to get a length out.
    pub const fn magnitude(self) -> f64 {
        match self {
            Self::Metres(value) | Self::Unitless(value) => value,
        }
    }

    /// Metres, reading an unsuffixed magnitude in `display`.
    ///
    /// Total, and deliberately **not** finiteness-checked: `1e308` is a finite
    /// number that a kilometre document makes infinite, exactly as `1e308km`
    /// overflows in the suffix path here. The caller re-checks, because a
    /// non-finite length defeats every comparison in `kernel::tol` rather than
    /// failing loudly — see `parser::length_number` and `Session::metres`, which
    /// are the two sites that multiply.
    pub fn metres_in(self, display: Unit) -> f64 {
        match self {
            Self::Metres(value) => value,
            Self::Unitless(value) => display.convert_to_metres(value, 1),
        }
    }
}

/// Which part of an input failed to parse. Carried by [`ParseError`] so the
/// prompt can say *which* number was wrong rather than rejecting the whole line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// First coordinate component.
    X,
    /// Second coordinate component.
    Y,
    /// Third coordinate component.
    Z,
    /// A bare number, or the distance part of a polar input.
    Distance,
    /// The angle part of a polar input.
    Angle,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
            Self::Distance => "distance",
            Self::Angle => "angle",
        };
        f.write_str(name)
    }
}

/// Why an input could not be lexed.
///
/// Every variant carries the offending text, because the only useful thing the
/// prompt can do is show the user what it choked on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// A field that had to be a number was not one.
    NotANumber {
        /// Which part of the input.
        field: Field,
        /// What was typed there.
        text: String,
    },
    /// A field parsed as a number but is `NaN` or infinite. Kept distinct from
    /// [`ParseError::NotANumber`] because `1e400` and `inf` parse successfully in
    /// Rust and would otherwise reach the kernel, where a non-finite coordinate
    /// defeats every comparison in `kernel::tol`.
    NotFinite {
        /// Which part of the input.
        field: Field,
        /// What was typed there.
        text: String,
    },
    /// A coordinate had one component, or more than three. A single number is a
    /// [`ParsedInput::Number`]; it is only an error when a `r`/`w` prefix
    /// promised a point.
    ComponentCount {
        /// How many comma-separated components were found.
        found: usize,
    },
    /// A coordinate component was blank: `1,,3`, `1,` or `,1`.
    EmptyComponent,
    /// `=` with nothing before it.
    MissingOptionKey,
    /// Text that is neither a number nor a usable word.
    NotAWord {
        /// What was typed.
        text: String,
    },
    /// A leading character that is reserved for a future syntax. Currently
    /// `@` (AutoCAD's relative spelling) and `m<...>` (polar in the projected
    /// frame, which has no agreed meaning — see [`Frame::Map`]); see the
    /// module docs.
    ReservedPrefix {
        /// The reserved character.
        prefix: char,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotANumber { field, text } => {
                write!(f, "expected a number for {field}, found `{text}`")
            }
            Self::NotFinite { field, text } => {
                write!(f, "{field} must be a finite number, found `{text}`")
            }
            Self::ComponentCount { found } => {
                write!(f, "a point needs 2 or 3 components, found {found}")
            }
            Self::EmptyComponent => f.write_str("a coordinate component is blank"),
            Self::MissingOptionKey => f.write_str("`=` needs an option name before it"),
            Self::NotAWord { text } => write!(f, "`{text}` is not a valid name"),
            Self::ReservedPrefix { prefix } => {
                write!(f, "`{prefix}` is reserved and has no agreed meaning yet")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// One lexed command-line input.
///
/// Kept deliberately *not* `#[non_exhaustive]`: everything downstream is in this
/// crate, so an exhaustive `match` is the feature — adding a variant should make
/// the compiler point at every site that must now handle it.
#[derive(Clone, Debug, PartialEq)]
pub enum ParsedInput {
    /// Nothing was typed. Enter on an empty prompt repeats the last command
    /// (Rhino semantics), which is `1.1`'s job.
    Empty,
    /// A bare word: a command name, an option toggled without a value, or a
    /// keyword answer to a prompt. Which one it is depends on prompt state, so
    /// resolution belongs to [`super::registry`] and `1.1`.
    Word(String),
    /// `Key=Value`. The key may be abbreviated and is returned as typed.
    Option {
        /// Option name as typed, possibly abbreviated.
        key: String,
        /// Value as typed, quotes stripped. `None` when nothing followed `=`.
        value: Option<String>,
    },
    /// A point. `coords` are meaningless without `frame` and `origin`.
    Point {
        /// Components as typed, each carrying its own unit resolution: a suffix
        /// converts the component it is attached to and says nothing about its
        /// neighbours (`1200mm,600` is one converted component and one bare
        /// one). A 2-D input leaves `z` at zero, and zero is zero in every unit.
        coords: [Length; 3],
        /// Frame the components are measured in.
        frame: Frame,
        /// Whether they are measured from the last point.
        origin: Origin,
    },
    /// Polar input: `5<45`, or `<45` with the distance still to come — which is
    /// a real state at the prompt (angle locked, length being dragged), not an
    /// error.
    Polar {
        /// `None` when only an angle was given.
        distance: Option<Length>,
        /// The angle, converted from the degrees typed.
        angle: Angle,
        /// Frame the angle is measured in.
        frame: Frame,
        /// Whether the result is measured from the last point.
        origin: Origin,
    },
    /// A bare number: a distance, a radius, a count. Which one depends on the
    /// prompt, so this layer only says whether the *user* named a unit — see
    /// [`Length`].
    Number(Length),
}

/// Characters that may never appear in a word, because the grammar uses them.
const SIGILS: [char; 5] = [',', '<', '=', '"', '\''];

/// Characters a word may never *start* with: they begin a number, a polar angle,
/// or a reserved syntax.
const RESERVED_LEADING: [char; 4] = ['+', '-', '.', '@'];

/// Whether `text` can be typed as a bare [`ParsedInput::Word`] — i.e. whether
/// [`parse`] returns `Word(text)` for it. `super::registry` relies on the
/// equivalence, and a test pins it.
///
/// The last clause is the subtle one: a word must survive prefix stripping. `r5`
/// passes every character rule, but `r` is a prefix and `5` is numeric, so
/// [`parse`] commits it to a numeric read and it can never resolve as a name.
/// Sharing [`take_prefixes`] and [`looks_numeric`] with [`parse`] is what keeps
/// the two answers from drifting apart.
///
/// Non-ASCII is rejected: resolution is case-insensitive and we case-fold with
/// `eq_ignore_ascii_case`, which would silently mis-fold non-ASCII names. Proper
/// Unicode folding needs tables, and a new dependency needs a `PLAN.md`
/// decision — so the restriction is recorded here rather than pretended away.
pub fn is_command_word(text: &str) -> bool {
    !text.is_empty()
        && text.is_ascii()
        && !text.starts_with(|c: char| c.is_ascii_digit() || RESERVED_LEADING.contains(&c))
        && !text.starts_with('<')
        && !text.contains(|c: char| c.is_whitespace() || SIGILS.contains(&c))
        && !looks_numeric(take_prefixes(text).0)
}

/// Lex one command-line submission.
///
/// Surrounding whitespace is insignificant. The discriminators are checked in a
/// fixed order, which is what makes the sub-grammars provably disjoint:
///
/// 1. empty -> [`ParsedInput::Empty`]
/// 2. a reserved leading character -> error
/// 3. contains `=` -> [`ParsedInput::Option`] or an error, **never** a point
/// 4. otherwise, strip `r`/`w` prefixes and, if what remains looks numeric,
///    commit to a numeric parse and report any error in it
/// 5. otherwise -> [`ParsedInput::Word`]
///
/// Step 4 is why `Rotate3D` is not read as a relative point: a prefix is only a
/// prefix when something numeric follows it. `r` alone is a [`ParsedInput::Word`]
/// too, so it stays available as an alias.
pub fn parse(input: &str) -> Result<ParsedInput, ParseError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(ParsedInput::Empty);
    }
    if trimmed.starts_with('@') {
        return Err(ParseError::ReservedPrefix { prefix: '@' });
    }
    if let Some((key, value)) = trimmed.split_once('=') {
        return parse_option(key.trim(), value.trim());
    }

    let (body, frame, origin) = take_prefixes(trimmed);
    if looks_numeric(body) {
        return parse_numeric(body, frame, origin);
    }
    if is_command_word(trimmed) {
        return Ok(ParsedInput::Word(trimmed.to_string()));
    }
    Err(ParseError::NotAWord {
        text: trimmed.to_string(),
    })
}

fn parse_option(key: &str, value: &str) -> Result<ParsedInput, ParseError> {
    if key.is_empty() {
        return Err(ParseError::MissingOptionKey);
    }
    if !is_command_word(key) {
        return Err(ParseError::NotAWord {
            text: key.to_string(),
        });
    }
    let value = unquote(value);
    Ok(ParsedInput::Option {
        key: key.to_string(),
        value: (!value.is_empty()).then(|| value.to_string()),
    })
}

/// Strip `r`, `w` and `m`, in any order, at most one of each. Case-insensitive.
///
/// `r` composes with the frame prefixes: `rw5,0` is "5 m along world X from
/// the last point", and `rm512400,6179900` is that survey point *from the last
/// one* — a different point whenever a CPlane is active or the georeference
/// rotates the site. The two frame prefixes are mutually exclusive: `wm` and
/// `mw` consume one and leave the other for the numeric read to refuse,
/// because "world map coordinates" names no frame at all.
fn take_prefixes(text: &str) -> (&str, Frame, Origin) {
    let (mut frame, mut origin) = (Frame::default(), Origin::default());
    let mut body = text;
    loop {
        let mut chars = body.chars();
        let Some(first) = chars.next() else { break };
        let rest = chars.as_str();
        match first {
            'r' | 'R' if origin == Origin::Absolute => {
                origin = Origin::Relative;
                body = rest;
            }
            'w' | 'W' if frame == Frame::Cplane => {
                frame = Frame::World;
                body = rest;
            }
            'm' | 'M' if frame == Frame::Cplane => {
                frame = Frame::Map;
                body = rest;
            }
            _ => break,
        }
    }
    (body, frame, origin)
}

/// Whether `text` should be committed to a numeric parse. A comma or `<`
/// anywhere is decisive — no word may contain either — as is a leading digit,
/// sign or point.
fn looks_numeric(text: &str) -> bool {
    text.contains(',')
        || text.contains('<')
        || text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.'))
}

fn parse_numeric(body: &str, frame: Frame, origin: Origin) -> Result<ParsedInput, ParseError> {
    if let Some((distance, angle)) = body.split_once('<') {
        // `m5<45` is refused rather than guessed at: a polar input in the
        // projected frame has no agreed meaning — is the distance projected or
        // model, the angle from grid east or the rotated site X? Refusing is
        // the additive direction (D12); accepting locks one reading in.
        if frame == Frame::Map {
            return Err(ParseError::ReservedPrefix { prefix: 'm' });
        }
        // A plain `number`, not a `length_number`: the angle is in degrees by
        // grammar, so a length suffix on it is a typo to refuse, not a
        // conversion to guess at.
        let degrees = number(angle.trim(), Field::Angle)?;
        let angle = Angle::from_degrees(degrees).ok_or_else(|| ParseError::NotFinite {
            field: Field::Angle,
            text: angle.trim().to_string(),
        })?;
        let distance = distance.trim();
        let distance = match distance.is_empty() {
            true => None,
            false => Some(length_number(distance, Field::Distance)?),
        };
        return Ok(ParsedInput::Polar {
            distance,
            angle,
            frame,
            origin,
        });
    }

    if body.contains(',') {
        let parts: Vec<&str> = body.split(',').collect();
        if !(2..=3).contains(&parts.len()) {
            return Err(ParseError::ComponentCount { found: parts.len() });
        }
        // The untyped third component takes the same case as a typed bare one
        // rather than a resolved-metres zero: zero is zero under every unit, so
        // there is no odd element out for a consumer to special-case.
        let mut coords = [Length::Unitless(0.0); 3];
        for (component, (part, field)) in
            parts.iter().zip([Field::X, Field::Y, Field::Z]).enumerate()
        {
            let text = part.trim();
            if text.is_empty() {
                return Err(ParseError::EmptyComponent);
            }
            coords[component] = length_number(text, field)?;
        }
        return Ok(ParsedInput::Point {
            coords,
            frame,
            origin,
        });
    }

    // A lone number is a magnitude, not a point -- so a prefix that promised a
    // point has nothing to apply to. `r5` is refused rather than guessed at.
    if frame != Frame::default() || origin != Origin::default() {
        return Err(ParseError::ComponentCount { found: 1 });
    }
    Ok(ParsedInput::Number(length_number(
        body.trim(),
        Field::Distance,
    )?))
}

/// Parse one number that measures a **length**, accepting an optional unit
/// suffix (`3500mm`, `3.5m`, `10in`) and reporting which of the two it read.
///
/// The plain read is tried first, so every input accepted before suffixes
/// existed means exactly what it meant (**D12**: this change is additive) —
/// including the `inf`/`NaN` spellings, which `f64::from_str` accepts and the
/// finiteness rule then refuses. The suffix path only ever runs on text the
/// plain read rejects.
///
/// The suffix is the trailing run of ASCII letters, matched by [`Unit::parse`]
/// exactly, so `5x`, `5yd` and `5infinity` stay [`ParseError::NotANumber`].
/// Whitespace before the suffix is tolerated (`5 mm`) the way it is inside a
/// coordinate. The converted magnitude is re-checked for finiteness: `1e308km`
/// overflows at the multiply, and a non-finite length must not get in however
/// it is spelled.
///
/// A suffixed number comes back [`Length::Metres`] and a bare one
/// [`Length::Unitless`] — the tag `1.7` runs on, and the reason this function
/// never guesses a unit for the second case.
fn length_number(text: &str, field: Field) -> Result<Length, ParseError> {
    let plain = match number(text, field) {
        Ok(value) => return Ok(Length::Unitless(value)),
        Err(error) => error,
    };
    // ASCII letters are one byte each, so this index is a char boundary.
    let letters = text
        .chars()
        .rev()
        .take_while(char::is_ascii_alphabetic)
        .count();
    let (body, suffix) = text.split_at(text.len() - letters);
    let body = body.trim_end();
    match (body.is_empty(), Unit::parse(suffix)) {
        (false, Some(unit)) => {
            let metres = unit.convert_to_metres(number(body, field)?, 1);
            match metres.is_finite() {
                true => Ok(Length::Metres(metres)),
                false => Err(ParseError::NotFinite {
                    field,
                    text: text.to_string(),
                }),
            }
        }
        // No suffix to read, or nothing before it: the plain read's error is
        // about the input as typed, so it is the one to report.
        _ => Err(plain),
    }
}

/// Parse one number, rejecting the non-finite values Rust's `f64` parser
/// accepts (`inf`, `NaN`, and anything that overflows, such as `1e400`).
fn number(text: &str, field: Field) -> Result<f64, ParseError> {
    let value: f64 = text.parse().map_err(|_| ParseError::NotANumber {
        field,
        text: text.to_string(),
    })?;
    if !value.is_finite() {
        return Err(ParseError::NotFinite {
            field,
            text: text.to_string(),
        });
    }
    Ok(value)
}

/// Remove one matching pair of surrounding quotes, if present.
fn unquote(text: &str) -> &str {
    let bytes = text.as_bytes();
    let quoted = bytes.len() >= 2
        && (bytes[0] == b'"' || bytes[0] == b'\'')
        && bytes[0] == bytes[bytes.len() - 1];
    match quoted {
        true => &text[1..text.len() - 1],
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    /// Every command name and alias a realistic registry would hold, plus the
    /// shapes that have historically been mis-lexed.
    const WORDS: [&str; 12] = [
        "Line",
        "line",
        "LINE",
        "L",
        "Rotate3D",
        "r",
        "w",
        "Rectangle",
        "Circle",
        "SelAll",
        "Trim2",
        "_Line",
    ];

    fn point_lengths(text: &str) -> ([Length; 3], Frame, Origin) {
        match parse(text) {
            Ok(ParsedInput::Point {
                coords,
                frame,
                origin,
            }) => (coords, frame, origin),
            other => panic!("`{text}` should be a point, got {other:?}"),
        }
    }

    /// The components' magnitudes: metres where a suffix converted one, the
    /// number as typed where nothing did. Which is which is asserted separately
    /// (`a_length_records_whether_the_input_named_its_unit`); resolving the
    /// second kind needs the display unit and is the session's (`1.7`).
    fn point(text: &str) -> (DVec3, Frame, Origin) {
        let (coords, frame, origin) = point_lengths(text);
        (
            DVec3::from_array(coords.map(Length::magnitude)),
            frame,
            origin,
        )
    }

    /// The magnitude of an input that lexes as a bare number.
    fn number_of(text: &str) -> f64 {
        match parse(text) {
            Ok(ParsedInput::Number(length)) => length.magnitude(),
            other => panic!("`{text}` should be a number, got {other:?}"),
        }
    }

    // -- shape of the grammar ----------------------------------------------

    #[test]
    fn empty_and_whitespace_are_the_same_input() {
        for text in ["", " ", "\t", "\n", "   \t "] {
            assert_eq!(parse(text), Ok(ParsedInput::Empty), "`{text}`");
        }
    }

    #[test]
    fn surrounding_whitespace_is_insignificant_everywhere() {
        // A property, not three examples: padding must never change the result.
        for text in [
            "Line",
            "12,4,0",
            "r5,0",
            "5<45",
            "<90",
            "3.5",
            "Height=3.2",
            "w1,2",
        ] {
            let bare = parse(text);
            assert_eq!(parse(&format!("  {text}")), bare, "leading `{text}`");
            assert_eq!(parse(&format!("{text}  ")), bare, "trailing `{text}`");
            assert_eq!(parse(&format!(" \t{text}\n ")), bare, "both `{text}`");
        }
    }

    #[test]
    fn a_two_component_point_lies_on_the_frames_zero_plane() {
        // Z-up, footprints in XY: a 2-D input is a point on the CPlane, which is
        // why the missing component is zero rather than an error.
        let (coords, ..) = point("12,4");
        assert_eq!(coords, DVec3::new(12.0, 4.0, 0.0));
    }

    #[test]
    fn coordinates_accept_every_numeric_form_rust_does() {
        let (coords, ..) = point("-1.5, +2, 3e2");
        assert_eq!(coords, DVec3::new(-1.5, 2.0, 300.0));
        let (coords, ..) = point(".5,-.25");
        assert_eq!(coords, DVec3::new(0.5, -0.25, 0.0));
    }

    #[test]
    fn whitespace_inside_a_coordinate_is_tolerated() {
        let (coords, ..) = point("12 , 4 , 0");
        assert_eq!(coords, DVec3::new(12.0, 4.0, 0.0));
    }

    #[test]
    fn a_bare_number_is_a_magnitude_not_a_point() {
        // The prompt decides whether it is a distance, a radius or a count, so
        // the parser must not promote it to a point on the x axis.
        assert_eq!(parse("3.5"), Ok(ParsedInput::Number(Length::Unitless(3.5))));
        assert_eq!(parse("-2"), Ok(ParsedInput::Number(Length::Unitless(-2.0))));
    }

    // -- frame and origin --------------------------------------------------

    #[test]
    fn an_unprefixed_point_is_absolute_on_the_cplane() {
        let (_, frame, origin) = point("1,2,3");
        assert_eq!(frame, Frame::default());
        assert_eq!(origin, Origin::default());
        assert_eq!((frame, origin), (Frame::Cplane, Origin::Absolute));
    }

    #[test]
    fn prefixes_are_case_insensitive_and_composable() {
        let cases = [
            ("5,0", Frame::Cplane, Origin::Absolute),
            ("r5,0", Frame::Cplane, Origin::Relative),
            ("R5,0", Frame::Cplane, Origin::Relative),
            ("w5,0", Frame::World, Origin::Absolute),
            ("W5,0", Frame::World, Origin::Absolute),
            ("rw5,0", Frame::World, Origin::Relative),
            ("wr5,0", Frame::World, Origin::Relative),
            ("Wr5,0", Frame::World, Origin::Relative),
            ("m5,0", Frame::Map, Origin::Absolute),
            ("M5,0", Frame::Map, Origin::Absolute),
            ("rm5,0", Frame::Map, Origin::Relative),
            ("mr5,0", Frame::Map, Origin::Relative),
            ("Rm5,0", Frame::Map, Origin::Relative),
        ];
        for (text, frame, origin) in cases {
            let (coords, got_frame, got_origin) = point(text);
            assert_eq!(coords, DVec3::new(5.0, 0.0, 0.0), "`{text}`");
            assert_eq!((got_frame, got_origin), (frame, origin), "`{text}`");
        }
    }

    #[test]
    fn a_prefix_is_only_a_prefix_when_something_numeric_follows_it() {
        // The regression this guards: consuming `r` unconditionally turns every
        // command starting with R or W into a malformed coordinate. `m` joins
        // them, and `Move` is the command name that must not be eaten.
        for text in [
            "Rotate3D",
            "r",
            "R",
            "w",
            "W",
            "Rectangle",
            "Wireframe",
            "rw",
            "Move",
            "m",
            "M",
            "rm",
            "mr",
        ] {
            assert_eq!(
                parse(text),
                Ok(ParsedInput::Word(text.to_string())),
                "`{text}` must stay a word"
            );
        }
    }

    #[test]
    fn a_prefix_repeated_stops_being_a_prefix() {
        // `rr5,0` consumes one `r`; the second cannot be a prefix, so the body
        // is `r5,0`, which is not numeric -- and `rr5,0` is not a word either.
        assert!(matches!(
            parse("rr5,0"),
            Err(ParseError::NotANumber { .. } | ParseError::NotAWord { .. })
        ));
    }

    #[test]
    fn the_two_frame_prefixes_do_not_compose() {
        // `wm` and `mw` consume one frame prefix and leave the other for the
        // numeric read to choke on: "world map coordinates" names no frame,
        // and refusing it keeps both prefixes unambiguous.
        for text in ["wm5,0", "mw5,0"] {
            assert!(
                matches!(parse(text), Err(ParseError::NotANumber { .. })),
                "`{text}` -> {:?}",
                parse(text)
            );
        }
    }

    // -- polar -------------------------------------------------------------

    #[test]
    fn polar_carries_distance_angle_frame_and_origin() {
        let parsed = parse("5<45").expect("valid polar");
        let ParsedInput::Polar {
            distance,
            angle,
            frame,
            origin,
        } = parsed
        else {
            panic!("expected polar, got {parsed:?}");
        };
        assert_eq!(distance, Some(Length::Unitless(5.0)));
        assert!((angle.radians() - std::f64::consts::FRAC_PI_4).abs() < 1e-15);
        assert_eq!((frame, origin), (Frame::Cplane, Origin::Absolute));
    }

    #[test]
    fn an_angle_without_a_distance_is_a_valid_partial_input() {
        // Angle locked, length still being dragged. Making this an error would
        // put modality in the parser, which is 1.1's job.
        let parsed = parse("<90").expect("angle alone is valid");
        let ParsedInput::Polar {
            distance, angle, ..
        } = parsed
        else {
            panic!("expected polar, got {parsed:?}");
        };
        assert_eq!(distance, None);
        assert_eq!(angle.degrees(), 90.0);
    }

    #[test]
    fn polar_takes_the_same_prefixes_as_a_point() {
        let parsed = parse("r5<45").expect("relative polar");
        let ParsedInput::Polar { origin, .. } = parsed else {
            panic!("expected polar, got {parsed:?}");
        };
        assert_eq!(origin, Origin::Relative);
    }

    #[test]
    fn polar_in_the_map_frame_is_refused_and_reserved() {
        // `m5<45` has no agreed meaning — projected distance or model, angle
        // from grid east or site X — so it is refused now, which is the
        // direction that can be widened later without breaking an input (D12).
        for text in ["m5<45", "rm5<45", "m<45"] {
            assert_eq!(
                parse(text),
                Err(ParseError::ReservedPrefix { prefix: 'm' }),
                "`{text}`"
            );
        }
        // And the world frame's polar is untouched by the reservation.
        assert!(matches!(
            parse("w5<45"),
            Ok(ParsedInput::Polar {
                frame: Frame::World,
                ..
            })
        ));
    }

    #[test]
    fn angle_round_trips_through_degrees() {
        for degrees in [0.0, 45.0, 90.0, -135.0, 360.0, 1e6] {
            let angle = Angle::from_degrees(degrees).expect("finite");
            assert!(
                (angle.degrees() - degrees).abs() <= degrees.abs() * 1e-12,
                "{degrees} degrees round-tripped to {}",
                angle.degrees()
            );
        }
    }

    #[test]
    fn angle_rejects_the_non_finite() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Angle::from_degrees(bad).is_none());
            assert!(Angle::from_radians(bad).is_none());
        }
    }

    // -- options -----------------------------------------------------------

    #[test]
    fn an_option_key_is_returned_as_typed_not_resolved() {
        // Expanding `h` -> `Height` needs the command's option list, which lives
        // in the registry. The parser must not guess.
        assert_eq!(
            parse("h=3"),
            Ok(ParsedInput::Option {
                key: "h".to_string(),
                value: Some("3".to_string()),
            })
        );
    }

    #[test]
    fn an_option_may_have_no_value() {
        assert_eq!(
            parse("Height="),
            Ok(ParsedInput::Option {
                key: "Height".to_string(),
                value: None,
            })
        );
    }

    #[test]
    fn an_option_value_keeps_its_spaces_and_loses_its_quotes() {
        // One submission is one input -- never split on whitespace -- so a value
        // may contain spaces. Quotes are stripped now so that requiring them
        // later cannot change what these inputs mean.
        for text in [
            "Name=North Wall",
            "Name=\"North Wall\"",
            "Name='North Wall'",
        ] {
            assert_eq!(
                parse(text),
                Ok(ParsedInput::Option {
                    key: "Name".to_string(),
                    value: Some("North Wall".to_string()),
                }),
                "`{text}`"
            );
        }
    }

    #[test]
    fn an_option_value_may_itself_contain_an_equals_sign() {
        assert_eq!(
            parse("Expr=a=b"),
            Ok(ParsedInput::Option {
                key: "Expr".to_string(),
                value: Some("a=b".to_string()),
            })
        );
    }

    #[test]
    fn an_option_needs_a_name() {
        assert_eq!(parse("=3"), Err(ParseError::MissingOptionKey));
        assert_eq!(parse("  =  "), Err(ParseError::MissingOptionKey));
    }

    #[test]
    fn an_option_key_must_be_a_word() {
        for text in ["1,2=3", "3=4", "a b=1"] {
            assert!(
                matches!(parse(text), Err(ParseError::NotAWord { .. })),
                "`{text}` must be rejected, got {:?}",
                parse(text)
            );
        }
    }

    /// The disjointness property, over a matrix rather than three examples: the
    /// presence of `=` decides the grammar before anything else is inspected, so
    /// an input can never be both an option and a point.
    #[test]
    fn the_option_and_coordinate_grammars_cannot_overlap() {
        let options = ["h=3", "Height=3.2", "Name=x", "Cap=Yes", "Expr=a=b"];
        let numerics = ["1,2,3", "12,4", "r5,0", "5<45", "<45", "3.5", "-2"];

        for text in options {
            let parsed = parse(text).expect("valid option");
            assert!(
                matches!(parsed, ParsedInput::Option { .. }),
                "`{text}` -> {parsed:?}"
            );
        }
        for text in numerics {
            let parsed = parse(text).expect("valid numeric input");
            assert!(
                !matches!(parsed, ParsedInput::Option { .. } | ParsedInput::Word(_)),
                "`{text}` -> {parsed:?}"
            );
            assert!(!text.contains('='), "`{text}` would be an option");
        }
    }

    // -- unit suffixes (`1.6`) ---------------------------------------------

    /// Relative comparison for converted lengths: no imperial factor is a power
    /// of two and the metric ones are powers of *ten*, so exact equality would
    /// assert f64 rounding rather than the conversion (the `0.1` session-log
    /// lesson, and `model/unit.rs`'s own test convention).
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn a_suffixed_number_arrives_in_metres() {
        // The mm-thinking user's case first: the row this fixes is "types 3500
        // and gets a 3.5 km wall". With the suffix the number is 3.5 metres.
        let cases = [
            ("3500mm", 3.5),
            ("3.5m", 3.5),
            ("120cm", 1.2),
            ("2km", 2000.0),
            ("12in", 0.3048),  // 12 international inches are one foot,
            ("1ft", 0.3048),   // and the foot is 0.3048 m by definition.
            ("1e2m", 100.0),   // an exponent and a suffix compose
            ("5 mm", 0.005),   // whitespace before the suffix, as inside a point
            ("10MM", 0.01),    // case-insensitive, like every other token
            ("-250mm", -0.25), // sign belongs to the number, not the suffix
        ];
        for (text, metres) in cases {
            let value = number_of(text);
            assert!(close(value, metres), "`{text}` -> {value}, not {metres}");
        }
    }

    /// The tag `1.7` runs on, stated over the same corpus: a suffix converts and
    /// says so, and nothing else claims to have converted anything.
    ///
    /// This is the distinction that cannot be recovered downstream. `3500mm` and
    /// `3500` are the same digits, and a session that scaled both by a
    /// millimetre document's unit would make the first 3.5 mm — the double
    /// conversion the type exists to prevent.
    #[test]
    fn a_length_records_whether_the_input_named_its_unit() {
        for text in ["3500mm", "3.5m", "2km", "1ft", "5 mm", "10MM", "-250mm"] {
            assert!(
                matches!(parse(text), Ok(ParsedInput::Number(Length::Metres(_)))),
                "`{text}` -> {:?}",
                parse(text)
            );
        }
        for text in ["3500", "3.5", "-2", "1e2", ".5"] {
            assert_eq!(
                parse(text),
                Ok(ParsedInput::Number(Length::Unitless(
                    text.parse().expect("a plain number")
                ))),
                "`{text}`"
            );
        }
        // Per component, per polar distance, and never for an angle: the tag
        // follows the suffix rule exactly, so a mixed line carries both cases.
        let (coords, ..) = point_lengths("1200mm,600");
        assert!(matches!(coords[0], Length::Metres(_)), "{coords:?}");
        assert!(
            matches!(coords[1], Length::Unitless(value) if value == 600.0),
            "{coords:?}"
        );
        // The untyped third component is bare too -- zero under every unit.
        assert_eq!(coords[2], Length::Unitless(0.0));
        assert!(matches!(
            parse("5<45"),
            Ok(ParsedInput::Polar {
                distance: Some(Length::Unitless(_)),
                ..
            })
        ));
    }

    #[test]
    fn point_components_convert_independently() {
        // Per-number, not per-line (AutoCAD's rule): a suffix converts the
        // component it is attached to and says nothing about its neighbours,
        // which stay unit-agnostic.
        let cases = [
            ("1200mm,600mm", DVec3::new(1.2, 0.6, 0.0)),
            ("1m, 50cm, 25mm", DVec3::new(1.0, 0.5, 0.025)),
            ("1200mm,4", DVec3::new(1.2, 4.0, 0.0)),
        ];
        for (text, expected) in cases {
            let (coords, ..) = point(text);
            for axis in 0..3 {
                assert!(
                    close(coords[axis], expected[axis]),
                    "`{text}` axis {axis}: {coords} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn polar_converts_its_distance_and_refuses_a_suffixed_angle() {
        let parsed = parse("5mm<45").expect("valid polar");
        let ParsedInput::Polar {
            distance, angle, ..
        } = parsed
        else {
            panic!("expected polar, got {parsed:?}");
        };
        // Converted, and *recorded* as converted: the session must not read this
        // 0.005 in the display unit a second time (`1.7`).
        let Some(Length::Metres(distance)) = distance else {
            panic!("a suffixed distance should be metres, got {distance:?}");
        };
        assert!(close(distance, 0.005));
        assert_eq!(angle.degrees(), 45.0);
        // An angle is degrees by grammar; a length unit on one is a typo.
        assert!(
            matches!(
                parse("5<45mm"),
                Err(ParseError::NotANumber {
                    field: Field::Angle,
                    ..
                })
            ),
            "`5<45mm` -> {:?}",
            parse("5<45mm")
        );
    }

    #[test]
    fn a_suffixed_component_takes_the_same_prefixes_as_a_bare_one() {
        let (coords, frame, origin) = point("r3500mm,0");
        assert!(close(coords.x, 3.5), "{coords}");
        assert_eq!((coords.y, coords.z), (0.0, 0.0));
        assert_eq!((frame, origin), (Frame::Cplane, Origin::Relative));
    }

    #[test]
    fn a_trailing_word_that_is_not_a_unit_is_still_not_a_number() {
        // `Unit::parse` is exact, so nothing here quietly reads `yd` as yards
        // or `mmm` as anything: accepting one later is additive (D12), and the
        // errored field names where the suffix was.
        for text in ["5x", "5yd", "5mmm", "5infinity", "1,2yd", "5yd<45"] {
            assert!(
                matches!(parse(text), Err(ParseError::NotANumber { .. })),
                "`{text}` -> {:?}",
                parse(text)
            );
        }
    }

    #[test]
    fn a_suffix_cannot_smuggle_in_a_non_finite_length() {
        // The magnitude is finite and the factor is finite, and the product
        // still overflows: the finiteness rule is re-checked after conversion.
        assert!(matches!(
            parse("1e308km"),
            Err(ParseError::NotFinite { .. })
        ));
        // And a non-finite body keeps its own refusal through the suffix path.
        assert!(matches!(
            parse("1e400mm"),
            Err(ParseError::NotFinite { .. })
        ));
    }

    #[test]
    fn the_map_frame_prefix_stays_lexical() {
        // The prefix is recorded, never resolved here: `m512400,6179900` lexes
        // as a point whose components carry the typed magnitudes untouched —
        // the georeference that turns them into a model point is document
        // state, and this layer must not see one (module header).
        let (coords, frame, origin) = point_lengths("m512400,6179900,42.5");
        assert_eq!(coords.map(Length::magnitude), [512400.0, 6179900.0, 42.5]);
        assert_eq!((frame, origin), (Frame::Map, Origin::Absolute));
    }

    #[test]
    fn unit_abbreviations_alone_are_still_words() {
        // `mm` must stay available as a command name or keyword: only a number
        // makes the letters after it a suffix. `m` is also the map prefix, and
        // the same rule covers it: alone it is a word, only a number makes it
        // a prefix.
        for text in ["m", "mm", "cm", "km", "in", "ft"] {
            assert_eq!(
                parse(text),
                Ok(ParsedInput::Word(text.to_string())),
                "`{text}`"
            );
            assert!(is_command_word(text), "`{text}`");
        }
    }

    // -- rejection ---------------------------------------------------------

    /// Every `f64` an input can carry. Used to state the finiteness invariant
    /// over the whole output rather than over one variant at a time.
    fn numbers_in(parsed: &ParsedInput) -> Vec<f64> {
        match parsed {
            ParsedInput::Point { coords, .. } => coords.map(Length::magnitude).to_vec(),
            ParsedInput::Polar {
                distance, angle, ..
            } => {
                let mut values = vec![angle.radians()];
                values.extend(distance.map(Length::magnitude));
                values
            }
            ParsedInput::Number(length) => vec![length.magnitude()],
            ParsedInput::Empty | ParsedInput::Word(_) | ParsedInput::Option { .. } => Vec::new(),
        }
    }

    /// The invariant that protects the kernel: `kernel::tol`'s comparisons are
    /// all false for `NaN`, so a non-finite coordinate does not fail loudly — it
    /// quietly fails every same-ness test downstream. It must never get in.
    ///
    /// Note that Rust's `f64` parser *accepts* `NaN`, `inf` and anything that
    /// overflows, such as `1e400`, so this is a live hazard rather than a
    /// theoretical one — nothing here is caught for us by `str::parse` failing.
    #[test]
    fn no_accepted_input_ever_yields_a_non_finite_number() {
        let poisons = ["NaN", "nan", "inf", "-inf", "infinity", "1e400", "-1e400"];
        let shapes = [
            "{p}", "{p},1", "1,{p}", "1,2,{p}", "{p}<45", "5<{p}", "r{p},0",
        ];
        for poison in poisons {
            for shape in shapes {
                let text = shape.replace("{p}", poison);
                if let Ok(parsed) = parse(&text) {
                    for value in numbers_in(&parsed) {
                        assert!(value.is_finite(), "`{text}` -> {parsed:?}");
                    }
                }
            }
        }
    }

    /// The other half of the above, so it cannot pass vacuously: a poison in a
    /// numeric position is a hard error, and a bare alphabetic one is simply a
    /// word — `NaN` at a distance prompt is an unknown command, not a number.
    #[test]
    fn a_non_finite_number_is_refused_wherever_it_is_read_as_a_number() {
        let poisons = ["NaN", "nan", "inf", "-inf", "infinity", "1e400", "-1e400"];
        let numeric_shapes = ["{p},1", "1,{p}", "1,2,{p}", "{p}<45", "5<{p}", "r{p},0"];
        for poison in poisons {
            for shape in numeric_shapes {
                let text = shape.replace("{p}", poison);
                assert!(
                    matches!(
                        parse(&text),
                        Err(ParseError::NotFinite { .. } | ParseError::NotANumber { .. })
                    ),
                    "`{text}` -> {:?}",
                    parse(&text)
                );
            }
            // Bare: refused when it reads as a number, a word when it does not.
            // `looks_numeric` is the same predicate `parse` branches on, so this
            // states the rule rather than enumerating which spellings are which.
            let bare = parse(poison);
            match looks_numeric(poison) {
                true => assert!(
                    matches!(bare, Err(ParseError::NotFinite { .. })),
                    "`{poison}` -> {bare:?}"
                ),
                false => assert_eq!(bare, Ok(ParsedInput::Word(poison.to_string()))),
            }
        }
    }

    #[test]
    fn a_failing_number_names_the_field_it_was_in() {
        // So the prompt can say "y must be a number" instead of rejecting the
        // whole line.
        let cases = [
            ("x,1", Field::X),
            ("1,y", Field::Y),
            ("1,2,z", Field::Z),
            ("d<45", Field::Distance),
            ("5<a", Field::Angle),
        ];
        for (text, field) in cases {
            match parse(text) {
                Err(ParseError::NotANumber { field: got, .. }) => {
                    assert_eq!(got, field, "`{text}`");
                }
                other => panic!("`{text}` should name a field, got {other:?}"),
            }
        }
    }

    #[test]
    fn a_point_needs_two_or_three_components() {
        assert_eq!(
            parse("1,2,3,4"),
            Err(ParseError::ComponentCount { found: 4 })
        );
        // A prefix promises a point, so a lone number no longer has a reading.
        for text in ["r5", "w5", "rw5"] {
            assert_eq!(
                parse(text),
                Err(ParseError::ComponentCount { found: 1 }),
                "`{text}`"
            );
        }
    }

    #[test]
    fn a_blank_component_is_rejected_rather_than_read_as_zero() {
        for text in ["1,,3", "1,", ",1", ",", "1,2,"] {
            assert_eq!(parse(text), Err(ParseError::EmptyComponent), "`{text}`");
        }
    }

    /// Documents the deferral rather than leaving it as a comment: `@5,0` is
    /// AutoCAD's relative syntax. Accepting it later turns this error into a
    /// success, which breaks nothing; allowing `@` as a command name today would
    /// make adding it a breaking change.
    #[test]
    fn the_at_prefix_is_reserved_not_a_word() {
        for text in ["@5,0", "@", "@x"] {
            assert_eq!(
                parse(text),
                Err(ParseError::ReservedPrefix { prefix: '@' }),
                "`{text}`"
            );
        }
    }

    #[test]
    fn every_error_says_something() {
        let errors = [
            ParseError::NotANumber {
                field: Field::X,
                text: "x".to_string(),
            },
            ParseError::NotFinite {
                field: Field::Angle,
                text: "inf".to_string(),
            },
            ParseError::ComponentCount { found: 4 },
            ParseError::EmptyComponent,
            ParseError::MissingOptionKey,
            ParseError::NotAWord {
                text: "a b".to_string(),
            },
            ParseError::ReservedPrefix { prefix: '@' },
        ];
        for error in errors {
            let message = error.to_string();
            assert!(!message.is_empty(), "{error:?} has no message");
            assert!(
                !message.contains("{"),
                "{error:?} has an unformatted placeholder: {message}"
            );
        }
    }

    // -- the contract the registry relies on -------------------------------

    /// `is_command_word` and `parse` must agree, because `super::registry`
    /// enforces typability through `parse` while callers pre-check with
    /// `is_command_word`. If these two ever disagree, a name can be registered
    /// that no user can type, or rejected that they can.
    #[test]
    fn is_command_word_agrees_with_parse() {
        let corpus = [
            "Line",
            "l",
            "r",
            "w",
            "m",
            "Move",
            "rm",
            "mr",
            "Rotate3D",
            "_Line",
            "Trim2",
            "",
            " ",
            "5",
            "r5",
            "m5",
            "1,2",
            "a b",
            "H=1",
            "@x",
            "<45",
            "-x",
            ".x",
            "+x",
            "a,b",
            "a<b",
            "a\"b",
            "a'b",
            "Ünïcode",
        ];
        for text in corpus {
            let lexes_as_word = parse(text) == Ok(ParsedInput::Word(text.to_string()));
            assert_eq!(
                is_command_word(text),
                lexes_as_word,
                "`{text}`: is_command_word says {}, parse says {:?}",
                is_command_word(text),
                parse(text)
            );
        }
    }

    #[test]
    fn realistic_command_names_all_lex_as_words() {
        for text in WORDS {
            assert_eq!(
                parse(text),
                Ok(ParsedInput::Word(text.to_string())),
                "`{text}`"
            );
            assert!(is_command_word(text), "`{text}`");
        }
    }
}
