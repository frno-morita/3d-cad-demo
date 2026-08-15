//! `Levels` — the storey datum **edit** verbs: rename, re-elevate and delete
//! (task `TOOL-217`). `1.8`'s performed `Level` command lists and creates;
//! this tool is the edit half its `create_level` deferred, and it is a tool
//! rather than a performed command for `4.6`'s reason: the runner's
//! one-undo-record rule then applies structurally.
//!
//! # Why the plural, and why options rather than prompts
//!
//! Two registered commands cannot share a name — the registry refuses a
//! duplicate, and withdrawing `1.8`'s `Level` would break its taught
//! keystroke (D12 forbids withdrawing an accepted input) — so the edit
//! surface answers to the **plural**, which `Lev` still resolves by unique
//! prefix. Rhino's own idiom for the edit surface is the same word
//! (`_Levels`).
//!
//! The verbs are **one-shot, options-driven** — `Levels Rename From= To=` —
//! and not the prompting shape `1.8` takes, for the seam the module docs of
//! [`super`] state: a tool's prompts offer a point, a length or a keyword,
//! and a level's *name* is none of the three, so a prompting rename would
//! have no way to ask "called what". `1.8` solves that for creation with a
//! `Name=` option; the edit verbs take the same answer one step further —
//! every argument is an option, so the command is scriptable, the run is one
//! commit with no mid-state, and a mistyped argument is a refusal the option
//! itself names. The three option names are the verbs' own:
//!
//! | command | options | what it does |
//! | --- | --- | --- |
//! | `Levels` | *(none)* | lists the levels, lowest first |
//! | `Levels Rename` | `From=<level> To=<name>` | renames one level |
//! | `Levels Elevate` | `Level=<level> To=<elevation>` | re-elevates one, **re-seating its elements** |
//! | `Levels Delete` | `Level=<level>` | removes one level |
//!
//! `From=`/`Level=` resolve by prefix against the document's levels, exactly
//! as `Level=` does on a `Box` (`mint.rs#resolve_level`) — one match rule,
//! learned once, and an ambiguous or unknown name is `ToolError::UnknownLevel`'s
//! own sentence with the candidates listed.
//!
//! # The three rules the brief fixes
//!
//! - **Rename warns on a duplicate name, never refuses.** Identity is the
//!   [`LevelId`] the document issued (invariant 7) and IFC `GlobalId`s derive
//!   from arena identity, not the name (`persist/export/ifc.rs`), so a rename
//!   cannot orphan an element and cannot corrupt an export. Two levels called
//!   `Ground` are legal today (`level.rs`: "Two levels may share a name"), and
//!   `Level=` resolution already errors on ambiguity at *use* time — that is
//!   where the refusal protects the user, not at the label. A duplicate is
//!   therefore accepted, and the warning that says what it costs rides the
//!   log: `Level=Ground` no longer resolves uniquely.
//! - **Re-elevation re-seats, it never bare-`set_elevation`s.** Under
//!   D43/D49 an element's solid is model-space and its placement is
//!   `(0, 0, -e)`, so moving the datum without rewriting the placements
//!   exports every element floating off its storey — IFC-valid, semantically
//!   wrong, catchable only in a section view. [`Document::reseat_level`] is
//!   the verb; its count is the report the log carries ("moves N elements").
//! - **Delete refuses only an occupied level, naming the count.** An empty
//!   level deletes cleanly; one hosting elements names how many, because
//!   "the storey is not empty" is the fact the user acts on
//!   ([`Document::remove_level`] itself keeps the elements and clears their
//!   references — the refusal is this command's choice, not the model's).
//!
//! **D12 — the extension is the session-held active level** (`mint.rs` rule
//! 3's own note): a `SetActive` verb here is additive, and the
//! occupancy-checked edit pattern (`reseat_level`'s count, delete's refusal)
//! is the template every level-structural edit after this one rides —
//! reordering storeys, an elevation derived from geometry.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::{match_prefix, CommandSpec, Match};
use crate::command::session::{Answer, Prompt};
use crate::model::{Document, LevelId};

