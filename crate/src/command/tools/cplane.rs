//! `CPlane` — the command that sets the construction plane everything else
//! draws on. Task `5.1`, and the first producer of [`Effect::Context`].
//!
//! The active plane has been *read* since `1.1` — by the parser's
//! [`Frame::Cplane`](crate::command::parser::Frame), by the acquisition loop,
//! by the constraints and by the pointer — and until this row nothing could
//! write it: [`Session::set_cplane`](crate::command::session::Session::set_cplane)
//! had no caller outside its own tests. This tool is that caller, through the
//! runner.
//!
//! # The six verbs
//!
//! | Keyword | What it does | Built by |
//! | --- | --- | --- |
//! | `World` | sets the world XY frame | [`CPlane::world`] |
//! | `ThreePoint` | sets a frame from origin, X direction, and the side Y falls on | [`CPlane::from_three_points`] |
//! | `Object` | sets the frame the selected object is defined in | its [`Placement`](crate::model::Placement) |
//! | `Elevation` | sets this plane, shifted along its own normal | [`CPlane::elevate`] |
//! | `Named` | sets a frame the document knows by name | [`Document::frame_named`](crate::model::Document::frame_named) |
//! | `Save` | **stores** the frame this run built — or the active plane when none — under `Name=` | [`Document::store_frame`](crate::model::Document::store_frame) |
//!
//! Six and no more, which is `AGENTS.md` invariant 8 applied to syntax:
//! accepting a form later is backwards-compatible and withdrawing one is not.
//! `Previous`, `Surface`, `View` and Rhino's rotation verbs are each additive —
//! a keyword here and an arm in `CPlaneTool::frame` — and none of them is what
//! this row is for.
//!
//! **`Save` is `5.5`'s addition, the producer `TOOL-106`'s store was built
//! for** — until this verb nothing in the app could put a frame into
//! [`Document::store_frame`], so the only named frames a user could reach were
//! the levels, which is the gap D83 named when it declined a store "nothing can
//! create". It stores **the plane the tool just described** — `CPlane
//! ThreePoint` … picks … `Save Name=Section A` keeps that section — and, when
//! this run described none, the **active** plane instead, so `CPlane Save
//! Name=…` alone keeps the plane the toolbar shows. Storing a frame is
//! **document** state, inside the undo [`Snapshot`](crate::command::history::Snapshot)
//! with everything else `Document::store_frame` holds, so this verb reports
//! [`Effect::Model`] where the other five report [`Effect::Context`]; a name a
//! **level** already holds is refused by name, because `named_frames` lists
//! levels first and the stored frame would be shadowed on lookup — and a name
//! another *stored* frame holds is a replacement, which is how "save over
//! Section A" reads.
//!
//! **`ThreePoint`, not Rhino's `3Point`**, for the reason
//! [`Circle`](super::Circle) gives: a bare word may not begin with a digit
//! (`command::parser::is_command_word`), so `3Point` would be a keyword nobody
//! could type.
//!
//! **`Named` takes its name from `Name=`, not from a prompt**, because a prompt
//! cannot ask for free text — [`Expect`] offers a point, a length or a keyword,
//! and a CPlane's name is none of the three. `Level`'s own `Name=` (`1.8`,
//! `wasm_api/commands.rs`) is the precedent and Rhino's idiom, so
//! `CPlane Name=Level 2` reads the way the rest of the command line does. A name
//! that resolves to nothing is refused with the names that would have worked,
//! the way [`ToolError::UnknownLevel`] answers a bad `Level=`.
//!
//! # What it deliberately does not do
//!
//! - **Setting a plane is not undoable, and that is D38's decision, not an
//!   omission.** The session's CPlane is outside the undo ring, so the five
//!   verbs that set it report [`Effect::Context`] and the runner takes no
//!   record — a `Ctrl+Z` after `CPlane World` undoes whatever was drawn
//!   *before* it, not the plane change. **`Save` is the exception that proves
//!   the split:** a stored frame is *document* state, not session context, so
//!   it reports [`Effect::Model`] and a `Ctrl+Z` withdraws the stored frame —
//!   while the active plane stays exactly where it was, which is also D38.
//! - **Nothing is drawn.** A CPlane you can set but cannot see is the correct
//!   output of this row: `5.3` makes the grid follow it and `5.4` labels it in
//!   the toolbar. Do not read the absence of a visible change as a broken
//!   command.
//! - **`Object` takes the selection, it does not pick.** A click while a command
//!   runs answers a point prompt, it does not select (`wasm_api/pointer.rs`), so
//!   there is no "pick an object" mode to fall into and guessing a subject is
//!   worse than refusing.
//! - **`Save` does not remove.** [`Document::remove_stored_frame`](crate::model::Document::remove_stored_frame)
//!   exists, but no verb here calls it: `5.5`'s brief leaves removing a stored
//!   frame explicitly deferred, and a `Remove` keyword is additive when a row
//!   wants it.

use super::{Effect, Selection, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Expect, Prompt};
use crate::cplane::CPlane;
use crate::model::ElementId;
use glam::DVec3;

/// The keyword that returns to the world XY frame.
const WORLD: &str = "World";

