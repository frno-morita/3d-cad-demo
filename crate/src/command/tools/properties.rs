//! `SetProperty` — attach a typed value to an element's property set (task
//! `TOOL-455`). The model has shipped [`PropertySet`] / [`PropertyValue`]
//! since `0.6`, and the IFC exporter transcribes `element.property_sets()`
//! per element — but until this command nothing in the *application* could
//! write one, so every real export carried zero psets and answered no BEP
//! compliance check.
//!
//! # Why a tool, and why options rather than prompts
//!
//! The command is a **tool** for `4.6`'s reason: the runner's
//! one-undo-record-per-completed-command rule then applies structurally
//! (`command/tools/mod.rs`), so the edit is exactly one Ctrl+Z. It is a
//! sibling of the `Levels` edit verbs (`level.rs`, TOOL-217): one-shot,
//! options-driven, every argument an option so the command is scriptable and
//! a mistyped argument is a refusal the option itself names.
//!
//! The target is addressed by **`Name=`**, resolved by prefix against the
//! document's element names — the same `match_prefix` rule `Level=` uses —
//! with the element's IFC class as the fallback label for an unnamed one
//! (the words `ObjectPanel` and `label_of` already show). Two elements may
//! share a name, so an ambiguous prefix is a refusal listing the candidates,
//! never a silent pick of the first.
//!
//! # The value is typed, never stringly typed
//!
//! This is the substance of the row, and it is `property.rs`'s own invariant
//! exercised through a command: a value knows its own type, and a typed read
//! of a differently-typed property is absent, never a coercion. The command
//! therefore takes the value under one of three keys, each constructing the
//! matching [`PropertyValue`] variant:
//!
//! | option | value | variant |
//! | --- | --- | --- |
//! | `Text=<s>` | free text | [`PropertyValue::Text`] |
//! | `Bool=<true|false>` | a flag | [`PropertyValue::Boolean`] |
//! | `Length=<len>` | a length in the display unit (`1.7`), stored in metres (D8) | [`PropertyValue::Length`] |
//!
//! Exactly one of the three is required; two or more is a refusal, because
//! "the value" is one thing and guessing which key won would be the coercion
//! this module exists to stop. `Length=` parses through the command line's
//! own parser and `Length::metres_in` (`level.rs`'s `parse_length` pattern),
//! so `3500` under a millimetre document is 3.5 m and storage is always
//! metres. The `Number`/`Area`/`Volume`/`Count` variants are the additive
//! extension the brief leaves room for (D12) — each is one more option key
//! plus one constructor call, backwards-compatible.
//!
//! # The set is created if absent
//!
//! `Set=<pset>` names the property set — conventionally an IFC pset name
//! such as `Pset_WallCommon`. If the element has no set by that name it is
//! created (IFC allows several, and `Element::property_set_mut` resolves the
//! first); `Key=<prop>` is then inserted or replaced within it. A re-typed
//! value of a different variant is allowed — `PropertySet::set` documents
//! that an import may legitimately correct a type — and the command's one
//! undo record covers the whole edit.
//!
//! **D12 — the extensions are already on the board.** TOOL-456 seeds
//! standard `Pset_*Common` sets "editable via SetProperty", TOOL-459 rides
//! the plumbing for a Door/Window `Mark`, and TOOL-495's type/instance
//! system re-homes instance psets on types. The row leaves room by keeping
//! the value surface open (a new variant is one option key) and by
//! addressing the element the same `Name=` way every later edit verb will —
//! never a second addressing scheme.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::{match_prefix, CommandSpec, Match};
use crate::command::session::Answer;
use crate::model::{Document, ElementId, PropertySet, PropertyValue};

/// The option naming the target element, resolved by prefix against element
/// names (with the IFC class as an unnamed element's label).
const NAME: &str = "Name";
/// The option naming the property set: `Set=Pset_WallCommon`.
const SET: &str = "Set";
/// The option naming the property within the set: `Key=IsExternal`.
const KEY: &str = "Key";
/// The text value option. One of the three mutually exclusive value keys.
const TEXT: &str = "Text";
/// The boolean value option. One of the three mutually exclusive value keys.
const BOOL: &str = "Bool";
/// The length value option, in the display unit. One of the three mutually
/// exclusive value keys.
const LENGTH: &str = "Length";