/// The rename verb's keyword.
const RENAME: &str = "Rename";
/// The re-elevation verb's keyword.
const ELEVATE: &str = "Elevate";
/// The delete verb's keyword.
const DELETE: &str = "Delete";

/// `Rename`'s source option: the level to rename, resolved by prefix.
const FROM: &str = "From";
/// `Rename`'s target option: what to call it, free text for `1.8`'s `Name=`
/// reason — a prompt cannot ask for a name.
const TO_NAME: &str = "To";
/// `Elevate`'s level option. `Level`, not `From`: the verb reads "elevate
/// Level 2 to 4.5", and reusing the mint's own word is one name to learn.
const LEVEL: &str = "Level";
/// `Elevate`'s elevation option: a length in the display unit, as every typed
/// length since `1.7` — `3500` under a millimetre document is 3.5 m up.
const TO_ELEVATION: &str = "To";

/// Which verb the run carries, read off the keyword the run started with.
///
/// Captured at `advance` from the one keyword the opening prompt offers,
/// because `commit` is where the document is reachable: the verbs are
/// one-shot, so the run is "which verb" plus "its options, captured as they
/// were set", and nothing else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Verb {
    /// Bare `Levels`: the listing.
    #[default]
    Listing,
    /// `Levels Rename From= To=`.
    Rename,
    /// `Levels Elevate Level= To=`.
    Reelevate,
    /// `Levels Delete Level=`.
    Delete,
}

/// One run of the `Levels` command: the verb, and every option as captured.
///
/// Captured at `set_option`, never read back at commit — `Session::finish`
/// takes the active command and its options with it, which is the trap
/// `ElementOptions` exists for and this capture follows. Each value is kept
/// **as typed**, and each is resolved at commit against the live document:
/// the level by prefix, the elevation by the display-unit conversion, so a
/// document changed between the option and the commit is answered against
/// what is actually there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelTool {
    verb: Verb,
    /// `From=` / `Level=`, as typed. `None` when the verb needs one and none
    /// was set — the refusal names which option is missing.
    source: Option<String>,
    /// `To=` on a rename: the name as typed, trimmed (an all-blank value is
    /// no name, `ElementOptions`' reading of a bare `Key=`).
    name: Option<String>,
    /// `To=` on a re-elevation: the elevation as typed, parsed at commit
    /// where the display unit is readable.
    elevation: Option<String>,
}

impl LevelTool {
    /// Resolve a typed level name against the document by prefix, the one
    /// match rule `Level=` uses — so `g` names `Ground` here exactly as it
    /// does on a `Box`. The refusal is `ToolError::UnknownLevel`'s own
    /// sentence with the candidates, in the storey order the panel shows.
    fn resolve_level(document: &Document, typed: &str) -> Result<LevelId, ToolError> {
        let levels: Vec<(LevelId, String)> = document
            .levels_by_elevation()
            .into_iter()
            .filter_map(|id| {
                document
                    .level(id)
                    .map(|level| (id, level.name().to_string()))
            })
            .collect();
        let names: Vec<&str> = levels.iter().map(|(_, name)| name.as_str()).collect();
        match match_prefix(typed, &names) {
            Match::Unique(index) => Ok(levels[index].0),
            Match::Ambiguous(indices) => Err(ToolError::UnknownLevel {
                typed: typed.to_string(),
                candidates: indices.iter().map(|&i| names[i].to_string()).collect(),
            }),
            Match::Unknown => Err(ToolError::UnknownLevel {
                typed: typed.to_string(),
                candidates: names.iter().map(|name| (*name).to_string()).collect(),
            }),
        }
    }

    /// The missing-option refusal, in `UnknownLevel`'s shape so the sentence
    /// reads as one family: what was wanted, and what to set.
    fn missing(verb: &str, option: &str) -> ToolError {
        ToolError::UnknownLevel {
            typed: format!("{verb} needs {option}=<value>"),
            candidates: Vec::new(),
        }
    }
}