/// The keyword that reads three picks as origin, X direction and Y side.
///
/// Spelt as a word rather than as Rhino's `3Point`, for
/// [`Circle`](super::Circle)'s reason: a bare word may not begin with a digit,
/// so `3Point` would be a keyword nobody can type.
const THREE_POINT: &str = "ThreePoint";

/// The keyword that takes the frame of the selected object.
const OBJECT: &str = "Object";

/// The keyword that shifts the active plane along its own normal.
const ELEVATION: &str = "Elevation";

/// The keyword that restores a frame the document knows by name.
const NAMED: &str = "Named";

/// The keyword that stores a frame under `Name=` so `Named` can restore it.
///
/// `5.5`'s addition, and the verb the row's title settles. Rhino's own
/// `NamedCPlane` panel calls the same act **Save**, so the word reads the way
/// the rest of the command line does; what it stores is the frame this run
/// built, or the active plane when the run built none.
const SAVE: &str = "Save";

/// This command's one option: which named frame `Named` restores.
///
/// `pub(super)` because [`ToolError::UnknownFrame`]'s sentence names it — the
/// refusal has to tell the user the syntax that would have worked, and a
/// literal there would drift from the option actually registered.
pub(super) const NAME: &str = "Name";

/// How many picks `ThreePoint` needs.
const FRAME_PICKS: usize = 3;

/// Which of the six things this command does this run is taking.
///
/// `Unchosen` is the state the opening prompt is asked in, and it is a variant
/// rather than an `Option<Verb>` because it is what the tool *asks about*: the
/// prompt is a function of the verb, and a second layer of `Option` would put
/// the "no verb yet" case in two places that could disagree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Verb {
    /// Nothing chosen yet: the opening prompt is pending.
    #[default]
    Unchosen,
    /// `World`.
    World,
    /// `ThreePoint`.
    ThreePoint,
    /// `Object`.
    Object,
    /// `Elevation`.
    Elevation,
    /// `Named`.
    Named,
    /// `Save` — store a frame under `Name=` rather than set one.
    Save,
}

impl Verb {
    /// The verb a canonical keyword names, or `None` for a word this command
    /// does not answer to.
    ///
    /// The keyword arrives in the prompt's own spelling — the session resolves
    /// the abbreviation before it becomes an [`Answer`] — so this is an exact
    /// match and never a second prefix rule.
    fn from_keyword(keyword: &str) -> Option<Self> {
        match keyword {
            WORLD => Some(Self::World),
            THREE_POINT => Some(Self::ThreePoint),
            OBJECT => Some(Self::Object),
            ELEVATION => Some(Self::Elevation),
            NAMED => Some(Self::Named),
            SAVE => Some(Self::Save),
            _ => None,
        }
    }
}

/// Sets the session's construction plane, five ways.
///
/// `CPlaneTool` rather than `CPlane`, for [`BoxTool`](super::BoxTool)'s reason:
/// the type it builds is [`crate::cplane::CPlane`], and one name for both would
/// make every mention of either ambiguous in this module.
///
/// The state is the verb and whatever that verb still needs, which is also the
/// whole state machine — what it asks next is a function of those fields, so
/// there is no separate mode that could disagree with them ([`Line`](super::Line)
/// is the shape being followed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CPlaneTool {
    verb: Verb,
    /// The plane this run started on, handed over by the runner before
    /// [`Tool::begin`]. `Elevation` is measured from it; every other verb
    /// ignores it.
    active: CPlane,
    /// `ThreePoint`'s picks, in the order they were made.
    picks: Vec<DVec3>,
    /// `Elevation`'s distance along the active plane's normal, in metres.
    height: Option<f64>,
    /// `Named`'s name, and the name `Save` stores under, as `Name=` gave it,
    /// trimmed.
    name: Option<String>,
    /// The verb `Save` replaced, when it replaced one. `CPlane ThreePoint`
    /// … picks … `Save Name=Section A` stores the frame the *picks* described,
    /// and this is what remembers there were picks to describe one: `advance`
    /// overwrites `verb` on every keyword, so without it the prior verb's
    /// answer is unrecoverable at commit. `None` until a keyword overwrites a
    /// frame-describing verb; never `Save` itself, which is what makes the
    /// re-query in `described` total rather than recursive.
    prior: Option<Verb>,
    /// `Object`'s subject: the anchor of the selection this run started with —
    /// the object most recently picked, which is where the gumball sits
    /// (`wasm_api/pointer.rs#selected_elements` yields anchor first). Naming the
    /// anchor is what keeps this from silently taking one of N.
    anchor: Option<ElementId>,
    /// What [`Tool::commit`] built, for the runner to read back through
    /// [`Tool::context`]. Written at commit and never before: the frame is a
    /// function of the document, which a tool only sees when it commits.
    set: Option<CPlane>,
}