/// One run of the `SetProperty` command: every argument an option, captured
/// as it is set.
///
/// Captured at `set_option`, never read back at commit — `Session::finish`
/// takes the active command and its options with it, which is the trap
/// [`ElementOptions`](super::mint::ElementOptions) exists for and the
/// `Levels` tool's capture follows. Each value is kept **as typed**, and
/// each is resolved at commit against the live document: the element by
/// prefix, the length by the display-unit conversion, so a document changed
/// between the option and the commit is answered against what is actually
/// there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetPropertyTool {
    /// `Name=`, as typed. `None` is the missing-option refusal.
    name: Option<String>,
    /// `Set=`, as typed. `None` is the missing-option refusal.
    set: Option<String>,
    /// `Key=`, as typed. `None` is the missing-option refusal.
    key: Option<String>,
    /// `Text=`, as typed. Bare (`Text=`) is a valid empty string value.
    text: Option<String>,
    /// `Bool=`, as typed; parsed at commit to `true`/`false`.
    bool_value: Option<String>,
    /// `Length=`, as typed; parsed at commit against the display unit.
    length: Option<String>,
}

impl SetPropertyTool {
    /// The missing-option refusal, in `UnknownClass`'s shape so a refusal
    /// reads as one family: what was wanted, and what to set.
    fn missing(option: &str) -> ToolError {
        ToolError::UnknownClass {
            typed: format!("SetProperty needs {option}=<value>"),
            candidates: Vec::new(),
        }
    }

    /// Resolve a typed element name against the document by prefix — the one
    /// match rule `Level=` uses (`level.rs#resolve_level`), over the element
    /// names, with an unnamed element labelled by its IFC class exactly as
    /// `ObjectPanel` and `label_of` show it. The refusal lists the
    /// candidates, in document order.
    fn resolve_element(document: &Document, typed: &str) -> Result<ElementId, ToolError> {
        let elements: Vec<(ElementId, String)> = document
            .elements()
            .map(|(id, element)| {
                let label = element
                    .name()
                    .unwrap_or_else(|| element.class().ifc_type())
                    .to_string();
                (id, label)
            })
            .collect();
        let names: Vec<&str> = elements.iter().map(|(_, label)| label.as_str()).collect();
        match match_prefix(typed, &names) {
            Match::Unique(index) => Ok(elements[index].0),
            Match::Ambiguous(indices) => Err(ToolError::UnknownClass {
                typed: typed.to_string(),
                candidates: indices.iter().map(|&i| names[i].to_string()).collect(),
            }),
            Match::Unknown => Err(ToolError::UnknownClass {
                typed: typed.to_string(),
                candidates: names.iter().map(|name| (*name).to_string()).collect(),
            }),
        }
    }

    /// The value the run carries, exactly one of the three keys — the typed
    /// construction that is this row's whole point. `Bool=` parses to a flag;
    /// `Length=` parses in the display unit to metres. `None` when zero or
    /// more than one value key was set, which is the caller's refusal.
    fn value(&self, document: &Document) -> Result<Option<PropertyValue>, ToolError> {
        let set_count = self.text.is_some() as usize
            + self.bool_value.is_some() as usize
            + self.length.is_some() as usize;
        if set_count != 1 {
            return Ok(None);
        }
        if let Some(text) = &self.text {
            return Ok(Some(PropertyValue::text(text.clone())));
        }
        if let Some(typed) = &self.bool_value {
            let flag = match typed.to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" | "on" => true,
                "false" | "no" | "0" | "off" => false,
                _ => {
                    return Err(ToolError::BadOption {
                        key: BOOL,
                        expects: "a boolean (true/false)",
                        typed: typed.clone(),
                    })
                }
            };
            return Ok(Some(PropertyValue::boolean(flag)));
        }
        if let Some(typed) = &self.length {
            let metres = parse_length(document, typed).ok_or(ToolError::BadOption {
                key: LENGTH,
                expects: "a length in the display unit (e.g. 3500, 3.5m)",
                typed: typed.clone(),
            })?;
            // `PropertyValue::length` refuses a non-finite, and `parse_length`
            // already gated finiteness, so this is `Some` — but the value's
            // own constructor is the one place the invariant lives, so use it.
            let value = PropertyValue::length(metres).ok_or(ToolError::BadOption {
                key: LENGTH,
                expects: "a finite length",
                typed: typed.clone(),
            })?;
            return Ok(Some(value));
        }
        Ok(None)
    }
}

impl Tool for SetPropertyTool {
    fn spec() -> CommandSpec {
        // One-shot and options-driven, for the module header's reason: a
        // prompt cannot ask for free text (the pset name, the key, the
        // value), so every argument is an option. No alias: `SetP` resolves
        // by unique prefix today (`Section` shares only `Se`), and an alias
        // once accepted cannot be withdrawn (D12) — so the one that costs
        // nothing is the one not taken.
        CommandSpec::new("SetProperty")
            .option(NAME)
            .option(SET)
            .option(KEY)
            .option(TEXT)
            .option(BOOL)
            .option(LENGTH)
    }