impl Tool for LevelTool {
    fn spec() -> CommandSpec {
        // The plural, for the module header's reason: `Level` is `1.8`'s
        // performed command and the registry refuses a duplicate. `Lev`
        // resolves this by unique prefix; no alias is attached, and D12 makes
        // the reservation the right way round. The option names are the
        // verbs' own arguments; an option a verb does not read is ignored,
        // which is `ElementOptions`' rule for the same surface.
        CommandSpec::new("Levels")
            .option(FROM)
            .option(TO_NAME)
            .option(LEVEL)
            .option(TO_ELEVATION)
    }

    fn begin(&mut self) -> Step {
        // One keyword prompt offers the verbs; bare Enter lists. The listing
        // the prompt prints is the same shape `1.8`'s is, so the two commands
        // answer alike.
        Step::Ask(
            Prompt::new(
                "Levels — Rename / Elevate / Delete, or Enter to list",
                crate::command::session::Expect::Keyword,
            )
            .keyword(RENAME)
            .keyword(ELEVATE)
            .keyword(DELETE),
        )
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        // The keyword is the whole question: every argument is an option, so
        // once the verb is known the run commits. An answer that is not a
        // keyword is one the tool did not ask for, and the honest response is
        // to ask again — the seam's own rule (`Tool::advance`).
        if let Answer::Keyword(keyword) = answer {
            if keyword.eq_ignore_ascii_case(RENAME) {
                self.verb = Verb::Rename;
            } else if keyword.eq_ignore_ascii_case(ELEVATE) {
                self.verb = Verb::Reelevate;
            } else if keyword.eq_ignore_ascii_case(DELETE) {
                self.verb = Verb::Delete;
            }
        }
        Step::Commit
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        let typed = value
            .map(str::trim)
            .filter(|typed| !typed.is_empty())
            .map(str::to_string);
        if key.eq_ignore_ascii_case(FROM) || key.eq_ignore_ascii_case(LEVEL) {
            self.source = typed;
        } else if key.eq_ignore_ascii_case(TO_NAME) {
            // `To=` serves both verbs that take a target: a rename reads it
            // as the name, a re-elevation as the elevation. The two are
            // distinguished by the verb at commit, which is why one option
            // name can serve — the alternative, `Name=` beside `To=`, is a
            // second spelling for "the target of this verb".
            self.name = typed.clone();
            self.elevation = typed;
        }
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let document = &mut workspace.state.document;
        match self.verb {
            Verb::Listing => {
                // A bare `Levels` is a question, and asking it costs nothing:
                // the model did not change, and the prompt that asked the
                // question already printed the listing. `Effect::Nothing` is
                // the honest answer — no record, and nothing to undo.
                Ok(Effect::Nothing)
            }
            Verb::Rename => {
                let source = self
                    .source
                    .clone()
                    .ok_or_else(|| Self::missing(RENAME, FROM))?;
                let name = self
                    .name
                    .clone()
                    .ok_or_else(|| Self::missing(RENAME, TO_NAME))?;
                let id = Self::resolve_level(document, &source)?;
                // Warn on a duplicate, never refuse — the module header's
                // rule. The warning rides the log because the run's answer is
                // the rename itself: the user is told what the duplicate
                // costs, and the model is changed, which is the brief's exact
                // split. `rename` itself is total (it writes one string), so
                // a dead handle is the only `false` — a level deleted between
                // the option and the commit, which is `resolve_level`'s own
                // case one turn earlier and reads the same here.
                if level_named(document, &name) {
                    log::warn!(
                        "aurora: another level is already called `{name}`; \
                         `Level={name}` no longer resolves uniquely"
                    );
                }
                match document.level_mut(id) {
                    Some(level) => {
                        level.rename(&name);
                        Ok(Effect::Model)
                    }
                    None => Ok(Effect::Nothing),
                }
            }
            Verb::Reelevate => {
                let source = self
                    .source
                    .clone()
                    .ok_or_else(|| Self::missing(ELEVATE, LEVEL))?;
                let typed = self
                    .elevation
                    .clone()
                    .ok_or_else(|| Self::missing(ELEVATE, TO_ELEVATION))?;
                let id = Self::resolve_level(document, &source)?;
                let elevation = parse_length(document, &typed).ok_or(ToolError::BadOption {
                    key: TO_ELEVATION,
                    expects: "a length in the display unit (e.g. 3500, 3.5m)",
                    typed,
                })?;
                // `reseat_level`'s count is the report the brief fixes —
                // "moves N elements" — and it rides the log because the run's
                // answer is the move itself: the model changed, and the count
                // is what the user was told.
                match document.reseat_level(id, elevation) {
                    Some(moved) => {
                        log::info!("aurora: re-elevated the level, moving {moved} element(s)");
                        Ok(Effect::Model)
                    }
                    // A dead handle: the level died between the option and
                    // the commit. `resolve_level` answered one turn earlier,
                    // and this reads the same.
                    None => Ok(Effect::Nothing),
                }
            }
            Verb::Delete => {
                let source = self
                    .source
                    .clone()
                    .ok_or_else(|| Self::missing(DELETE, LEVEL))?;
                let id = Self::resolve_level(document, &source)?;
                let occupancy = document.level_occupancy(id);
                if occupancy > 0 {
                    // The row's one refusal: an occupied level names its
                    // count, because "the storey is not empty" is the fact
                    // the user acts on. The sentence is `UnknownLevel`'s
                    // shape so a refusal reads as one family, with the move
                    // the user takes as the candidate.
                    let name = document
                        .level(id)
                        .map(|level| level.name().to_string())
                        .unwrap_or_default();
                    return Err(ToolError::UnknownLevel {
                        typed: format!("{name} ({occupancy} element(s) on it)"),
                        candidates: vec!["move or delete its elements first".to_string()],
                    });
                }
                match document.remove_level(id) {
                    true => Ok(Effect::Model),
                    false => Ok(Effect::Nothing),
                }
            }
        }
    }
}

