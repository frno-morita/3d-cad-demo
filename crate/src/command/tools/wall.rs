//! `Wall` — a run of walls from one polyline's picks. Task `TOOL-214`.
//!
//! A wall is the commonest thing a plan drawing is made of, and until this row
//! the only way to mint one was `Box` (axis-aligned, world XY, one run per
//! command) with [`classify`](super::mint::classify) guessing `Wall` from the
//! shape — so the typed element the model carries was a side effect of a
//! heuristic (**D50**), and drawing a run of four walls was four commands.
//! This tool is the direct route: pick the wall's **axis** the way `Polyline`
//! picks corners, say the **width** and **height** and which side of the axis
//! the wall sits on, and each segment mints one [`ElementClass::Wall`] element
//! through [`mint_extrusion`] — the same minting path every typed element in
//! the document comes from, so level resolution and the `placement_on` frame
//! rule (D49) apply here unchanged and nowhere else.
//!
//! # The footprint is the axis, the width and the side
//!
//! One segment from `a` to `b` becomes a rectangle standing on the axis:
//! `length = |b - a|` long and `height` tall along the wall's **rise** —
//! the active CPlane's +Z, which is the world's up when the plane is upright
//! and a horizontal direction when it is not, so a wall drawn on a tilted
//! plane is a wall in that plane rather than a world-XY assumption with a
//! `z = 0` hardcode. The rectangle is then swept **through** by the width,
//! perpendicular to the section it spans. The axis's **left** side is the
//! cross axis of the same frame, so with the world's right-handed frame it is
//! the axis rotated a quarter-turn **anticlockwise**, and the three
//! justifications place the axis on the rectangle's centreline or on one of
//! its faces:
//!
//! | `Justify=` | the axis is |
//! | --- | --- |
//! | `Center` (default) | the centreline; the wall runs `width/2` each way |
//! | `Left` | the left face, walking from `a` to `b` |
//! | `Right` | the right face |
//!
//! `left-of-travel` is read in the frame's own axes, so the word means the
//! same thing on every CPlane, not only on the world's. Butt joints at
//! corners, deliberately: mitring wall joins is the parametric layer's job
//! (Phase 7), not a drawing command's.
//!
//! ## The mint is reached once, the sweep direction read from the geometry
//!
//! Every segment mints through [`mint_extrusion`], which sweeps along world
//! +Z — so on an upright CPlane the footprint is the wall's **plan** (axis ×
//! width) and the sweep is its height, exactly as `Box`'s is. On a tilted
//! plane the tool instead hands the mint the wall's **section** (axis ×
//! rise), and the sweep is then the width. The direction through is the
//! axis's **right** side (`dir × rise`), never its left, so that the
//! placement the element carries — the D49 frame rule, which the mint owns —
//! is the same placement a `Box` drawn on the same storey carries: the
//! level's elevation composed out along the world's Z, not a second
//! placement rule keyed on the wall's own rise. The two readings are the
//! same mint call with the rectangle walked the other way, which is the
//! whole of what "CPlane-based" costs here: the frame supplies the words,
//! never a second minting path.
//!
//! # The three answers, and why each arrives the way it does
//!
//! - **`Width=` and `Height=` are options**, parsed when typed and re-fused at
//!   commit. `Width=` defaults to 0.2 m and `Height=` to 3 m, so the command
//!   with nothing typed draws an ordinary 200 mm wall one storey tall. A
//!   number typed *at* the point prompt is aim-and-type (`1.10`'s reservation
//!   — a distance along the rubber band), which is exactly why these are
//!   options and not alternate prompts: `Width=0.3` and a 300 mm aimed pick
//!   stay two different sentences, the way Rhino's own `Wall` keeps them.
//! - **`Justify=` accepts its value two ways.** `Justify=Left` works because
//!   every option does; the brief's keyword path is the prompt keyword one
//!   (`session.rs`'s `answer_keyword` resolves a typed word against the
//!   pending prompt's keywords by prefix), so `Left`, `l`, `Right` and `Center`
//!   are also **prompt keywords**, answerable bare at the pick prompt and
//!   clickable as chips. One mechanism — prefix matching — serves both, and the
//!   keyword row is where a user who never reads a brief finds out the sides
//!   exist.
//!
//! All three are captured with `set_option` / `advance`, never read back at
//! commit: `Session::finish` takes the options with it, which is the trap
//! `3.2` documented and [`ElementOptions`](mint::ElementOptions) exists to
//! answer. `Class=` and `Level=` ride the same capture, so a `Wall` run can
//! still be classed otherwise or pinned to a storey by name.
//!
//! # Undo and refusal are the runner's, not this file's
//!
//! One `Wall` run mints N elements and takes **one** undo record, because the
//! whole run is one command and [`Effect::Model`] is reported once — a burst
//! of wall segments is one thing to take back, the same shape as `Polyline`'s
//! whole curve being one command's product. A segment the kernel refuses (a
//! repeated pick, a zero width) refuses the run and mints **nothing**: the
//! segments are collected and then minted in one pass, so there is no
//! half-drawn run to explain. A zero-length segment is refused by
//! [`DrawnCurve::polyline`]'s coincident-points rule rather than measured here
//! — the curve owns what makes a segment a segment, exactly as `Polyline`
//! already lets it.
//!
//! # What is deliberately not here
//!
//! - **Trim/Extend.** PLAN.md:1855-1860 names the pair and defers it "until
//!   wall tooling first wants them". This row is that want, and the claim
//!   report files it as its own row: a wall tool that cannot clean a
//!   T-junction is still the difference between four `Box` commands and one
//!   `Wall` run, and `Trim`/`Extend` over `DrawnCurve`s is curve work with its
//!   own acquisition (click the side to keep), not a wall option.
//! - **Wall-join mitring, curved axes, multi-storey sweeps.** The first is
//!   Phase 7's parametric layer; the second wants an arc segment type the
//!   polyline acquisition does not have; the third is a `Level=` question, not
//!   geometry.
//! - **An alias.** `Registry::resolve` prefix-matches, so `w`/`wa` reach `Wall`
//!   for as long as nothing else starts with one — the D12-safe direction:
//!   accepting `wa` later is backwards-compatible, withdrawing it is not.
//!
//! # D12 — the extension the minted element leaves room for
//!
//! The element is minted by the same [`mint_extrusion`] call as every other
//! typed element, so it carries what every element carries; nothing wall-shaped
//! is stored *on* it. The axis and width of the wall that produced it are
//! recoverable from the solid's own footprint — the footprint is a rectangle
//! whose short side is the width and whose centreline is the axis, both exact
//! for what this tool mints — so an `IfcWallStandardCase` switch (the IFC
//! entity carrying `Qto_WallBaseQuantities`, the takeoff consultants read) and
//! `TOOL-215`'s hosted openings (whose along-distance is the axis parameter)
//! are both additive readers of the geometry, not a schema change.
//!
//! The room left deliberately: if a later row wants the axis *recorded* rather
//! than recovered — a curved axis cannot be read back from a straight
//! footprint — that is a property-set entry or an `Element` field, both
//! additive. What this row refuses to do is mint through a side door:
//! `objects.rs`'s "Nothing else may call these" stays shut, and `Wall` reaches
//! the document through the one mint like every tool before it.

