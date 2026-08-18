//! `RecipeEdit` — the typed twin of the ObjectPanel's parametric edit
//! (task `TOOL-448`). The panel's one write path — select a derived element,
//! retype its height, commit — rebuilds through
//! [`Document::replace_recipe`] as one undo record (`objects.rs`'
//! `set_recipe_sweep_z`). Until this command that edit was the one mutation
//! no script could spell: every other write the app makes is a typed command
//! already, and the committee's grammar freeze (`TOOL-297`) cannot ship while
//! a whole verb family lives only behind a pointer.
//!
//! # Why a tool, and why options rather than prompts
//!
//! The command is a **tool** for `4.6`'s reason, exactly as `SetProperty`
//! (`properties.rs`) is: the runner's one-undo-record-per-completed-command
//! rule then applies structurally (`command/tools/mod.rs`), so the edit is
//! exactly one Ctrl+Z. It is one-shot and options-driven — every argument an
//! option — so the command is scriptable and a mistyped argument is a refusal
//! the option itself names, the `Levels` edit verbs' pattern.
//!
//! The target is addressed by **`Name=`**, resolved by prefix against the
//! document's element names — the same `match_prefix` rule `SetProperty` and
//! `Level=` use — with the element's IFC class as the fallback label for an
//! unnamed one (the words `ObjectPanel` and `label_of` already show). Two
//! elements may share a name, so an ambiguous prefix is a refusal listing the
//! candidates, never a silent pick of the first.
//!
//! # The edit is the panel's, spelt
//!
//! The one recipe the app mints today sweeps straight along Z (`boxes.rs`'
//! `Parametric=` path), and the panel edits exactly the sweep vector's z —
//! the box's height. This command spells that same edit:
//!
//! | option | value |
//! | --- | --- |
//! | `Name=W1` | the derived element, by prefix |
//! | `Height=3.2` | the new sweep z, a length in the display unit (`1.7`), stored in metres (D8) |
//!
//! `Height=` parses through the command line's own parser and
//! [`Length::metres_in`](crate::command::parser::Length::metres_in)
//! (`properties.rs`' `parse_length` pattern), so `3500` under a millimetre
//! document is 3.5 m and storage is always metres. The sweep's x and y are
//! read back off the recipe the element carries, never retyped — the panel's
//! own rule, and the one that keeps a leaning-wall recipe (the reserved
//! extension) editable rather than silently re-erected.
//!
//! # The refusal is the model's, relayed
//!
//! [`Document::replace_recipe`] is total (`7.3`): a rebuild that does not
//! build leaves the element holding **both** the recipe and the solid it had,
//! byte-for-byte. So a refused edit records nothing and needs no undo — which
//! is why `commit` returns the [`RegenError`] whole rather than an
//! [`Effect`](super::Effect): the user reads "the rebuilt solid has N
//! defect(s)" and the element is untouched, the refusal's own shape. An
//! authored element is refused by name ([`RegenError::NotDerived`]'s
//! sentence), not guessed at — its geometry is the user's (D25), and a
//! parametric edit of it is a contradiction the command names rather than
//! performs.
//!
//! **D12 — the extensions are already on the board.** The full sweep vector
//! (x, y, z) arrives when the leaning wall does, as three option keys beside
//! `Height=`; a second recipe operation (`Recipe::revolution`, TOOL-155's
//! reserved sibling) spells its own parameters the same way. The row leaves
//! room by addressing the element the same `Name=` way every later edit verb
//! will, and by keeping the parameter surface open — a new slot is one option
//! key plus one write to the recipe, never a second addressing scheme.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::{match_prefix, CommandSpec, Match};
use crate::command::session::Answer;
use crate::model::{Document, ElementId, Recipe};

/// The option naming the target element, resolved by prefix against element
/// names (with the IFC class as an unnamed element's label).
const NAME: &str = "Name";
/// The option carrying the new sweep z — the box's height, the one parameter
/// the panel edits today. A length in the display unit.
const HEIGHT: &str = "Height";