    fn begin(&mut self) -> Step {
        // A no-question command: every argument rides an option, so the run
        // commits immediately, exactly as the `Levels` edit verbs do once the
        // verb keyword is known. `Step::Commit` from `begin` is the session's
        // `Mode::Running` case, run and finished in the same turn.
        Step::Commit
    }

    fn advance(&mut self, _answer: &Answer) -> Step {
        // The command asks nothing, so no answer is ever expected; the seam's
        // own rule (`Tool::advance`) is to ask again, and there is nothing to
        // ask, so commit.
        Step::Commit
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        // `Text=` is the one option whose bare form is a value: an empty
        // string is a legitimate property value (clearing a text field), so
        // `Text=` stores `Some("")`, where the addressing options treat a
        // bare `Key=` as "not set" (an empty name is no target).
        if key.eq_ignore_ascii_case(NAME) {
            self.name = non_empty(value);
        } else if key.eq_ignore_ascii_case(SET) {
            self.set = non_empty(value);
        } else if key.eq_ignore_ascii_case(KEY) {
            self.key = non_empty(value);
        } else if key.eq_ignore_ascii_case(TEXT) {
            self.text = Some(value.unwrap_or("").to_string());
        } else if key.eq_ignore_ascii_case(BOOL) {
            self.bool_value = non_empty(value);
        } else if key.eq_ignore_ascii_case(LENGTH) {
            self.length = non_empty(value);
        }
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let document = &mut workspace.state.document;
        let name = self.name.clone().ok_or_else(|| Self::missing(NAME))?;
        let set_name = self.set.clone().ok_or_else(|| Self::missing(SET))?;
        let key = self.key.clone().ok_or_else(|| Self::missing(KEY))?;
        let value = self
            .value(document)?
            .ok_or_else(|| ToolError::UnknownClass {
                typed: "SetProperty needs exactly one of Text=, Bool= or Length=".to_string(),
                candidates: vec![TEXT.to_string(), BOOL.to_string(), LENGTH.to_string()],
            })?;
        let element = Self::resolve_element(document, &name)?;

        let Some(element) = document.element_mut(element) else {
            // A dead handle: the element died between the option and the
            // commit. `resolve_element` answered one turn earlier; nothing to
            // record.
            return Ok(Effect::Nothing);
        };
        if element.property_set(&set_name).is_none() {
            element.add_property_set(PropertySet::new(&set_name));
        }
        // The set now exists by construction. `set` returns the previous
        // value; a re-type to a different variant is allowed, which is
        // `PropertySet::set`'s documented rule.
        let changed = element
            .property_set_mut(&set_name)
            .expect("just ensured")
            .set(&key, value.clone())
            != Some(value);
        Ok(if changed {
            Effect::Model
        } else {
            // Re-affirming the exact value already held changes nothing, so
            // it records nothing — the gate `App::apply_display_unit` states:
            // a Ctrl+Z that visibly does nothing is a bug.
            Effect::Nothing
        })
    }
}

/// The trimmed option value, or `None` for a bare `Key=` or an all-blank one —
/// an empty name is no target, for `ElementOptions`' reading of a bare `Key=`.
fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|typed| !typed.is_empty())
        .map(str::to_string)
}