use super::mint::{mint_extrusion, ElementOptions};
use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::cplane::CPlane;
use crate::model::DrawnCurve;
use glam::DVec3;

/// The canonical name of the width option.
const WIDTH: &str = "Width";
/// The canonical name of the height option.
const HEIGHT: &str = "Height";
/// The canonical name of the justification option, whose values are also the
/// prompt keywords [`LEFT`], [`CENTER`] and [`RIGHT`].
const JUSTIFY: &str = "Justify";

/// The keyword placing the axis on the wall's left face, walking the segment.
const LEFT: &str = "Left";
/// The keyword placing the axis on the centreline — the default.
const CENTER: &str = "Center";
/// The keyword placing the axis on the wall's right face, walking the segment.
const RIGHT: &str = "Right";

/// The keyword that takes back the last corner — `Polyline`'s own, unchanged:
/// a wall run is a polyline acquisition, and its pick-undo means the same
/// thing here.
const UNDO: &str = "Undo";

/// The default width: a 200 mm wall, the ordinary answer when nothing is
/// typed. In metres, as every kernel length is.
const DEFAULT_WIDTH: f64 = 0.2;
/// The default height: one storey. In metres.
const DEFAULT_HEIGHT: f64 = 3.0;

/// Which side of the axis the wall body sits on, seen walking from each
/// segment's start to its end with the CPlane's normal up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Justify {
    /// The axis is the wall's left face; the body runs to the right.
    Left,
    /// The axis is the centreline; the body runs half the width each way.
    #[default]
    Center,
    /// The axis is the wall's right face; the body runs to the left.
    Right,
}

/// A `Width=` / `Height=` / `Justify=` value as typed, resolved at commit.
///
/// A parallel to [`ElementOptions`]'s `Override` in miniature, for values this
/// tool owns rather than shares: the typed string is held until commit, so a
/// typo is refused with the sentence every other refusal uses
/// ([`ToolError::BadOption`]) instead of failing at capture with a console
/// line nobody renders. Last write wins, which is the registry's rule for
/// every option.
#[derive(Clone, Debug, Default, PartialEq)]
struct WallOptions {
    width: Option<Result<f64, String>>,
    height: Option<Result<f64, String>>,
    justify: Option<Result<Justify, String>>,
    /// The shared `Class=` / `Level=` capture, which every minting tool
    /// accepts and only the shared type resolves.
    shared: ElementOptions,
}