impl CPlaneTool {
    /// The prompt for whatever the chosen verb still needs, or `Commit` once it
    /// has everything.
    ///
    /// Used both to open the command and to re-ask after an answer the tool
    /// cannot use, so the two can never drift apart.
    fn next_step(&self) -> Step {
        match self.verb {
            Verb::Unchosen => Step::Ask(
                // No default keyword: Enter ends the command and changes
                // nothing, which is `Level`'s rule (`1.8`) and the reversible
                // direction — a default can be added later, and a default that
                // silently reset the plane could not be withdrawn (D12).
                Prompt::new("Construction plane", Expect::Keyword)
                    .keyword(WORLD)
                    .keyword(THREE_POINT)
                    .keyword(OBJECT)
                    .keyword(ELEVATION)
                    .keyword(NAMED)
                    .keyword(SAVE),
            ),
            Verb::ThreePoint => match self.picks.len() {
                0 => Step::Ask(Prompt::point("Origin of CPlane")),
                1 => Step::Ask(Prompt::point("X axis direction")),
                2 => Step::Ask(Prompt::point("Plane through point")),
                _ => Step::Commit,
            },
            Verb::Elevation => match self.height {
                // The unit is not named in the message, unlike `Level`'s
                // elevation prompt: the display unit is a `Document` fact and a
                // tool sees no document until it commits. `Expect::Number` still
                // reads the answer in it (`1.7`), so `3000` under a millimetre
                // document is 3 m here as everywhere else.
                None => Step::Ask(Prompt::number("Elevation")),
                Some(_) => Step::Commit,
            },
            Verb::World | Verb::Object | Verb::Named | Verb::Save => Step::Commit,
        }
    }

    /// The frame this run describes, or `None` when the command ended before it
    /// described one — or when it never meant to set one, which is `Save`.
    ///
    /// Split out of [`Tool::commit`] so that every verb's refusal is written
    /// beside its construction: each arm names the one thing that can go wrong
    /// with it, and the `None`s are all "Enter at a prompt", which is Rhino's
    /// way of ending a command and not an error.
    ///
    /// `described` rather than `frame` since `5.5`: `Save`'s arm *writes* a
    /// frame — into [`Document::store_frame`] — where the other five produce
    /// one for the session, so the old name would have had "the frame this run
    /// describes" answer a verb whose whole point is that the session's plane
    /// stays where it was.
    ///
    /// `prior` is the verb this run described a frame for *before* `Save`
    /// overwrote it, when there was one — see [`Tool::commit`], the only
    /// caller that passes `Some`. A parameter rather than a re-entrant call on
    /// `self.verb`, so the query stays a pure read of the tool's fields and
    /// "the verb `Save` replaced" can never itself be `Save` — which is what
    /// makes the match total rather than recursive.
    fn described(
        &self,
        workspace: &Workspace<'_>,
        prior: Option<Verb>,
    ) -> Result<Option<CPlane>, ToolError> {
        match prior.unwrap_or(self.verb) {
            // `Save` here would mean a prior verb WAS `Save` — impossible by
            // construction, since `advance` records a prior verb only when
            // `Save` overwrites a frame-describing one.
            Verb::Unchosen | Verb::Save => Ok(None),
            Verb::World => Ok(Some(CPlane::world())),
            Verb::ThreePoint => {
                let &[origin, along_x, side, ..] = self.picks.as_slice() else {
                    return Ok(None);
                };
                CPlane::from_three_points(origin, along_x, side, &workspace.tol)
                    .map(Some)
                    // The *decision* is the kernel's — `from_three_points`
                    // rejects on `Tolerance::parallel`, which is angular — and
                    // this measurement is for the sentence only. Computing it
                    // here rather than asking for it back is what keeps this
                    // from becoming a second, disagreeing collinearity test.
                    .ok_or_else(|| ToolError::NoFrameThrough {
                        deviation: deviation(origin, along_x, side),
                    })
            }
            Verb::Object => {
                let anchor = self.anchor.ok_or(ToolError::NothingSelected)?;
                let element = workspace
                    .state
                    .document
                    .element(anchor)
                    // Generational, so a selection that outlived its element —
                    // an undo taken between starting the command and answering
                    // it — resolves to nothing rather than to whatever took the
                    // slot (invariant 7).
                    .ok_or(ToolError::SelectedObjectGone)?;
                // D16 keeps a face-derived frame's own `u` axis so that "align
                // to Object" and "the CPlane of that object's face" agree. There
                // is no sub-object pick yet, so the object's frame is the whole
                // of what it means to align to it, and it is exactly what the
                // gumball's own "align to Object" reads
                // (`gumball.rs#Gumball::align_to`). A picked face refines this
                // arm the day faces are pickable, which is additive.
                Ok(Some(element.placement().frame()))
            }
            Verb::Elevation => match self.height {
                None => Ok(None),
                // Along the active plane's normal, not along world Z:
                // `CPlane::elevate` is the constructor and its docs are where
                // that reading is stated. `None` needs a coordinate past the
                // end of f64, which the prompt's own finiteness check cannot
                // catch because it does not know the origin being shifted.
                Some(height) => self
                    .active
                    .elevate(height)
                    .map(Some)
                    .ok_or(ToolError::ElevationOutOfRange { height }),
            },
            Verb::Named => {
                let typed = self.name.clone().unwrap_or_default();
                workspace
                    .state
                    .document
                    .frame_named(&typed)
                    .map(Some)
                    .ok_or_else(|| ToolError::UnknownFrame {
                        typed,
                        candidates: workspace
                            .state
                            .document
                            .named_frames()
                            .map(|(name, _)| name.to_owned())
                            .collect(),
                    })
            }
        }
    }
}