/// Parse a typed length against the document's display unit (`1.7`), through
/// the command line's own parser — `level.rs`'s `parse_length`, copied rather
/// than shared because each tool's refusal is its own sentence. A bare number
/// is in the display unit, a suffixed one (`3.5m`, `3500mm`) carries its own,
/// and anything that is not a finite length is `None`, which the caller turns
/// into the option's refusal.
fn parse_length(document: &Document, typed: &str) -> Option<f64> {
    let parsed = crate::command::parser::parse(typed).ok()?;
    let crate::command::parser::ParsedInput::Number(length) = parsed else {
        return None;
    };
    let metres = length.metres_in(document.display_unit());
    metres.is_finite().then_some(metres)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{ElementClass, Unit};

    /// A workspace and the pieces it borrows, held apart because it borrows
    /// all of them at once — `level.rs`'s own fixture shape.
    #[derive(Debug, Default)]
    struct Bench {
        state: Snapshot,
        features: FeatureSeq,
    }

    impl Bench {
        fn workspace(&mut self) -> Workspace<'_> {
            let tol = *self.state.document.tolerance();
            Workspace {
                state: &mut self.state,
                features: &mut self.features,
                tol,
            }
        }

        fn element(&mut self, name: Option<&str>) -> ElementId {
            let id = self.state.document.add_element(ElementClass::Wall);
            if let Some(name) = name {
                self.state
                    .document
                    .element_mut(id)
                    .expect("just minted")
                    .set_name(Some(name.to_string()));
            }
            id
        }
    }

    /// Drive one run: set the options, commit. The command asks nothing, so
    /// the run is the options plus the commit.
    fn run(
        tool: &mut SetPropertyTool,
        bench: &mut Bench,
        options: &[(&str, Option<&str>)],
    ) -> Result<Effect, ToolError> {
        for (key, value) in options {
            tool.set_option(key, *value);
        }
        tool.commit(&mut bench.workspace())
    }

    /// A text property lands typed: it reads back as text, and a typed read
    /// of another kind is absent, never a coercion — `property.rs`'s core
    /// rule, exercised through the command.
    #[test]
    fn a_text_property_is_typed_and_never_coerces() {
        let mut bench = Bench::default();
        let wall = bench.element(Some("W1"));
        let mut tool = SetPropertyTool::default();
        let effect = run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("W1")),
                (SET, Some("Pset_WallCommon")),
                (KEY, Some("Reference")),
                (TEXT, Some("3")),
            ],
        )
        .expect("a set commits");
        assert_eq!(effect, Effect::Model);
        let element = bench.state.document.element(wall).expect("live");
        let set = element.property_set("Pset_WallCommon").expect("attached");
        assert_eq!(set.text("Reference"), Some("3"));
        assert_eq!(set.length("Reference"), None, "a Text is not a length");
        assert_eq!(set.number("Reference"), None, "nor a bare number");
    }

    /// A length is parsed in the display unit and stored in metres (D8), and
    /// reads back only through the length accessor.
    #[test]
    fn a_length_is_stored_in_metres_and_reads_back_typed() {
        for (unit, typed, metres) in [
            (Unit::Metre, "3.5", 3.5),
            (Unit::Millimetre, "3500", 3.5),
            (Unit::Millimetre, "3.5m", 3.5),
        ] {
            let mut bench = Bench::default();
            bench.state.document.set_display_unit(unit);
            let wall = bench.element(Some("W1"));
            let mut tool = SetPropertyTool::default();
            run(
                &mut tool,
                &mut bench,
                &[
                    (NAME, Some("W1")),
                    (SET, Some("Pset_WallCommon")),
                    (KEY, Some("Width")),
                    (LENGTH, Some(typed)),
                ],
            )
            .expect("a length commits");
            let element = bench.state.document.element(wall).expect("live");
            let set = element.property_set("Pset_WallCommon").expect("attached");
            assert_eq!(set.length("Width"), Some(metres), "{typed} under {unit:?}");
            assert_eq!(set.text("Width"), None);
            assert_eq!(set.number("Width"), None, "a Length is not a Number");
        }
    }

    /// A boolean lands typed, in the spellings a user types.
    #[test]
    fn a_boolean_is_typed() {
        for (typed, flag) in [
            ("true", true),
            ("false", false),
            ("yes", true),
            ("0", false),
        ] {
            let mut bench = Bench::default();
            let wall = bench.element(Some("W1"));
            let mut tool = SetPropertyTool::default();
            run(
                &mut tool,
                &mut bench,
                &[
                    (NAME, Some("W1")),
                    (SET, Some("Pset_WallCommon")),
                    (KEY, Some("IsExternal")),
                    (BOOL, Some(typed)),
                ],
            )
            .expect("a boolean commits");
            let element = bench.state.document.element(wall).expect("live");
            let set = element.property_set("Pset_WallCommon").expect("attached");
            assert_eq!(set.boolean("IsExternal"), Some(flag), "{typed}");
            assert_eq!(set.text("IsExternal"), None);
        }
    }

    /// The set is created if absent, and a second property joins it — IFC's
    /// several-sets-per-element and one-set-per-name both hold.
    #[test]
    fn the_set_is_created_and_accumulates() {
        let mut bench = Bench::default();
        let wall = bench.element(Some("W1"));
        let mut tool = SetPropertyTool::default();
        run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("W1")),
                (SET, Some("Pset_WallCommon")),
                (KEY, Some("IsExternal")),
                (BOOL, Some("true")),
            ],
        )
        .expect("first");
        let mut tool = SetPropertyTool::default();
        run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("W1")),
                (SET, Some("Pset_WallCommon")),
                (KEY, Some("FireRating")),
                (TEXT, Some("EI60")),
            ],
        )
        .expect("second");
        let element = bench.state.document.element(wall).expect("live");
        let set = element.property_set("Pset_WallCommon").expect("attached");
        assert_eq!(set.boolean("IsExternal"), Some(true));
        assert_eq!(set.text("FireRating"), Some("EI60"));
        assert_eq!(element.property_sets().len(), 1, "one set, two keys");
    }

    /// The target is resolved by prefix, an unnamed element is labelled by
    /// its class, an unknown name refuses with the candidates, and an
    /// ambiguous prefix refuses naming what it could be.
    #[test]
    fn the_element_resolves_by_prefix_and_refusals_name_candidates() {
        let mut bench = Bench::default();
        let wall = bench.element(Some("North Wall"));
        let unnamed = bench.element(None);
        // A unique prefix resolves the named element.
        let mut tool = SetPropertyTool::default();
        run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("nor")),
                (SET, Some("P")),
                (KEY, Some("K")),
                (TEXT, Some("v")),
            ],
        )
        .expect("a prefix resolves");
        assert!(bench
            .state
            .document
            .element(wall)
            .expect("live")
            .property_set("P")
            .is_some());
        // An unnamed element is addressed by its class word.
        let mut tool = SetPropertyTool::default();
        run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("IfcWall")),
                (SET, Some("P")),
                (KEY, Some("K")),
                (TEXT, Some("v")),
            ],
        )
        .expect("the class label resolves");
        assert!(bench
            .state
            .document
            .element(unnamed)
            .expect("live")
            .property_set("P")
            .is_some());
        // An unknown name refuses with candidates.
        let mut tool = SetPropertyTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("zz")),
                (SET, Some("P")),
                (KEY, Some("K")),
                (TEXT, Some("v")),
            ],
        )
        .expect_err("no such element");
        let ToolError::UnknownClass { typed, candidates } = error else {
            panic!("expected UnknownClass, got {error:?}")
        };
        assert_eq!(typed, "zz");
        assert!(
            candidates.iter().any(|c| c == "North Wall"),
            "{candidates:?}"
        );
    }

    /// Exactly one value key is required: zero and two are both refusals,
    /// because guessing which key won is the coercion this row exists to stop.
    #[test]
    fn exactly_one_value_key_is_required() {
        let mut bench = Bench::default();
        bench.element(Some("W1"));
        // Zero.
        let mut tool = SetPropertyTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("W1")), (SET, Some("P")), (KEY, Some("K"))],
        )
        .expect_err("no value refuses");
        assert!(matches!(error, ToolError::UnknownClass { .. }));
        // Two.
        let mut tool = SetPropertyTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            &[
                (NAME, Some("W1")),
                (SET, Some("P")),
                (KEY, Some("K")),
                (TEXT, Some("v")),
                (BOOL, Some("true")),
            ],
        )
        .expect_err("two values refuse");
        assert!(matches!(error, ToolError::UnknownClass { .. }));
        assert!(
            bench
                .state
                .document
                .elements()
                .next()
                .expect("one")
                .1
                .property_sets()
                .is_empty(),
            "a refused run writes nothing"
        );
    }

    /// A re-affirmation of the exact value held records nothing — the
    /// no-op-Ctrl+Z gate.
    #[test]
    fn reaffirming_the_same_value_records_nothing() {
        let mut bench = Bench::default();
        bench.element(Some("W1"));
        let options = &[
            (NAME, Some("W1")),
            (SET, Some("P")),
            (KEY, Some("K")),
            (TEXT, Some("v")),
        ][..];
        let mut tool = SetPropertyTool::default();
        let first = run(&mut tool, &mut bench, options).expect("first");
        assert_eq!(first, Effect::Model);
        let mut tool = SetPropertyTool::default();
        let second = run(&mut tool, &mut bench, options).expect("second");
        assert_eq!(second, Effect::Nothing, "unchanged, so unrecorded");
    }

    /// Each missing argument is a refusal naming the option, not a silent
    /// no-op.
    #[test]
    fn a_missing_argument_names_its_option() {
        let mut bench = Bench::default();
        bench.element(Some("W1"));
        for (options, option) in [
            (
                &[(SET, Some("P")), (KEY, Some("K")), (TEXT, Some("v"))][..],
                "Name=",
            ),
            (
                &[(NAME, Some("W1")), (KEY, Some("K")), (TEXT, Some("v"))][..],
                "Set=",
            ),
            (
                &[(NAME, Some("W1")), (SET, Some("P")), (TEXT, Some("v"))][..],
                "Key=",
            ),
        ] {
            let mut tool = SetPropertyTool::default();
            let error =
                run(&mut tool, &mut bench, options).expect_err("a missing argument refuses");
            assert!(
                matches!(error, ToolError::UnknownClass { ref typed, .. } if typed.contains(option)),
                "without {option}: {error:?}"
            );
        }
    }
}