impl WallOptions {
    /// Record one [`Reply::OptionSet`](crate::command::session::Reply::OptionSet)
    /// or prompt keyword. `key` is the registry's canonical spelling for an
    /// option and the prompt's for a keyword, so both compare whole words.
    fn set(&mut self, key: &str, value: Option<&str>) {
        if key.eq_ignore_ascii_case(WIDTH) {
            self.width = Some(parse_length(value));
        } else if key.eq_ignore_ascii_case(HEIGHT) {
            self.height = Some(parse_length(value));
        } else if key.eq_ignore_ascii_case(JUSTIFY) {
            self.justify = Some(parse_justify(value.unwrap_or("")));
        } else {
            self.shared.set(key, value);
        }
    }

    /// Record one prompt keyword — `Left`, `Center`, `Right` are values of
    /// `Justify=` answered bare; anything else is not this tool's word. The
    /// keyword arrives in the prompt's canonical spelling (the session
    /// resolved it by prefix), so it IS the value — the same instruction as
    /// `Justify=Left`, routed to the same capture.
    fn keyword(&mut self, keyword: &str) {
        if keyword.eq_ignore_ascii_case(LEFT)
            || keyword.eq_ignore_ascii_case(CENTER)
            || keyword.eq_ignore_ascii_case(RIGHT)
        {
            self.justify = Some(parse_justify(keyword));
        }
    }

    /// The width in metres, or the default. Refused once, with the option
    /// quoted — a refusal composed at capture would arrive before the tool
    /// has a prompt to say it under.
    fn width(&self) -> Result<f64, ToolError> {
        resolve(&self.width, WIDTH, DEFAULT_WIDTH)
    }

    /// The height in metres, or the default.
    fn height(&self) -> Result<f64, ToolError> {
        resolve(&self.height, HEIGHT, DEFAULT_HEIGHT)
    }

    /// The side the wall sits on, or the centreline.
    fn justify(&self) -> Result<Justify, ToolError> {
        let Some(recorded) = &self.justify else {
            return Ok(Justify::default());
        };
        recorded.clone().map_err(|typed| ToolError::BadOption {
            key: JUSTIFY,
            expects: "Left, Center or Right",
            typed,
        })
    }
}

/// One typed length: a finite, positive number of metres, or the string that
/// failed to be one, quoted back for the refusal.
fn parse_length(value: Option<&str>) -> Result<f64, String> {
    let text = value.unwrap_or("").trim();
    match text.parse::<f64>() {
        Ok(length) if length.is_finite() && length > 0.0 => Ok(length),
        _ => Err(text.to_string()),
    }
}

/// One typed side, resolved by prefix exactly as the session resolves prompt
/// keywords — `l` is `Left` here for the same reason it is `Left` there.
fn parse_justify(typed: &str) -> Result<Justify, String> {
    use crate::command::registry::{match_prefix, Match};
    let words = [LEFT, CENTER, RIGHT];
    match match_prefix(typed.trim(), &words) {
        Match::Unique(0) => Ok(Justify::Left),
        Match::Unique(1) => Ok(Justify::Center),
        Match::Unique(2) => Ok(Justify::Right),
        _ => Err(typed.trim().to_string()),
    }
}

/// The resolved value of a recorded length option, or the default when none
/// was typed.
fn resolve(
    recorded: &Option<Result<f64, String>>,
    key: &'static str,
    default: f64,
) -> Result<f64, ToolError> {
    match recorded {
        None => Ok(default),
        Some(Ok(length)) => Ok(*length),
        Some(Err(typed)) => Err(ToolError::BadOption {
            key,
            expects: "a positive length in metres",
            typed: typed.clone(),
        }),
    }
}

/// Draws a run of wall segments from the picks of one polyline acquisition.
///
/// The state is the corners so far, the three options as typed, and the plane
/// the runner pushed — and what the tool asks next is a function of the
/// corners, the same shape [`Polyline`](super::Polyline) takes, so there is
/// no mode field that could disagree with the picks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallTool {
    points: Vec<DVec3>,
    options: WallOptions,
    /// The session's construction plane when this run started, pushed by the
    /// runner before [`Tool::begin`]: the axis picks are already world points
    /// (the seam `3.2` drew resolves them), so the plane is read for its
    /// *frame* — the direction a wall rises along and the side words' meaning
    /// — never as a z = 0 the picks are projected onto.
    active: CPlane,
}