/// How far `side` lies from the line through `origin` and `along_x`, in metres.
///
/// A length, which is what a user can act on and what
/// [`Tolerance::linear`](crate::kernel::tol::Tolerance::linear) is measured in —
/// the bare cross product's magnitude is an area and would depend on how far
/// apart the picks happened to be. `0.0` when the first two picks are one point:
/// every line through that point and `side` then holds all three, which is the
/// honest measurement rather than a `NaN` in a sentence.
fn deviation(origin: DVec3, along_x: DVec3, side: DVec3) -> f64 {
    let axis = along_x - origin;
    let length = axis.length();
    if !(length.is_finite() && length > 0.0) {
        return 0.0;
    }
    let along = axis / length;
    let offset = side - origin;
    let across = (offset - along * offset.dot(along)).length();
    if across.is_finite() {
        across
    } else {
        0.0
    }
}

impl Tool for CPlaneTool {
    /// **No alias.** `Registry::resolve` prefix-matches, so `cp` reaches this
    /// command for as long as nothing else starts with `cp` — `c` is `Circle`'s
    /// exact alias and `co` is `Copy`'s unambiguous prefix. Per D12 the
    /// reservation is the right way round: an alias accepted once cannot be
    /// withdrawn.
    fn spec() -> CommandSpec {
        CommandSpec::new("CPlane").option(NAME)
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            // A keyword can only reach this command at the opening prompt — no
            // later prompt declares one — so it always names the verb, and
            // setting it here rather than only while `Unchosen` is what makes
            // `Name=Level 2` followed by `World` mean `World`.
            Answer::Keyword(keyword) => {
                if let Some(verb) = Verb::from_keyword(keyword) {
                    // `Save` overwrites a verb that may already have described
                    // a frame — `CPlane ThreePoint … picks … Save` — and the
                    // store keeps THAT frame, so the verb it replaced is
                    // recorded before it is gone. Once a prior verb exists it
                    // is not overwritten again: `ThreePoint … Save … World`
                    // still stores the three-point frame, the first
                    // description being the one the picks went into.
                    if verb == Verb::Save && self.prior.is_none() {
                        self.prior = Some(self.verb);
                    }
                    self.verb = verb;
                }
            }
            Answer::Point(point) => {
                if self.verb == Verb::ThreePoint && self.picks.len() < FRAME_PICKS {
                    self.picks.push(*point);
                }
            }
            Answer::Number(height) => {
                if self.verb == Verb::Elevation && self.height.is_none() {
                    self.height = Some(*height);
                }
            }
        }
        self.next_step()
    }

    /// `Name=<name>` — what `Named` restores, and what `Save` stores under.
    ///
    /// **Naming a frame, with no verb chosen yet, asks to STORE under that
    /// name**, so `CPlane` then `Name=Section A` then Enter keeps the active
    /// plane. Until `5.5` this asked to *restore* instead, because restore was
    /// the only thing a name could mean; that reading now goes through `Named`
    /// (`CPlane Named Name=Level 2`), which the same option still serves. The
    /// direction took the command's one option with it — there is no
    /// `SaveName=` to grow beside it — and it is the direction Rhino's
    /// `NamedCPlane` panel points, where the box a name is typed into is the
    /// one its **Save** button reads. A bare `Name=` (or one that is all
    /// blanks) is "you choose" rather than a name nobody can type — the
    /// reading `ElementOptions` gives a bare `Level=` and `App::new_level_name`
    /// gives a bare `Name=` — so it selects the verb and leaves the name
    /// unset, and `Save` then stores nothing, the way every unfinished verb
    /// sets nothing.
    fn set_option(&mut self, key: &str, value: Option<&str>) {
        if key != NAME {
            return;
        }
        self.name = value
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        if self.verb == Verb::Unchosen {
            self.verb = Verb::Save;
        }
    }

    fn set_selection(&mut self, selection: Selection<'_>) {
        // The anchor, and only the anchor: the elements arrive anchor first, so
        // this is the object the user picked last rather than one of N chosen by
        // position. Curves are ignored — a frame fitted to a drawn curve is a
        // different construction, and additive.
        self.anchor = selection.elements.first().copied();
    }

    fn set_context(&mut self, cplane: CPlane) {
        self.active = cplane;
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        if self.verb == Verb::Save {
            // No name at all is an unfinished command, not a store under an
            // empty name: it ends as `Nothing`, the way Enter at any other
            // verb's prompt does. Checked first, because an empty `typed`
            // collides with nothing and would otherwise read as "store the
            // active plane under nothing".
            let Some(name) = self.name.clone() else {
                return Ok(Effect::Nothing);
            };
            // A name a LEVEL holds is refused, by name: `named_frames` lists
            // the levels first, so a stored frame under the same name would
            // sit in the dropdown while every lookup resolved to the level —
            // a shadow the user has no way to see, let alone fix (D85 puts the
            // refusal here deliberately: at the model it would be a silent
            // drop, at the verb it is a sentence). A name another *stored*
            // frame holds is a replacement, not a collision: `store_frame`
            // hands back what it displaced, which is how "save over Section A"
            // reads.
            if workspace
                .state
                .document
                .levels()
                .any(|(_, level)| level.name() == name.as_str())
            {
                return Err(ToolError::FrameNameIsALevel { name });
            }
            // The frame this run described before `Save` was chosen, when it
            // described one (`CPlane ThreePoint … Save Name=Section A` keeps
            // the section); the ACTIVE plane `set_context` handed over when it
            // did not — the user is looking at it, and "save" keeps what is on
            // screen.
            let frame = self
                .described(workspace, self.prior)?
                .unwrap_or(self.active);
            // Storing is a document edit: the named frames live inside the
            // undo Snapshot (D83/D85), so this goes through the ordinary
            // `&mut Document` the workspace hands every other tool — and
            // reports `Model`, where the five verbs that move the session's
            // plane report `Context` (D38's split, stated at `Effect`).
            workspace.state.document.store_frame(name, frame);
            return Ok(Effect::Model);
        }
        let Some(frame) = self.described(workspace, None)? else {
            // Enter before the plane is described ends the command with the
            // plane unchanged, which is Rhino's behaviour and not an error to
            // report.
            return Ok(Effect::Nothing);
        };
        self.set = Some(frame);
        // `Context`, never `Model`: D38 keeps the session's CPlane outside the
        // undo ring, so recording here would push a snapshot identical to the
        // last one and cost the user a Ctrl+Z that appears to do nothing (D48).
        Ok(Effect::Context)
    }

    fn context(&self) -> Option<CPlane> {
        self.set
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::kernel::tol::Tolerance;
    use crate::model::{ElementClass, Level, Placement};

    /// A workspace with nothing in it, and the pieces to build one. Held apart
    /// from the `Workspace` itself because that borrows all of them.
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

        /// A level at `elevation`, which is also a named frame (`5.2`).
        fn with_level(mut self, name: &str, elevation: f64) -> Self {
            let level = Level::new(name, elevation).expect("a finite elevation");
            self.state.document.add_level(level);
            self
        }

        /// An element placed in `frame`, and the id naming it.
        fn place(&mut self, frame: CPlane) -> ElementId {
            let id = self.state.document.add_element(ElementClass::Wall);
            self.state
                .document
                .element_mut(id)
                .expect("the element just added")
                .set_placement(Placement::from_frame(frame));
            id
        }
    }

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn point(x: f64, y: f64, z: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, z))
    }

    fn keyword(word: &str) -> Answer {
        Answer::Keyword(word.to_string())
    }

    /// A tilted frame, so that "along the normal" and "along world Z" differ.
    fn tilted() -> CPlane {
        CPlane::new(
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 1.0),
            &tol(),
        )
        .expect("two independent directions")
    }

    /// The command, its option and every verb it offers — the list D12 makes
    /// binding, so a seventh keyword is a deliberate act rather than a slip.
    #[test]
    fn it_answers_to_the_rhino_name_and_offers_six_verbs() {
        let spec = CPlaneTool::spec();
        assert_eq!(spec.name(), "CPlane");
        assert_eq!(spec.options(), [NAME]);

        let mut tool = CPlaneTool::default();
        let Step::Ask(prompt) = tool.begin() else {
            panic!("the command opens by asking which plane");
        };
        assert_eq!(prompt.expect(), Expect::Keyword);
        assert_eq!(
            prompt.keywords(),
            [WORLD, THREE_POINT, OBJECT, ELEVATION, NAMED, SAVE]
        );
        assert_eq!(
            prompt.default_keyword(),
            None,
            "Enter ends the command rather than resetting the plane"
        );
    }

    /// Enter at the opening prompt changes nothing, and says so with the effect
    /// that takes no undo record.
    #[test]
    fn enter_at_the_opening_prompt_sets_no_plane() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(tool.context(), None, "nothing for the runner to apply");
    }

    #[test]
    fn world_sets_the_world_frame() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());

        assert_eq!(tool.advance(&keyword(WORLD)), Step::Commit);
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Context));
        assert_eq!(tool.context(), Some(CPlane::world()));
    }

    /// The three picks are origin, X direction and the side Y falls on — the
    /// reading `CPlane::from_three_points` documents, asserted here so the
    /// prompts and the constructor cannot drift apart.
    #[test]
    fn three_points_are_origin_x_direction_and_y_side() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();

        assert_eq!(
            tool.advance(&keyword(THREE_POINT)),
            Step::Ask(Prompt::point("Origin of CPlane"))
        );
        assert_eq!(
            tool.advance(&point(1.0, 1.0, 0.0)),
            Step::Ask(Prompt::point("X axis direction"))
        );
        assert_eq!(
            tool.advance(&point(2.0, 1.0, 0.0)),
            Step::Ask(Prompt::point("Plane through point"))
        );
        assert_eq!(tool.advance(&point(1.0, 3.0, 0.0)), Step::Commit);
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Context));

        let frame = tool.context().expect("a frame");
        assert_eq!(frame.origin(), DVec3::new(1.0, 1.0, 0.0));
        assert_eq!(frame.x_axis(), DVec3::X);
        assert_eq!(frame.y_axis(), DVec3::Y);
        assert_eq!(frame.z_axis(), DVec3::Z);
    }

    /// Three points on one line fix no plane, and the refusal carries the
    /// measurement the user can act on — `Circle`'s rule for `NoCircleThrough`.
    #[test]
    fn three_collinear_points_are_refused_with_the_distance_from_the_line() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.advance(&keyword(THREE_POINT));
        for x in [0.0, 1.0, 2.0] {
            tool.advance(&point(x, 0.0, 0.0));
        }

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::NoFrameThrough { deviation: 0.0 })
        );
        assert_eq!(tool.context(), None, "nothing to apply");
    }

    /// A repeated pick is the same refusal, measured as zero: the line through
    /// the remaining pair holds all three, and a `NaN` in the sentence would be
    /// a worse answer than the truth.
    #[test]
    fn a_repeated_pick_is_refused_with_a_zero_deviation() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.advance(&keyword(THREE_POINT));
        tool.advance(&point(4.0, 4.0, 4.0));
        tool.advance(&point(4.0, 4.0, 4.0));
        tool.advance(&point(9.0, 0.0, 0.0));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::NoFrameThrough { deviation: 0.0 })
        );
    }

    /// Enter part-way through the picks ends the command with the plane
    /// unchanged, at every count.
    #[test]
    fn an_unfinished_three_point_frame_sets_nothing() {
        let corners = [
            point(0.0, 0.0, 0.0),
            point(1.0, 0.0, 0.0),
            point(1.0, 1.0, 0.0),
        ];
        for picks in 0..FRAME_PICKS {
            let mut bench = Bench::default();
            let mut tool = CPlaneTool::default();
            tool.advance(&keyword(THREE_POINT));
            for corner in corners.iter().take(picks) {
                tool.advance(corner);
            }
            assert_eq!(
                tool.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(tool.context(), None, "{picks} pick(s)");
        }
    }

    /// `Elevation` moves the plane along **its own normal**, which is the whole
    /// reason it is measured from the plane the run started on: on a tilted
    /// frame, along-the-normal and along-world-Z are different points.
    #[test]
    fn elevation_shifts_the_active_plane_along_its_own_normal() {
        let mut bench = Bench::default();
        let active = tilted();
        let mut tool = CPlaneTool::default();
        tool.set_context(active);

        assert_eq!(
            tool.advance(&keyword(ELEVATION)),
            Step::Ask(Prompt::number("Elevation"))
        );
        assert_eq!(tool.advance(&Answer::Number(2.5)), Step::Commit);
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Context));

        let frame = tool.context().expect("a frame");
        assert_eq!(frame.origin(), active.origin() + active.z_axis() * 2.5);
        assert_eq!(frame.x_axis(), active.x_axis());
        assert_eq!(frame.y_axis(), active.y_axis());
        assert_ne!(
            frame.origin(),
            active.origin() + DVec3::Z * 2.5,
            "world Z is not the tilted plane's normal"
        );
    }

    /// The plane it elevates is the session's, not the world's: a second
    /// `CPlane Elevation` stacks on the first.
    #[test]
    fn elevation_is_measured_from_the_plane_the_run_started_on() {
        let mut bench = Bench::default();
        let mut first = CPlaneTool::default();
        first.set_context(CPlane::world());
        first.advance(&keyword(ELEVATION));
        first.advance(&Answer::Number(3.0));
        first.commit(&mut bench.workspace()).expect("a frame");
        let after = first.context().expect("a frame");

        let mut second = CPlaneTool::default();
        second.set_context(after);
        second.advance(&keyword(ELEVATION));
        second.advance(&Answer::Number(3.0));
        second.commit(&mut bench.workspace()).expect("a frame");

        assert_eq!(
            second.context().map(|frame| frame.origin()),
            Some(DVec3::new(0.0, 0.0, 6.0))
        );
    }

    /// An elevation that would put the origin past the end of f64 is refused
    /// rather than silently dropped. Unreachable from the command line at any
    /// scale anyone models at, and total because "cannot happen" is how a `NaN`
    /// gets into a frame.
    #[test]
    fn an_elevation_that_overflows_the_origin_is_refused() {
        let mut bench = Bench::default();
        let far = CPlane::world()
            .elevate(f64::MAX)
            .expect("the origin is still finite");
        let mut tool = CPlaneTool::default();
        tool.set_context(far);
        tool.advance(&keyword(ELEVATION));
        tool.advance(&Answer::Number(f64::MAX));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::ElevationOutOfRange { height: f64::MAX })
        );
    }

    /// `Object` takes the frame the selected element is defined in — the same
    /// frame the gumball aligns to, which is what D16 protects.
    #[test]
    fn object_takes_the_frame_of_the_selected_element() {
        let mut bench = Bench::default();
        let frame = tilted();
        let element = bench.place(frame);

        let mut tool = CPlaneTool::default();
        tool.set_selection(Selection {
            curves: &[],
            elements: &[element],
        });
        assert_eq!(tool.advance(&keyword(OBJECT)), Step::Commit);
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Context));
        assert_eq!(tool.context(), Some(frame));
    }

    /// With several selected it is the **anchor** — the element the selection
    /// yields first, which is the one the user picked last — never one of N by
    /// position.
    #[test]
    fn object_takes_the_anchor_of_the_selection() {
        let mut bench = Bench::default();
        let anchor = bench.place(tilted());
        let other = bench.place(CPlane::world());

        let mut tool = CPlaneTool::default();
        tool.set_selection(Selection {
            curves: &[],
            elements: &[anchor, other],
        });
        tool.advance(&keyword(OBJECT));
        tool.commit(&mut bench.workspace()).expect("a frame");

        assert_eq!(tool.context(), Some(tilted()));
    }

    /// Nothing selected, and nothing to derive a frame from: refused, with the
    /// sentence that says what to do about it.
    #[test]
    fn object_with_nothing_selected_is_refused() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.advance(&keyword(OBJECT));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::NothingSelected)
        );
    }

    /// The id is generational (invariant 7), so a selection that outlived its
    /// element resolves to nothing rather than to whatever took the slot.
    #[test]
    fn object_refuses_an_element_that_is_gone() {
        let mut bench = Bench::default();
        let element = bench.place(tilted());
        let mut tool = CPlaneTool::default();
        tool.set_selection(Selection {
            curves: &[],
            elements: &[element],
        });
        tool.advance(&keyword(OBJECT));

        bench.state.document.remove_element(element);
        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::SelectedObjectGone)
        );
    }

    /// `Name=` resolves through `5.2`'s one lookup, so every level is reachable
    /// as a CPlane with no second store to keep in step.
    #[test]
    fn named_restores_a_frame_the_document_knows() {
        let mut bench = Bench::default().with_level("Level 2", 3.25);
        let mut tool = CPlaneTool::default();
        tool.advance(&keyword(NAMED));
        tool.set_option(NAME, Some("Level 2"));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Context));
        assert_eq!(
            tool.context().map(|frame| frame.origin()),
            Some(DVec3::new(0.0, 0.0, 3.25))
        );
    }

    /// A name nothing answers to is refused with the names that would have
    /// worked — `Level=`'s rule (`ToolError::UnknownLevel`), which is what makes
    /// a mistyped name a question rather than a dead end.
    #[test]
    fn an_unknown_name_is_refused_with_the_candidates() {
        let mut bench = Bench::default()
            .with_level("Ground Floor", 0.0)
            .with_level("Level 2", 3.0);
        let mut tool = CPlaneTool::default();
        tool.advance(&keyword(NAMED));
        tool.set_option(NAME, Some("Roof"));

        let refused = tool.commit(&mut bench.workspace());
        let Err(ToolError::UnknownFrame { typed, candidates }) = refused else {
            panic!("expected an unknown-frame refusal, got {refused:?}");
        };
        assert_eq!(typed, "Roof");
        assert_eq!(candidates, ["Ground Floor", "Level 2"]);
    }

    /// `Named` with no name is the same refusal with nothing typed, which is
    /// what lets the sentence ask for the syntax instead of quoting an empty
    /// string back. A bare `Name=` reads as "you choose", so it lands here too.
    #[test]
    fn named_with_no_name_lists_what_the_document_has() {
        for value in [None, Some(""), Some("   ")] {
            let mut bench = Bench::default().with_level("Ground Floor", 0.0);
            let mut tool = CPlaneTool::default();
            tool.advance(&keyword(NAMED));
            tool.set_option(NAME, value);

            let refused = tool.commit(&mut bench.workspace());
            let Err(ToolError::UnknownFrame { typed, candidates }) = refused else {
                panic!("expected an unknown-frame refusal, got {refused:?}");
            };
            assert_eq!(typed, "", "{value:?}");
            assert_eq!(candidates, ["Ground Floor"], "{value:?}");
        }
    }

    /// A document with no levels has no named frames at all, and the refusal
    /// says so rather than offering an empty list — `5.2`'s note that the world
    /// frame is not an entry and `"World"` is not reserved.
    #[test]
    fn a_document_with_no_levels_says_it_has_no_named_frames() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.advance(&keyword(NAMED));
        tool.set_option(NAME, Some("World"));

        let refused = tool.commit(&mut bench.workspace());
        let Err(error @ ToolError::UnknownFrame { .. }) = refused else {
            panic!("expected an unknown-frame refusal, got {refused:?}");
        };
        assert!(error.to_string().contains("no named CPlanes"), "{error}");
    }

    /// `Save Name=` alone stores the **active** plane — the one the toolbar is
    /// showing — and reports `Model`, because a stored frame is document state
    /// inside the undo ring, not session context. The session's own plane does
    /// not move: saving is not setting.
    #[test]
    fn save_stores_the_active_plane_under_the_typed_name() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());
        tool.advance(&keyword(SAVE));
        tool.set_option(NAME, Some("Section A"));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert_eq!(
            bench.state.document.frame_named("Section A"),
            Some(tilted()),
            "the store now answers the name"
        );
        assert_eq!(tool.context(), None, "the active plane was not re-set");
    }

    /// The same store reached through `Name=` alone, the way `Named` already
    /// reads: `CPlane` then `Name=Section A` then Enter must not *restore* the
    /// name — which the one-option command would otherwise do, asking for a
    /// frame and being handed the syntax for making one.
    #[test]
    fn a_bare_name_stores_the_active_plane_too() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());
        tool.set_option(NAME, Some("Section A"));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert_eq!(
            bench.state.document.frame_named("Section A"),
            Some(tilted())
        );
    }

    /// `Save` chosen after another verb keeps THAT verb's plane: `CPlane
    /// ThreePoint` … picks … `Save Name=Section A` stores the section the
    /// picks described, which is the verb's whole reason to exist — a section
    /// plane is exactly a frame no level can hold.
    #[test]
    fn save_after_three_point_stores_the_frame_the_picks_described() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.set_context(CPlane::world());
        tool.advance(&keyword(THREE_POINT));
        tool.advance(&point(1.0, 1.0, 0.0));
        tool.advance(&point(1.0, 1.0, 5.0));
        tool.advance(&point(1.0, 3.0, 0.0));
        tool.advance(&keyword(SAVE));
        tool.set_option(NAME, Some("Section A"));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        let stored = bench
            .state
            .document
            .frame_named("Section A")
            .expect("the frame was stored");
        assert_eq!(stored.origin(), DVec3::new(1.0, 1.0, 0.0));
        assert_eq!(stored.x_axis(), DVec3::Z, "a vertical section, not a level");
        assert_eq!(tool.context(), None, "the session's plane was not set");
    }

    /// A name a **level** holds is refused, by name, and nothing is stored:
    /// `named_frames` lists levels first, so the stored frame would be
    /// shadowed on every lookup — invisible in effect while visible in the
    /// dropdown. The refusal is the sentence; a name another *stored* frame
    /// holds is a replacement and is NOT this error.
    #[test]
    fn save_refuses_a_name_a_level_holds_and_stores_nothing() {
        let mut bench = Bench::default().with_level("Level 2", 3.25);
        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());
        tool.advance(&keyword(SAVE));
        tool.set_option(NAME, Some("Level 2"));

        let refused = tool.commit(&mut bench.workspace());
        assert_eq!(
            refused,
            Err(ToolError::FrameNameIsALevel {
                name: "Level 2".to_string()
            })
        );
        assert_eq!(
            refused.unwrap_err().to_string(),
            "Level 2 is a level, and a level always wins its own name; pick another"
        );
        assert_eq!(
            bench.state.document.stored_frames().count(),
            0,
            "the refusal stored nothing"
        );
        assert_eq!(
            bench.state.document.frame_named("Level 2"),
            Some(Level::new("Level 2", 3.25).unwrap().frame()),
            "the name still resolves to the level, unshadowed"
        );
    }

    /// Storing over a name another *stored* frame holds is a replacement —
    /// `store_frame` hands back what it displaced — so "save over Section A"
    /// is how a stored plane is corrected, and the old frame is gone.
    #[test]
    fn save_over_a_stored_name_replaces_it() {
        let mut bench = Bench::default();
        bench
            .state
            .document
            .store_frame("Section A", CPlane::world());

        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());
        tool.advance(&keyword(SAVE));
        tool.set_option(NAME, Some("Section A"));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert_eq!(
            bench.state.document.frame_named("Section A"),
            Some(tilted()),
            "the replacement, not a duplicate and not the old frame"
        );
        assert_eq!(bench.state.document.stored_frames().count(), 1);
    }

    /// `Save` with no name stores nothing and ends with the plane unchanged —
    /// the same `Effect::Nothing` every other unfinished verb reports. (A name
    /// a level holds is still refused first: that is a mistake, not an
    /// omission.)
    #[test]
    fn save_with_no_name_stores_nothing() {
        let mut bench = Bench::default();
        let mut tool = CPlaneTool::default();
        tool.set_context(tilted());
        tool.advance(&keyword(SAVE));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(bench.state.document.stored_frames().count(), 0);
    }

    /// The one thing `5.1`'s shape had to change for: `Name=` typed *first*
    /// means "store under this name", never "restore this name" — the test
    /// that pinned the old reading now asserts its replacement. A keyword
    /// still overrides the option, later instruction winning.
    #[test]
    fn a_name_chooses_save_and_a_keyword_overrides_it() {
        let mut tool = CPlaneTool::default();
        tool.set_option(NAME, Some("Section A"));
        assert_eq!(tool.verb, Verb::Save);
        assert_eq!(tool.next_step(), Step::Commit);

        tool.advance(&keyword(WORLD));
        assert_eq!(
            tool.verb,
            Verb::World,
            "the keyword is the later instruction"
        );
    }

    /// An answer the tool did not ask for changes nothing and re-asks — the
    /// totality every tool owes the seam a click answers through.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut tool = CPlaneTool::default();
        let opening = tool.begin();
        assert_eq!(tool.advance(&point(1.0, 0.0, 0.0)), opening);
        assert_eq!(tool.advance(&Answer::Number(5.0)), opening);
        assert_eq!(tool.advance(&keyword("Surface")), opening);
        assert_eq!(tool, CPlaneTool::default(), "nothing was recorded");

        tool.advance(&keyword(ELEVATION));
        assert_eq!(
            tool.advance(&point(1.0, 0.0, 0.0)),
            Step::Ask(Prompt::number("Elevation"))
        );
        assert_eq!(tool.height, None);
    }

    /// The option this command does not have is ignored rather than guessed at:
    /// the registry refuses an unknown key before it reaches a tool, and the
    /// tool that trusted the key would be the one broken by a second option.
    #[test]
    fn an_option_this_command_does_not_declare_is_ignored() {
        let mut tool = CPlaneTool::default();
        tool.set_option("Level", Some("Ground Floor"));
        assert_eq!(tool, CPlaneTool::default());
    }
}