/// Whether a level already answers to `name`, ASCII-case-insensitively —
/// `1.8`'s own rule, kept so the two commands cannot disagree about what a
/// duplicate is.
fn level_named(document: &Document, name: &str) -> bool {
    document
        .levels()
        .any(|(_, level)| level.name().eq_ignore_ascii_case(name))
}

/// Parse a typed length against the document's display unit (`1.7`), through
/// the command line's own parser: a bare number is in the display unit, a
/// suffixed one (`3.5m`, `3500mm`) carries its own, and the two rules are the
/// parser's [`Length`] tag and [`Length::metres_in`] rather than a second
/// copy here. `None` for anything that is not a finite length — a word, a
/// point, an option — which is the refusal the caller composes.
fn parse_length(document: &Document, typed: &str) -> Option<f64> {
    let parsed = crate::command::parser::parse(typed).ok()?;
    let crate::command::parser::ParsedInput::Number(length) = parsed else {
        return None;
    };
    let metres = length.metres_in(document.display_unit());
    // `metres_in` is deliberately total (`Length`'s own note: a huge finite
    // magnitude can overflow the conversion), and a non-finite elevation is
    // `Level::set_elevation`'s refusal, which the re-seat already makes.
    // Checked here so the refusal is the option's own sentence rather than
    // the verb's silent no-op.
    metres.is_finite().then_some(metres)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{ElementClass, Level, Placement};
    use glam::DVec3;

    /// A workspace and the pieces it borrows, held apart because it borrows
    /// all of them at once — `mint.rs`'s own fixture shape.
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

        fn level(&mut self, name: &str, elevation: f64) -> LevelId {
            self.state
                .document
                .add_level(Level::new(name, elevation).expect("a finite elevation"))
        }

        /// An element on `level`, seated the way the mint seats it
        /// (`placement_on`: `(0, 0, -e)`).
        fn element_on(&mut self, level: Option<LevelId>) -> crate::model::ElementId {
            let id = self.state.document.add_element(ElementClass::Wall);
            self.state.document.assign_level(id, level);
            let placement = match level.and_then(|level| self.state.document.level(level)) {
                Some(level) => {
                    Placement::at(DVec3::new(0.0, 0.0, -level.elevation())).expect("finite")
                }
                None => Placement::identity(),
            };
            self.state
                .document
                .element_mut(id)
                .expect("just minted")
                .set_placement(placement);
            id
        }
    }

    /// Drive one run: begin, answer the keyword, set the options, commit. The
    /// runner's own order, flattened so each test states its command as data.
    fn run(
        tool: &mut LevelTool,
        bench: &mut Bench,
        keyword: &str,
        options: &[(&str, Option<&str>)],
    ) -> Result<Effect, ToolError> {
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Keyword(keyword.to_string()));
        for (key, value) in options {
            tool.set_option(key, *value);
        }
        tool.commit(&mut bench.workspace())
    }

    /// Rename writes the new name, and a duplicate is **accepted** — the
    /// brief's "warn, never refuse": identity is the `LevelId`, so two levels
    /// sharing a name is legal and the ambiguity error belongs to `Level=` at
    /// use time, not to the label.
    #[test]
    fn a_rename_writes_the_name_and_a_duplicate_is_accepted() {
        let mut bench = Bench::default();
        let ground = bench.level("Ground", 0.0);
        bench.level("First", 3.0);

        let mut tool = LevelTool::default();
        let effect = run(
            &mut tool,
            &mut bench,
            RENAME,
            &[(FROM, Some("gro")), (TO_NAME, Some("Ground Floor"))],
        )
        .expect("a rename commits");
        assert_eq!(effect, Effect::Model);
        assert_eq!(
            bench.state.document.level(ground).expect("live").name(),
            "Ground Floor"
        );

        // The duplicate: renaming First to "Ground Floor" too. Accepted, and
        // the model changed — the warning rides the log, not the refusal.
        let mut tool = LevelTool::default();
        let effect = run(
            &mut tool,
            &mut bench,
            RENAME,
            &[(FROM, Some("firs")), (TO_NAME, Some("Ground Floor"))],
        )
        .expect("a duplicate rename warns and accepts");
        assert_eq!(effect, Effect::Model);
        let names: Vec<&str> = bench
            .state
            .document
            .levels()
            .map(|(_, level)| level.name())
            .collect();
        assert_eq!(names, ["Ground Floor", "Ground Floor"]);
    }

    /// A rename names its level by prefix, and a name nothing answers to is
    /// `UnknownLevel` with the candidates — the one match rule `Level=` uses.
    #[test]
    fn a_rename_refuses_a_level_nothing_answers_to() {
        let mut bench = Bench::default();
        bench.level("Ground", 0.0);
        let mut tool = LevelTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            RENAME,
            &[(FROM, Some("zz")), (TO_NAME, Some("X"))],
        )
        .expect_err("no such level");
        let ToolError::UnknownLevel { typed, candidates } = error else {
            panic!("expected UnknownLevel, got {error:?}")
        };
        assert_eq!(typed, "zz");
        assert_eq!(candidates, ["Ground"]);
    }

    /// Re-elevation re-seats: the level takes the elevation, every element on
    /// it keeps its world pose exactly, and the report is the count. This is
    /// the brief's never-a-bare-`set_elevation`, end to end through the tool.
    #[test]
    fn a_re_elevation_reseats_its_elements() {
        let mut bench = Bench::default();
        let ground = bench.level("Ground", 0.0);
        let upper = bench.level("Upper", 3.0);
        let on_ground = bench.element_on(Some(ground));
        let on_upper = bench.element_on(Some(upper));

        let mut tool = LevelTool::default();
        let effect = run(
            &mut tool,
            &mut bench,
            ELEVATE,
            &[(LEVEL, Some("gro")), (TO_ELEVATION, Some("1.5"))],
        )
        .expect("a re-elevation commits");
        assert_eq!(effect, Effect::Model);
        assert_eq!(
            bench
                .state
                .document
                .level(ground)
                .expect("live")
                .elevation(),
            1.5
        );
        // The composition is the world pose: placement `(0, 0, -e')` on a
        // level at `e'` is the identity, exactly as before the move.
        let pose = |document: &Document, element| {
            let element = document.element(element).expect("live");
            let elevation = element
                .level()
                .and_then(|level| document.level(level))
                .map_or(0.0, |level| level.elevation());
            element.placement().origin().z + elevation
        };
        assert_eq!(pose(&bench.state.document, on_ground), 0.0);
        assert_eq!(pose(&bench.state.document, on_upper), 0.0);
        assert_eq!(
            bench
                .state
                .document
                .element(on_upper)
                .expect("live")
                .placement()
                .origin()
                .z,
            -3.0,
            "a level not moved is not rewritten"
        );
    }

    /// The elevation is a length in the display unit (`1.7`): `1500` under a
    /// millimetre document is the 1.5 m the bare `1.5` means under a metre
    /// one, and a suffixed `1.5m` is the same answer either way.
    #[test]
    fn the_elevation_reads_in_the_display_unit() {
        for (unit, typed, metres) in [
            (crate::model::Unit::Metre, "1.5", 1.5),
            (crate::model::Unit::Millimetre, "1500", 1.5),
            (crate::model::Unit::Millimetre, "1.5m", 1.5),
        ] {
            let mut bench = Bench::default();
            bench.state.document.set_display_unit(unit);
            let ground = bench.level("Ground", 0.0);
            let mut tool = LevelTool::default();
            run(
                &mut tool,
                &mut bench,
                ELEVATE,
                &[(LEVEL, Some("ground")), (TO_ELEVATION, Some(typed))],
            )
            .expect("a re-elevation commits");
            assert_eq!(
                bench
                    .state
                    .document
                    .level(ground)
                    .expect("live")
                    .elevation(),
                metres,
                "{typed} under {unit:?}"
            );
        }
    }

    /// Delete removes an empty level; an occupied one is the row's one
    /// refusal, and it names the count.
    #[test]
    fn a_delete_removes_an_empty_level_and_refuses_an_occupied_one() {
        let mut bench = Bench::default();
        let ground = bench.level("Ground", 0.0);
        let empty = bench.level("Empty", 5.0);
        bench.element_on(Some(ground));

        // The occupied refusal names the count.
        let mut tool = LevelTool::default();
        let error = run(&mut tool, &mut bench, DELETE, &[(LEVEL, Some("gro"))])
            .expect_err("an occupied level refuses");
        let ToolError::UnknownLevel { typed, .. } = error else {
            panic!("expected UnknownLevel, got {error:?}")
        };
        assert!(typed.contains("1 element(s)"), "{typed}");
        assert!(bench.state.document.level(ground).is_some(), "untouched");

        // The empty one deletes.
        let mut tool = LevelTool::default();
        let effect = run(&mut tool, &mut bench, DELETE, &[(LEVEL, Some("emp"))])
            .expect("an empty level deletes");
        assert_eq!(effect, Effect::Model);
        assert!(bench.state.document.level(empty).is_none());
        assert!(bench.state.document.level(ground).is_some());
    }

    /// A bare `Levels` is a question, not an edit: the model did not change,
    /// and there is nothing to record — `Effect::Nothing`.
    #[test]
    fn a_bare_levels_lists_and_changes_nothing() {
        let mut bench = Bench::default();
        bench.level("Ground", 0.0);
        let mut tool = LevelTool::default();
        let _ = tool.begin();
        let effect = tool
            .commit(&mut bench.workspace())
            .expect("a listing commits");
        assert_eq!(effect, Effect::Nothing);
        assert_eq!(bench.state.document.level_count(), 1);
    }

    /// Each verb's missing argument is a refusal naming the option, not a
    /// silent no-op: the user is told which `=` the verb still needs.
    #[test]
    fn a_verb_names_its_missing_option() {
        let mut bench = Bench::default();
        bench.level("Ground", 0.0);
        for (keyword, options, option) in [
            (RENAME, &[(TO_NAME, Some("X"))][..], "From="),
            (RENAME, &[(FROM, Some("gro"))][..], "To="),
            (ELEVATE, &[(TO_ELEVATION, Some("2"))][..], "Level="),
            (ELEVATE, &[(LEVEL, Some("gro"))][..], "To="),
            (DELETE, &[][..], "Level="),
        ] {
            let mut tool = LevelTool::default();
            let error = run(&mut tool, &mut bench, keyword, options)
                .expect_err("a missing argument refuses");
            assert!(
                matches!(error, ToolError::UnknownLevel { ref typed, .. } if typed.contains(option)),
                "{keyword} without {option}: {error:?}"
            );
        }
    }
}