impl WallTool {
    /// The prompt for the next corner, carrying the side words and `Undo` —
    /// the whole affordance row of a wall run. Re-composed from the state
    /// each time, so the prompt and the tool's answers cannot drift apart.
    fn next_step(&self) -> Step {
        let message = match self.points.len() {
            0 => return Step::Ask(Prompt::point("Start of wall run")),
            1 => "End of wall segment",
            _ => "End of wall segment",
        };
        Step::Ask(
            Prompt::point(message)
                .keyword(LEFT)
                .keyword(CENTER)
                .keyword(RIGHT)
                .keyword(UNDO),
        )
    }

    /// The rectangle one segment mints, and the length it is swept by.
    ///
    /// Two readings of one wall, chosen by the frame [`segment_frame`] fixes:
    ///
    /// - **The axis is perpendicular to the rise** — every wall on an upright
    ///   CPlane. The rectangle is the wall's **plan**: axis × width, walked so
    ///   its normal is the rise, and `mint_extrusion`'s sweep is the height.
    ///   This is `Box`'s shape exactly, so the placement the mint computes is
    ///   the D49 frame a box on the same storey carries.
    /// - **The axis lies along the rise** — a segment picked up a tilted
    ///   plane's pole. The rectangle is the wall's **section**: axis ×
    ///   height, walked so its normal is the axis's **right** side
    ///   (`dir × rise`), and the sweep is the width through it. The right
    ///   side rather than the left, so the walk is anticlockwise about the
    ///   direction the mint sweeps and the wall lands to the left as named.
    ///
    /// `None` for a segment with no length: [`DrawnCurve::polyline`]'s
    /// coincident-points refusal names the pair, and the user already reads
    /// that sentence from `Polyline`.
    fn footprint(
        &self,
        a: DVec3,
        b: DVec3,
        width: f64,
        height: f64,
        justify: Justify,
    ) -> Option<([DVec3; 4], f64)> {
        let (rise, left) = segment_frame(&self.active, b - a)?;
        // The body's two faces as signed distances along `left`: the whole
        // width over the named side for `Left`/`Right`, half each way for
        // `Center` (so `Right` is the negative span).
        let (near, far) = match justify {
            Justify::Left => (0.0, width),
            Justify::Center => (-width / 2.0, width / 2.0),
            Justify::Right => (-width, 0.0),
        };
        let dir = (b - a).try_normalize()?;
        // Which reading the mint can carry: it sweeps along world +Z only,
        // so the plan reading exists exactly when the wall's rise IS the
        // world's vertical — an upright CPlane. Anything else takes the
        // section reading, where the sweep is the width and must therefore
        // run along the world's vertical too — which it does, because the
        // section's normal is `dir x rise` and a horizontal rise crossed
        // with a horizontal axis is vertical. (An axis that is itself
        // vertical keeps the plan reading: its rise is the world's, and the
        // wall lies down along the picks.)
        let upright = rise.dot(DVec3::Z).abs() > std::f64::consts::FRAC_1_SQRT_2;
        if upright {
            // The plan reading: the ring is the wall's plan — axis x width,
            // walked `a -> b -> out over -left` so the ring's normal IS the
            // rise (`dir x -left = rise` by segment_frame's right-handedness)
            // — and the sweep is the height, signed so an inverted plane
            // (rise = -Z) still sweeps toward its own normal.
            let right = -left;
            let sweep = height * rise.dot(DVec3::Z).signum();
            Some((
                [
                    a + right * (-near),
                    b + right * (-near),
                    b + right * (-far),
                    a + right * (-far),
                ],
                sweep,
            ))
        } else {
            // The section reading: the ring is the wall's section — axis x
            // height, walked `a -> b -> up the rise` so its normal is
            // `dir x rise`, the axis's RIGHT side — and the sweep is the
            // width through it, signed onto the vertical the normal already
            // points along. The body starts at its far face so the mint
            // lands it over the side the user named.
            let through = dir.cross(rise);
            let sweep = (far - near) * through.dot(DVec3::Z).signum();
            Some((
                [
                    a + left * far,
                    b + left * far,
                    b + left * far + rise * height,
                    a + left * far + rise * height,
                ],
                sweep,
            ))
        }
    }
}