/// One run of the `RecipeEdit` command: every argument an option, captured as
/// it is set.
///
/// Captured at `set_option`, never read back at commit — `Session::finish`
/// takes the active command and its options with it, which is the trap
/// [`ElementOptions`](super::mint::ElementOptions) exists for and the
/// `Levels` tool's capture follows. Each value is kept **as typed**, and each
/// is resolved at commit against the live document: the element by prefix,
/// the length by the display-unit conversion, so a document changed between
/// the option and the commit is answered against what is actually there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecipeEditTool {
    /// `Name=`, as typed. `None` is the missing-option refusal.
    name: Option<String>,
    /// `Height=`, as typed; parsed at commit against the display unit.
    height: Option<String>,
}

impl RecipeEditTool {
    /// The missing-option refusal, in `UnknownClass`'s shape so a refusal
    /// reads as one family: what was wanted, and what to set.
    fn missing(option: &str) -> ToolError {
        ToolError::UnknownClass {
            typed: format!("RecipeEdit needs {option}=<value>"),
            candidates: Vec::new(),
        }
    }

    /// Resolve a typed element name against the document by prefix — the one
    /// match rule `SetProperty` uses (`properties.rs#resolve_element`), over
    /// the element names, with an unnamed element labelled by its IFC class
    /// exactly as `ObjectPanel` and `label_of` show it. The refusal lists the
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

    /// The new sweep z, parsed in the display unit to metres. `None` is the
    /// missing-option refusal; a non-finite or unparseable value is the
    /// option's own refusal.
    fn height(&self, document: &Document) -> Result<f64, ToolError> {
        let typed = self.height.clone().ok_or_else(|| Self::missing(HEIGHT))?;
        parse_length(document, &typed).ok_or(ToolError::BadOption {
            key: HEIGHT,
            expects: "a length in the display unit (e.g. 3500, 3.2m)",
            typed,
        })
    }
}

impl Tool for RecipeEditTool {
    fn spec() -> CommandSpec {
        // One-shot and options-driven, for the module header's reason: a
        // prompt cannot ask for free text (the element's name, the new
        // height), so every argument is an option. No alias: `R` reaches
        // nothing today and an alias once accepted cannot be withdrawn
        // (D12) — so the one that costs nothing is the one not taken.
        CommandSpec::new("RecipeEdit").option(NAME).option(HEIGHT)
    }

    fn begin(&mut self) -> Step {
        // A no-question command: every argument rides an option, so the run
        // commits immediately, exactly as `SetProperty` does once its options
        // are known. `Step::Commit` from `begin` is the session's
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
        // A bare `Key=` is "not set" for both options: an empty name is no
        // target, and an empty height is no edit. Last write wins, the
        // registry's rule for every option.
        if key.eq_ignore_ascii_case(NAME) {
            self.name = non_empty(value);
        } else if key.eq_ignore_ascii_case(HEIGHT) {
            self.height = non_empty(value);
        }
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let document = &mut workspace.state.document;
        let name = self.name.clone().ok_or_else(|| Self::missing(NAME))?;
        let z = self.height(document)?;
        let element = Self::resolve_element(document, &name)?;

        // The edit is the panel's, spelt: read the recipe the element
        // carries, change exactly its sweep z, and hand it back through the
        // one door that rebuilds under the same `ElementId`. `recipe()` is
        // `None` for an authored element, and the `replace_recipe` below
        // would refuse it `NotDerived` — but cloning here first lets the
        // refusal name what the element *is* rather than what it lacks, which
        // is the sentence a user who picked the wrong row acts on. The x and
        // y are read back, never retyped: the leaning wall is the reserved
        // extension, and re-erecting it to `[0, 0, z]` would be the silent
        // re-derivation this read-back exists to refuse.
        let Some(recipe) = document.element(element).and_then(|e| e.recipe()).cloned() else {
            // A dead handle, or an authored element with no recipe to edit.
            // The dead handle is ruled out by the resolution above; the
            // authored case is `NotDerived`'s sentence, which `replace_recipe`
            // gives for free — but only if it runs, and it cannot run on a
            // recipe that does not exist. Refuse by name.
            return Err(ToolError::Regen(crate::model::RegenError::NotDerived));
        };
        let mut sweep = recipe.sweep();
        sweep.z = z;
        let edited = Recipe::extrusion(recipe.feature(), recipe.profile(), sweep);
        match document.replace_recipe(element, edited, &mut workspace.state.topology) {
            Some(Ok(_)) => {
                // One undo record, the runner's structural rule: the rebuild
                // is a `Snapshot` change, so `Effect::Model` and the runner
                // records exactly once. The element's identity, name, level,
                // placement and properties are untouched — `7.3`'s whole
                // point — so nothing else is owed here.
                Ok(Effect::Model)
            }
            // `None` is a dead handle, ruled out by the resolution above;
            // `Some(Err(_))` is the rebuild's own refusal, relayed whole —
            // the element keeps the recipe and the solid it had (`7.3`'s
            // totality), so nothing was recorded and nothing needs undoing.
            Some(Err(error)) => Err(ToolError::Regen(error)),
            None => Err(ToolError::Regen(crate::model::RegenError::NotDerived)),
        }
    }
}