impl Tool for WallTool {
    fn spec() -> CommandSpec {
        ElementOptions::declare(CommandSpec::new("Wall"))
            .option(WIDTH)
            .option(HEIGHT)
            .option(JUSTIFY)
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            Answer::Point(point) => self.points.push(*point),
            Answer::Keyword(keyword) if keyword == UNDO => {
                self.points.pop();
            }
            // A side word answers the *option*, not the prompt: the point the
            // prompt asked for is still wanted, so the run asks again with the
            // new side in force. This is the session's keyword path the brief
            // names: the word was resolved against this prompt's keywords by
            // prefix, and reaches here in the prompt's canonical spelling.
            Answer::Keyword(keyword) => self.options.keyword(keyword),
            // A bare number at a point prompt is aim-and-type (`1.10`) — a
            // distance along the rubber band's direction — and the session
            // resolves those into points before a tool sees them. One that
            // arrives anyway is not a width: the tool asked for a point.
            Answer::Number(_) => {}
        }
        self.next_step()
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        self.options.set(key, value);
    }

    fn set_context(&mut self, cplane: CPlane) {
        self.active = cplane;
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        if self.points.len() < 2 {
            // Enter at the first prompt ends the run with nothing drawn, which
            // is `Polyline`'s behaviour and not an error to report. A refused
            // option is also never reported here: with no segments there is
            // nothing for a width to describe.
            return Ok(Effect::Nothing);
        }
        // Resolved before anything is minted, exactly as `mint_extrusion`
        // resolves its own overrides first: a typo'd `Width=` must not leave
        // the run's first segments standing while the last one refuses.
        let width = self.options.width()?;
        let height = self.options.height()?;
        let justify = self.options.justify()?;
        // The corners are validated as one polyline before any mint: the
        // curve owns "what makes a segment a segment", and its refusal — a
        // repeated pick — is the same sentence `Polyline` gives for it.
        let corners = std::mem::take(&mut self.points);
        let axis = DrawnCurve::polyline(corners.clone(), &workspace.tol)?;
        let DrawnCurve::Polyline(axis) = axis;
        // Every segment must carry `Class=Wall` — including the option the
        // user did not type: `mint_extrusion` would `classify` the footprint
        // and a stubby segment could read as a `Column`-shaped `Generic`,
        // which is precisely the accidental-wall-by-heuristic dialect this row
        // exists to kill (D50, the brief's done-condition). The user's own
        // `Class=` still outranks: it is forwarded verbatim.
        let mut options = ElementOptions::default();
        if let Some(class) = self.options.shared.resolve_class()? {
            options.set(
                ElementOptions::CLASS,
                Some(super::mint::class_keyword(class)),
            );
        } else {
            options.set(ElementOptions::CLASS, Some("Wall"));
        }
        // The level is resolved once for the whole run: `mint_extrusion` owns
        // the resolution and the placement rule, and a wall run's segments all
        // sit on the same storey — re-resolving per segment could split the
        // run across storeys on a tie, which no pick of this tool can see.
        let level = self.options.shared.resolve_level(
            &workspace.state.document,
            base_of_run(axis.points(), height),
        )?;
        options.set(
            ElementOptions::LEVEL,
            level
                .and_then(|id| workspace.state.document.level(id))
                .map(|level| level.name()),
        );

        let mut minted = Vec::with_capacity(axis.points().len() - 1);
        for segment in axis.points().windows(2) {
            let Some((footprint, sweep)) =
                self.footprint(segment[0], segment[1], width, height, justify)
            else {
                continue; // unreachable: the curve refused a zero segment above
            };
            minted.push(mint_extrusion(workspace, &footprint, sweep, &options)?);
        }
        debug_assert_eq!(minted.len(), axis.points().len() - 1);
        Ok(Effect::Model)
    }
}

/// The lowest point the run's solids will occupy: the lowest corner, and the
/// far end of the sweep when the height goes downwards. The same rule
/// `mint::base_elevation` states, read over the whole run rather than per
/// segment, so one storey claim answers for every wall in it.
fn base_of_run(corners: &[DVec3], height: f64) -> f64 {
    let lowest = corners
        .iter()
        .map(|point| point.z)
        .fold(f64::INFINITY, f64::min);
    lowest.min(lowest + height)
}

/// The two frame words of one segment: the wall's **rise** and the axis's
/// **left** side.
///
/// Both are read in the plane's own axes, which is the whole of what
/// "CPlane-based" means here: the picks are world points already (the seam
/// `3.2` drew resolves them), so the plane is never a `z = 0` anything is
/// projected onto — it is the frame the words are read from.
///
/// - **The axis is perpendicular to the frame's normal** — every wall on an
///   upright CPlane, where "wall rises along the plane's +Z" is what the word
///   means. `rise = z_axis`, `left = rise × dir`, and `(dir, left, rise)` is
///   right-handed: `dir × left = rise`.
/// - **The axis lies along the normal** — a segment picked up the plane's own
///   pole, reachable on a tilted CPlane. `left` is then indeterminate from
///   `dir`; the frame's Y axis is the least surprising pick, and the rise is
///   the plane's normal either way — the wall lies down along the picks,
///   which is the only reading a vertical axis has, and is still minted
///   rather than refused with a puzzle nobody typed.
///
/// Both directions are returned rather than one computed from the other, so
/// the caller never re-derives a sign the frame already fixed.
fn segment_frame(plane: &CPlane, axis: DVec3) -> Option<(DVec3, DVec3)> {
    let dir = axis.try_normalize()?;
    let left = plane.z_axis().cross(dir).try_normalize();
    match left {
        Some(left) => Some((plane.z_axis(), left)),
        None => {
            let left = plane.y_axis();
            Some((dir.cross(left), left))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{ElementClass, Level, Placement};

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

        /// The elements minted, in document order, as (class, solid volume).
        fn walls(&self) -> Vec<(ElementClass, f64)> {
            self.state
                .document
                .elements()
                .map(|(_, element)| {
                    let solid = element.solid().expect("a minted element has geometry");
                    let volume = self.state.topology.solid_volume(solid).expect("a solid");
                    (element.class(), volume)
                })
                .collect()
        }

        fn element_count(&self) -> usize {
            self.state.document.element_count()
        }
    }

    fn point(x: f64, y: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, 0.0))
    }

    fn keyword(word: &str) -> Answer {
        Answer::Keyword(word.to_string())
    }

    /// Pick the axis corners of an L-shaped run: 5 m east, then 4 m north.
    fn run(tool: &mut WallTool) {
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));
        tool.advance(&point(5.0, 4.0));
    }

    #[test]
    fn it_answers_to_the_rhino_name_and_declares_its_options() {
        let spec = WallTool::spec();
        assert_eq!(spec.name(), "Wall");
        assert_eq!(
            spec.options(),
            ["Class", "Level", "Width", "Height", "Justify"]
        );
    }

    /// The first prompt asks for the run's start; every later one carries the
    /// three side words and `Undo` — the whole affordance row, re-composed
    /// from the state so it cannot drift from what the tool accepts.
    #[test]
    fn the_prompts_carry_the_side_words_once_the_run_has_started() {
        let mut tool = WallTool::default();
        assert_eq!(tool.begin(), Step::Ask(Prompt::point("Start of wall run")));

        let expected = || {
            Step::Ask(
                Prompt::point("End of wall segment")
                    .keyword(LEFT)
                    .keyword(CENTER)
                    .keyword(RIGHT)
                    .keyword(UNDO),
            )
        };
        assert_eq!(tool.advance(&point(0.0, 0.0)), expected());
        assert_eq!(tool.advance(&point(5.0, 0.0)), expected());
    }

    /// Two corners, nothing typed: one wall, 5 m long, 200 mm wide, one
    /// storey tall — volume 5 × 0.2 × 3, and the class is `Wall` because the
    /// tool says so, not because the heuristic happened to agree.
    #[test]
    fn two_corners_mint_one_wall_at_the_defaults() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        let walls = bench.walls();
        assert_eq!(walls.len(), 1);
        assert_eq!(walls[0].0, ElementClass::Wall);
        assert!((walls[0].1 - 3.0).abs() < 1.0e-9, "{} m3", walls[0].1);
    }

    /// A run is segments, not one outline: the L's two segments mint two
    /// elements with a butt joint at the corner — and the joint's overlap is
    /// the width square, which the volumes make exact: 5 × 0.2 × 3 plus
    /// 4 × 0.2 × 3 counts the corner twice, which is what a butt joint *is*.
    #[test]
    fn a_run_mints_one_wall_per_segment_with_butt_joints() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        run(&mut tool);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert_eq!(bench.element_count(), 2, "one element per segment");
        let total: f64 = bench.walls().iter().map(|(_, volume)| volume).sum();
        assert!(
            (total - 5.4).abs() < 1.0e-9,
            "5 x 0.2 x 3 + 4 x 0.2 x 3 = 5.4 m3, corner counted twice: {total}"
        );
    }

    /// The side words are geometric, not cosmetic: the same axis justified
    /// three ways puts the wall's body in three different places, all with
    /// the same volume. Measured on the solids' bounding boxes, which is what
    /// a user drawing against a face line reads. `left-of-travel` is the
    /// walker's left with the frame's normal up: an axis walked east (+X)
    /// under the world's +Z has its left side at +Y.
    #[test]
    fn the_justification_places_the_body_on_the_named_side_of_the_axis() {
        for (word, min_y, max_y) in [(LEFT, 0.0, 0.2), (CENTER, -0.1, 0.1), (RIGHT, -0.2, 0.0)] {
            let mut bench = Bench::default();
            let mut tool = WallTool::default();
            tool.set_context(CPlane::world());
            tool.advance(&point(0.0, 0.0));
            tool.advance(&keyword(word));
            tool.advance(&point(5.0, 0.0));
            tool.commit(&mut bench.workspace()).expect("a wall");

            let (_, element) = bench.state.document.elements().next().expect("one element");
            let solid = element.solid().expect("geometry");
            let (min, max) =
                crate::kernel::tess::solid_bounds(&bench.state.topology, solid).expect("bounds");
            assert!(
                (min.y - min_y).abs() < 1.0e-12 && (max.y - max_y).abs() < 1.0e-12,
                "{word}: y span {}..{}, expected {min_y}..{max_y}",
                min.y,
                max.y
            );
        }
    }

    /// The side words arrive three ways and mean one thing: `Justify=Left`,
    /// a bare `Left` keyword, and the prefix `l` all place the same wall.
    /// The keyword path is the one the brief names — the session resolves the
    /// typed word against the prompt's keywords and the tool records the
    /// canonical spelling it is handed.
    #[test]
    fn the_side_words_are_one_instruction_by_every_route() {
        type Route = (&'static str, fn(&mut WallTool));
        let routes: [Route; 3] = [
            ("option", |tool| tool.set_option("Justify", Some("Left"))),
            ("keyword", |tool| {
                tool.advance(&keyword("Left"));
            }),
            ("prefix value", |tool| {
                tool.set_option("Justify", Some("lef"))
            }),
        ];
        for (name, route) in routes {
            let mut bench = Bench::default();
            let mut tool = WallTool::default();
            tool.set_context(CPlane::world());
            tool.advance(&point(0.0, 0.0));
            route(&mut tool);
            tool.advance(&point(5.0, 0.0));
            tool.commit(&mut bench.workspace()).expect("a wall");

            let (_, element) = bench.state.document.elements().next().expect("one element");
            let (min, max) = crate::kernel::tess::solid_bounds(
                &bench.state.topology,
                element.solid().expect("geometry"),
            )
            .expect("bounds");
            assert!(
                min.y.abs() < 1.0e-12 && (max.y - 0.2).abs() < 1.0e-12,
                "{name}: the body runs left of the axis: {}..{}",
                min.y,
                max.y
            );
        }
    }

    /// `Width=` and `Height=` are the wall's other two numbers: a 300 mm wall
    /// 2.4 m tall has exactly that section, and the volume is the picks
    /// multiplied by both.
    #[test]
    fn the_width_and_height_options_size_the_wall() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Width", Some("0.3"));
        tool.set_option("Height", Some("2.4"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        tool.commit(&mut bench.workspace()).expect("a wall");
        let walls = bench.walls();
        assert!(
            (walls[0].1 - 5.0 * 0.3 * 2.4).abs() < 1.0e-9,
            "{} m3",
            walls[0].1
        );
    }

    /// A typo'd option refuses the run and mints nothing — composed the way
    /// every refusal is, with the option and what it expected, rather than
    /// failing at capture where no prompt can show it.
    #[test]
    fn a_bad_option_refuses_the_run_and_mints_nothing() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Width", Some("wide"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        let error = tool.commit(&mut bench.workspace()).expect_err("refused");
        assert_eq!(
            error,
            ToolError::BadOption {
                key: WIDTH,
                expects: "a positive length in metres",
                typed: "wide".to_string(),
            }
        );
        assert_eq!(bench.element_count(), 0);
    }

    /// A side word the option does not know is the same refusal shape, naming
    /// the three it does.
    #[test]
    fn a_side_word_that_is_no_side_is_refused() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Justify", Some("Middle"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        let error = tool.commit(&mut bench.workspace()).expect_err("refused");
        assert!(
            matches!(error, ToolError::BadOption { key: JUSTIFY, .. }),
            "{error}"
        );
        assert_eq!(bench.element_count(), 0);
    }

    /// A zero-width wall is a sheet, not a wall: refused the same way, rather
    /// than minting a solid the kernel would have to sweep from a degenerate
    /// ring.
    #[test]
    fn a_zero_width_is_refused() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Width", Some("0"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        assert!(tool.commit(&mut bench.workspace()).is_err());
        assert_eq!(bench.element_count(), 0);
    }

    /// The CPlane is the wall's frame, not a decoration: a plane stood on its
    /// side draws a wall that rises in *its* +Z — here along world -Y, a
    /// vertical fin in the XZ plane, which no world-XY assumption could have
    /// produced. This is the assertion the `set_context` call exists for.
    #[test]
    fn the_wall_rises_along_the_active_planes_normal_not_the_worlds() {
        let mut bench = Bench::default();
        // The plane whose XY is the world's XZ: origin at the world's, X along
        // world X, Y along world Z — so its +Z is world -Y. Picks on it are
        // world points in the XZ plane.
        let tol = *bench.state.document.tolerance();
        let tilted = CPlane::new(DVec3::ZERO, DVec3::X, DVec3::Z, &tol).expect("a frame");

        let mut tool = WallTool::default();
        tool.set_context(tilted);
        tool.set_option("Justify", Some("Left"));
        tool.advance(&Answer::Point(DVec3::ZERO));
        tool.advance(&Answer::Point(DVec3::new(5.0, 0.0, 0.0)));
        tool.commit(&mut bench.workspace()).expect("a wall");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        let (min, max) = crate::kernel::tess::solid_bounds(
            &bench.state.topology,
            element.solid().expect("geometry"),
        )
        .expect("bounds");
        // The height ran along world -Y: 3 m of it. The width is in the XZ
        // plane: 200 mm of world Z — and `Left` pins which side of the axis
        // it lands on, so the two extents cannot be confused for one another.
        assert!(
            (min.y + 3.0).abs() < 1.0e-12,
            "rises along the plane's -Y: {min:?}"
        );
        assert!((max.y).abs() < 1.0e-12);
        assert!(
            (min.z).abs() < 1.0e-12 && (max.z - 0.2).abs() < 1.0e-12,
            "width in the XZ plane: {min:?} {max:?}"
        );
    }

    /// `Undo` takes back one pick, and the run's prompt goes back with it —
    /// the pick-undo `Polyline` owns, not history's: nothing has been
    /// committed yet, so there is no record to roll back.
    #[test]
    fn undo_takes_back_one_corner_at_a_time() {
        let mut tool = WallTool::default();
        run(&mut tool);
        assert_eq!(tool.points.len(), 3);

        tool.advance(&keyword(UNDO));
        assert_eq!(tool.points.len(), 2);
        tool.advance(&keyword(UNDO));
        tool.advance(&keyword(UNDO));
        assert_eq!(tool.points.len(), 0);
        assert_eq!(
            tool.next_step(),
            Step::Ask(Prompt::point("Start of wall run")),
            "back where it started"
        );
    }

    /// Enter before two corners ends the run having minted nothing, and says
    /// `Nothing` rather than `Model`, so the runner takes no record for a
    /// command that changed nothing.
    #[test]
    fn an_unfinished_run_mints_nothing() {
        for picks in 0..2 {
            let mut bench = Bench::default();
            let mut tool = WallTool::default();
            tool.set_context(CPlane::world());
            if picks == 1 {
                tool.advance(&point(0.0, 0.0));
            }
            assert_eq!(
                tool.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(bench.state, Snapshot::default(), "{picks} pick(s)");
        }
    }

    /// A corner picked twice is refused by the curve, with the pair named —
    /// the same rule and band `Polyline` is refused at, because the curve
    /// owns what makes a segment a segment, and nothing was minted for it.
    #[test]
    fn a_repeated_corner_is_refused_and_mints_nothing() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        assert!(matches!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::Curve(_))
        ));
        assert_eq!(bench.element_count(), 0);
    }

    /// Every mint goes through `mint_extrusion`, which owns level resolution
    /// and the placement rule: a run drawn on a storey carries that storey
    /// and its D49 frame, exactly as a `Box` does — the done-condition the
    /// brief names, asserted on the elements rather than on the call.
    #[test]
    fn a_run_on_a_storey_carries_that_storey_and_its_frame() {
        let mut bench = Bench::default();
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Point(DVec3::new(0.0, 0.0, 3.0)));
        tool.advance(&Answer::Point(DVec3::new(5.0, 0.0, 3.0)));
        tool.commit(&mut bench.workspace()).expect("a wall");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        assert_eq!(element.level(), Some(first));
        assert_ne!(element.placement(), Placement::identity());
        let corner = DVec3::new(0.0, 0.0, 3.0);
        assert!(
            (element.placement().to_model(corner) + DVec3::Z * 3.0 - corner).length() < 1.0e-12,
            "the D49 frame composes with the storey to the identity"
        );
    }

    /// The user's own `Class=` still outranks the tool's: a run typed
    /// `Class=Generic` mints Generic, because a user who names a class knows
    /// something the tool does not — the override rule every minting tool
    /// shares.
    #[test]
    fn a_class_override_outranks_the_tools_own() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Class", Some("Generic"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        tool.commit(&mut bench.workspace()).expect("a run");
        assert_eq!(bench.walls()[0].0, ElementClass::Generic);
    }

    /// `Level=` by name pins the run to the storey named, exactly as it does
    /// for `Box` — the shared override, forwarded whole.
    #[test]
    fn a_level_override_names_the_storey() {
        let mut bench = Bench::default();
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Level", Some("First"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));
        tool.commit(&mut bench.workspace()).expect("a wall");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        assert_eq!(element.level(), Some(first));
    }

    /// The last write wins on every option, which is the registry's rule:
    /// `Width=0.3 Width=0.1` is one 100 mm wall, not two records the tool has
    /// to disambiguate.
    #[test]
    fn the_last_option_write_wins() {
        let mut bench = Bench::default();
        let mut tool = WallTool::default();
        tool.set_context(CPlane::world());
        tool.set_option("Width", Some("0.3"));
        tool.set_option("Width", Some("0.1"));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(5.0, 0.0));

        tool.commit(&mut bench.workspace()).expect("a wall");
        assert!((bench.walls()[0].1 - 5.0 * 0.1 * 3.0).abs() < 1.0e-9);
    }
}