/// The trimmed option value, or `None` for a bare `Key=` or an all-blank one —
/// an empty name is no target and an empty height is no edit, for
/// `ElementOptions`' reading of a bare `Key=`.
fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|typed| !typed.is_empty())
        .map(str::to_string)
}

/// Parse a typed length against the document's display unit (`1.7`), through
/// the command line's own parser — `properties.rs`'s `parse_length`, copied
/// rather than shared because each tool's refusal is its own sentence. A bare
/// number is in the display unit, a suffixed one (`3.2m`, `3500mm`) carries
/// its own, and anything that is not a finite length is `None`, which the
/// caller turns into the option's refusal.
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
    use crate::model::{DrawnCurve, ElementClass, ProfileSource, Unit};
    use glam::DVec3;

    /// A workspace and the pieces it borrows, held apart because it borrows
    /// all of them at once — `properties.rs`'s own fixture shape.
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

        /// Mint a derived element carrying an extrusion recipe over a closed
        /// drawn curve, born holding its solid — the `Parametric=Yes` box's
        /// own state, built directly because the tool under test is the edit,
        /// not the mint. Returns the element id.
        fn derived_box(&mut self, name: Option<&str>, height: f64) -> ElementId {
            let recipe_feature = self.features.issue();
            let curve = DrawnCurve::closed_polyline(
                vec![
                    DVec3::new(0.0, 0.0, 0.0),
                    DVec3::new(1.0, 0.0, 0.0),
                    DVec3::new(1.0, 1.0, 0.0),
                    DVec3::new(0.0, 1.0, 0.0),
                ],
                self.state.document.tolerance(),
            )
            .expect("a closed unit square");
            let outer = self.state.document.add_curve(curve);
            let recipe = Recipe::extrusion(
                recipe_feature,
                ProfileSource::Curve { outer },
                DVec3::Z * height,
            );
            let id = self
                .state
                .document
                .add_derived_element(ElementClass::Wall, recipe);
            // Born holding the solid the recipe describes, exactly as
            // `boxes.rs#commit_parametric` leaves it: a rebuild at edit time
            // reads the profile off the document and re-sweeps it.
            let profile = crate::model::regen::profile_of(
                &self.state.document,
                self.state
                    .document
                    .element(id)
                    .expect("minted")
                    .recipe()
                    .expect("derived carries one")
                    .profile(),
            )
            .expect("the profile resolves");
            let solid = crate::kernel::ops::extrude::extrude(
                &mut self.state.topology,
                &profile,
                DVec3::Z * height,
                recipe_feature,
                self.state.document.tolerance(),
            )
            .expect("a unit square sweeps");
            self.state
                .document
                .element_mut(id)
                .expect("minted")
                .set_derived_solid(solid);
            if let Some(name) = name {
                self.state
                    .document
                    .element_mut(id)
                    .expect("minted")
                    .set_name(Some(name.to_string()));
            }
            id
        }

        /// An authored element — no recipe, geometry the user's own.
        fn authored(&mut self, name: Option<&str>) -> ElementId {
            let id = self.state.document.add_element(ElementClass::Wall);
            if let Some(name) = name {
                self.state
                    .document
                    .element_mut(id)
                    .expect("minted")
                    .set_name(Some(name.to_string()));
            }
            id
        }
    }

    /// Drive one run: set the options, commit. The command asks nothing, so
    /// the run is the options plus the commit.
    fn run(
        tool: &mut RecipeEditTool,
        bench: &mut Bench,
        options: &[(&str, Option<&str>)],
    ) -> Result<Effect, ToolError> {
        for (key, value) in options {
            tool.set_option(key, *value);
        }
        tool.commit(&mut bench.workspace())
    }

    /// The happy path: a derived box retyped taller rebuilds under the same
    /// id, records one undo record's worth of model change, and the new sweep
    /// z reads back off the recipe.
    #[test]
    fn a_recipe_edit_retypes_the_height_and_rebuilds_in_place() {
        let mut bench = Bench::default();
        let wall = bench.derived_box(Some("W1"), 3.0);
        let before_sweep = bench
            .state
            .document
            .element(wall)
            .expect("live")
            .recipe()
            .expect("derived")
            .sweep();
        assert_eq!(before_sweep.z, 3.0);

        let mut tool = RecipeEditTool::default();
        let effect = run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("W1")), (HEIGHT, Some("5"))],
        )
        .expect("an edit commits");
        assert_eq!(effect, Effect::Model);

        let element = bench.state.document.element(wall).expect("still live");
        assert_eq!(
            element.recipe().expect("still derived").sweep(),
            DVec3::Z * 5.0,
            "the sweep z is retyped; x and y are read back"
        );
        // Identity survives: the same id, the same name, the same class.
        assert_eq!(element.name(), Some("W1"));
        assert_eq!(element.class(), ElementClass::Wall);
        // And the solid actually rebuilt taller, not just the recipe.
        let solid = element.solid().expect("geometry");
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!(
            (volume - 5.0).abs() < 1e-6,
            "a 1x1 footprint swept 5 m is 5 m^3, got {volume}"
        );
    }

    /// The length is parsed in the display unit and stored in metres (D8),
    /// exactly as `SetProperty`'s `Length=` is.
    #[test]
    fn the_height_is_read_in_the_display_unit_and_stored_in_metres() {
        for (unit, typed, metres) in [
            (Unit::Metre, "3.5", 3.5),
            (Unit::Millimetre, "3500", 3.5),
            (Unit::Millimetre, "3.5m", 3.5),
        ] {
            let mut bench = Bench::default();
            bench.state.document.set_display_unit(unit);
            let wall = bench.derived_box(Some("W1"), 1.0);
            let mut tool = RecipeEditTool::default();
            run(
                &mut tool,
                &mut bench,
                &[(NAME, Some("W1")), (HEIGHT, Some(typed))],
            )
            .expect("a length commits");
            let sweep = bench
                .state
                .document
                .element(wall)
                .expect("live")
                .recipe()
                .expect("derived")
                .sweep();
            assert_eq!(sweep.z, metres, "{typed} under {unit:?}");
        }
    }

    /// The target is resolved by prefix, an unnamed element is labelled by
    /// its class, an unknown name refuses with the candidates, and an
    /// ambiguous prefix refuses naming what it could be — `SetProperty`'s
    /// four answers, spelt again.
    #[test]
    fn the_element_resolves_by_prefix_and_refusals_name_candidates() {
        let mut bench = Bench::default();
        let wall = bench.derived_box(Some("North Wall"), 3.0);
        let unnamed = bench.derived_box(None, 3.0);
        // A unique prefix resolves the named element.
        let mut tool = RecipeEditTool::default();
        run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("nor")), (HEIGHT, Some("4"))],
        )
        .expect("a prefix resolves");
        assert_eq!(
            bench
                .state
                .document
                .element(wall)
                .expect("live")
                .recipe()
                .expect("derived")
                .sweep()
                .z,
            4.0
        );
        // An unnamed element is addressed by its class word.
        let mut tool = RecipeEditTool::default();
        run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("IfcWall")), (HEIGHT, Some("6"))],
        )
        .expect("the class label resolves");
        assert_eq!(
            bench
                .state
                .document
                .element(unnamed)
                .expect("live")
                .recipe()
                .expect("derived")
                .sweep()
                .z,
            6.0
        );
        // An unknown name refuses with candidates.
        let mut tool = RecipeEditTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("zz")), (HEIGHT, Some("4"))],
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
        // An ambiguous prefix refuses naming both.
        let mut tool = RecipeEditTool::default();
        bench.derived_box(Some("North Wall 2"), 3.0);
        let error = run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("North")), (HEIGHT, Some("4"))],
        )
        .expect_err("two walls share the prefix");
        assert!(
            matches!(error, ToolError::UnknownClass { ref candidates, .. } if candidates.len() == 2),
            "{error:?}"
        );
    }

    /// An authored element is refused by name — its geometry is the user's
    /// (D25), and a parametric edit of it is a contradiction the command
    /// names rather than performs.
    #[test]
    fn an_authored_element_is_refused_not_derived() {
        let mut bench = Bench::default();
        bench.authored(Some("W1"));
        let mut tool = RecipeEditTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("W1")), (HEIGHT, Some("4"))],
        )
        .expect_err("an authored element has no recipe to edit");
        assert!(
            matches!(
                error,
                ToolError::Regen(crate::model::RegenError::NotDerived)
            ),
            "{error:?}"
        );
    }

    /// A rebuild that does not build leaves the element holding both the
    /// recipe and the solid it had — `7.3`'s totality, relayed. The height
    /// that refuses is a degenerate sweep: zero, which extrudes to nothing.
    #[test]
    fn a_refused_rebuild_restores_the_recipe_and_the_solid() {
        let mut bench = Bench::default();
        let wall = bench.derived_box(Some("W1"), 3.0);
        let before = bench.state.document.element(wall).expect("live").clone();

        let mut tool = RecipeEditTool::default();
        let error = run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("W1")), (HEIGHT, Some("0"))],
        )
        .expect_err("a zero sweep refuses");
        assert!(matches!(error, ToolError::Regen(_)), "{error:?}");

        let after = bench.state.document.element(wall).expect("still live");
        assert_eq!(after.recipe(), before.recipe(), "the recipe is restored");
        assert_eq!(after.solid(), before.solid(), "the solid is kept");
        assert_eq!(after, &before, "the element is byte-for-byte untouched");
    }

    /// Each missing argument is a refusal naming the option, not a silent
    /// no-op.
    #[test]
    fn a_missing_argument_names_its_option() {
        let mut bench = Bench::default();
        bench.derived_box(Some("W1"), 3.0);
        for (options, option) in [
            (&[(HEIGHT, Some("4"))][..], "Name="),
            (&[(NAME, Some("W1"))][..], "Height="),
        ] {
            let mut tool = RecipeEditTool::default();
            let error =
                run(&mut tool, &mut bench, options).expect_err("a missing argument refuses");
            assert!(
                matches!(error, ToolError::UnknownClass { ref typed, .. } if typed.contains(option)),
                "without {option}: {error:?}"
            );
        }
    }

    /// A non-finite or unparseable height is the option's own refusal, never
    /// a panic.
    #[test]
    fn a_bad_height_is_the_options_own_refusal() {
        let mut bench = Bench::default();
        bench.derived_box(Some("W1"), 3.0);
        for typed in ["abc", "NaN", "1e308km"] {
            let mut tool = RecipeEditTool::default();
            let error = run(
                &mut tool,
                &mut bench,
                &[(NAME, Some("W1")), (HEIGHT, Some(typed))],
            )
            .expect_err("a bad height refuses");
            assert!(
                matches!(error, ToolError::BadOption { key: HEIGHT, .. }),
                "{typed}: {error:?}"
            );
        }
    }

    /// A derived element the command did not touch is untouched — the edit
    /// names exactly one element, never a walk.
    #[test]
    fn only_the_named_element_is_rebuilt() {
        let mut bench = Bench::default();
        let wall = bench.derived_box(Some("W1"), 3.0);
        let other = bench.derived_box(Some("W2"), 7.0);
        let mut tool = RecipeEditTool::default();
        run(
            &mut tool,
            &mut bench,
            &[(NAME, Some("W1")), (HEIGHT, Some("5"))],
        )
        .expect("the named edit commits");
        assert_eq!(
            bench
                .state
                .document
                .element(wall)
                .expect("live")
                .recipe()
                .expect("derived")
                .sweep()
                .z,
            5.0
        );
        assert_eq!(
            bench
                .state
                .document
                .element(other)
                .expect("live")
                .recipe()
                .expect("derived")
                .sweep()
                .z,
            7.0,
            "W2 kept its own height"
        );
    }
}
