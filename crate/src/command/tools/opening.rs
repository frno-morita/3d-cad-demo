//! `Door` and `Window` — a hosted **opening** in a picked wall, honestly
//! scoped. Task `TOOL-215`; the filling half the run mints beside the
//! opening is task `TOOL-280`.
//!
//! Until this row the only route to an opening was `Box Class=Opening` drawn
//! inside a wall, hoping [`choose_host`](super::mint)'s witness-point probe
//! found exactly one host — the user had to know the class name, the hosting
//! rule, and the probe. These two commands are the direct route: click the
//! host wall, say how far along it the opening sits, and give its width and
//! height, and the tool mints one [`ElementClass::Opening`] element through
//! [`mint_extrusion`] — the one minting path, so `6.2`'s hosting fires with
//! its [`ToolError::NoHost`]/[`ToolError::ManyHosts`] refusals intact and the
//! D49 placement rule applies unchanged.
//!
//! # Two registrations of one tool
//!
//! [`OpeningTool`] is one tool registered twice — `Door` and `Window` — which
//! is the brief's other offered shape, chosen over two class defaults: the
//! two differ **only in their default `Width=`/`Height=`** (a 915 × 2040 mm
//! passage door; a 1200 × 1200 mm window, both read from every BIM seat's
//! schedules), so the kind is a constructor parameter, never state a run
//! could disagree with. What a run mints is the pair the command names: the
//! **`Opening`** either way — the IFC export already emits
//! `IfcOpeningElement` + `IFCRELVOIDSELEMENT` for one (`ifc.rs`, verified in
//! the brief) — and, since TOOL-280, the scheduled `IfcDoor` / `IfcWindow`
//! **filling** it via `IfcRelFillsElement`, through TOOL-216's `fill_opening`
//! path the second mint below drives.
//!
//! # The four answers, and why each arrives the way it does
//!
//! 1. **The host is clicked.** The first prompt asks for a point on the host
//!    wall. A click names the element under it — told to the tool through the
//!    widened [`Tool::set_pick`] seam (`TOOL-262`'s, which carried only
//!    curves until this row) — and the click point is kept with it: the host
//!    frame is read from the wall's own solid at commit, never re-measured at
//!    the prompt. A typed point names no wall and refuses with
//!    [`ToolError::NoHost`] at commit — the hosting path's own sentence, so a
//!    missed pick and a blank-clicked model read the same.
//! 2. **The along-distance is a point or a number.** The second prompt asks
//!    where along the wall the opening sits. A **click** projects onto the
//!    host's axis — so a user can snap to an endpoint, a corner or the axis
//!    itself and place by eye — and a **bare number** is the distance from
//!    the wall's axis start, exactly how a door schedule reads. A negative
//!    number measures from the far end (`-0.9` puts a 900 mm door's centre
//!    900 mm in from the far end), which is the other column a schedule
//!    carries; a number past either end is refused with the axis length
//!    quoted, rather than minting off the wall.
//! 3. **`Width=` is along the wall first.** Door schedules the world over
//!    read "width along the wall, then height" — `Width=` and `Height=` are
//!    options in that order, parsed when typed and resolved at commit, the
//!    shape [`WallTool`](super::wall) already established.
//! 4. **`Height=` is vertical.** The opening rises from the click's height
//!    by `Height=` along the wall's own vertical, so a window's sill is the
//!    pick — matching the `Box Class=Opening` route this row replaces, whose
//!    footprint's z is the void's underside.
//!
//! All four are captured with `set_option` / `advance`, never read back at
//! commit: `Session::finish` takes the options with it, the trap `3.2`
//! documented and [`ElementOptions`] exists to answer. `Class=` and `Level=`
//! ride the shared capture, so an opening can still be pinned to a storey by
//! name; the minted class is forced to `Opening` unless the user typed a
//! `Class=` of their own, for [`WallTool`](super::wall)'s own reason — a
//! stubby void must never come out `Generic`.
//!
//! # The host frame is recovered from the solid, not recorded
//!
//! [`WallTool`] mints a wall whose plan footprint is a rectangle — axis ×
//! width, swept by the height — so the host's axis, thickness and vertical
//! are recoverable from the solid's own bounding box, exactly for what it
//! mints. The frame this tool recovers: the **axis** runs along the box's
//! longest horizontal extent, the **thickness** is the shorter one, the
//! **vertical** is the rest. The recovery is honest about its limit: a host
//! whose plan is square or taller than it is long reads as no frame and the
//! run refuses, rather than guessing an axis — the measured sentence beats
//! the coin flip. (D12: recording the axis *on* the wall element is the
//! parametric layer's additive change when curved axes arrive; `wall.rs`'s
//! own D12 paragraph names the same seam. A curved axis cannot be read back
//! from a straight footprint, so the recovery is the honest floor, and the
//! field is the extension.)
//!
//! # The opening's solid, through the one mint — and the family the boolean
//! accepts
//!
//! The opening is a rectangular prism: `Width=` along the axis, through the
//! host's full thickness plus a millimetre past each face, and `Height=`
//! tall, swept along world +Z by [`mint_extrusion`] — which sweeps along +Z
//! only, so the footprint is the opening's **section** laid in a horizontal
//! plane (axis × thickness at the click's height) and the sweep is the
//! height. `choose_host` then finds the host by overlap — the opening is
//! centred in the wall it was clicked on, so exactly the clicked element
//! overlaps — and `cut_host` subtracts and re-seats.
//!
//! The subtract op (`6.1`) accepts exactly the family where the tool meets
//! the host **only through the interiors of the host's faces**: no host
//! vertex inside the tool, no host edge entering it, no coplanar pair. A
//! door is the family's hard case — it sits on the wall's base, so its void
//! breaks the base face — and the void is shaped to the family rather than
//! the other way round:
//!
//! - **A door's void sits flush with the host's base.** The void's base
//!   lies in the wall's own base plane and breaks it whole — the eruption
//!   family TOOL-279 taught the subtract op, which holes the wall's base
//!   face from its boundary and trims the vertical edges at the void's
//!   sides. A door on the floor is a true floor-to-head opening, with no
//!   step left at its foot.
//! - **Its top is `Height=` honest — never raised past the wall's head**,
//!   for the same reason: a `Height=` that reaches the host's top is
//!   refused with the clear height quoted, the measured sentence rather
//!   than the kernel's entity ids.
//! - **Its sides stay strictly inside the axis** (the along gate below), so
//!   no host end edge enters it.
//!
//! Every refusal (`NoHost`, `ManyHosts`, `Subtract`) arrives as the mint's
//! own sentence and mints nothing.
//!
//! # The filling mint (TOOL-280)
//!
//! The opening's own mint committed, the same footprint and sweep go through
//! [`mint_extrusion`] a **second** time, the class forced to the kind's
//! filling class (`Door` → `ElementClass::Door`, `Window` →
//! `ElementClass::Window`) and the level carried over from the opening's
//! resolution (through [`ElementOptions::get`], so the pair sits at one
//! elevation and one resolution answers for both). The second mint's
//! `fill_opening` branch then finds the fresh opening by the void-cover
//! probe, swaps the filling's swept block for the **void's own solid**, puts
//! the filling on the opening's level, and links the `Fills` edge — the host
//! is cut exactly once, by the first mint alone, because the second mint's
//! prism *is* the opening and `fill_opening` seats it into the hole rather
//! than subtracting anything. A typed `Class=` governs the *opening's*
//! override alone (today's rule: it declines the forced `Opening`); the
//! filling's class keyword is the kind's, never the user's — a `Door` run
//! never mints a window.
//!
//! **The second mint's refusal leaves the hosted opening standing.** A
//! `NoHost`/`ManyHosts` from `fill_opening`'s probe means the hole is real
//! but what closes it could not be named — the refusal is logged
//! (`log::warn`, the one channel a commit has that does not misreport the
//! run) and the run still reports the opening. The hole is the thing the
//! user drew; the filling is its honest extra, and `fill_opening`'s own note
//! states the shape: a refused fill is one opening minted, not a failed run
//! with nothing.
//!
//! Undo is the runner's, not this file's: one run mints one opening, cuts
//! one host and seats one filling, reported as one [`Effect::Model`], so the
//! whole act is one undo record — including the host's replaced solid, which
//! the `Snapshot` clone restores whole.
//!
//! # What is deliberately not here
//!
//! - **No new `ElementClass` variants.** `Door`/`Window` *classes* are
//!   TOOL-216's, with `RelationKind::Fills`; this file's first row minted
//!   openings alone, and TOOL-280 wires the filling mint to them.
//! - **No symbolic 2D representation** (swing arcs in DXF sections): a
//!   consequence of TOOL-216 plus the section work, folded there.
//! - **No sill offset.** The window sits at the click's height — the
//!   elevation the user picked — which is what a pick at sill height means.
//!   A `Sill=` option is additive (`1.10`'s aim-and-type keeps numbers at
//!   point prompts free), and D12's rule is the one applied: accepting it
//!   later is backwards-compatible.
//! - **An alias.** `Registry::resolve` prefix-matches, so `do` reaches `Door`
//!   and `wi` reaches `Window` — the D12-safe direction, as `Wall`'s own
//!   paragraph states.

use super::mint::{mint_extrusion, ElementOptions};
use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::kernel::tess::solid_bounds;
use crate::model::ElementId;
use glam::DVec3;

/// The canonical name of the width option — along the wall, first, the way
/// every door schedule reads.
const WIDTH: &str = "Width";
/// The canonical name of the height option — vertical, second.
const HEIGHT: &str = "Height";

/// Which of the two commands a run is: the kind is fixed at construction
/// (the two thin wrappers below), never run state. The whole of what differs
/// between a `Door` and a `Window` is the schedule default pair and the
/// prompt's word for the thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpeningKind {
    /// A passage door: 915 mm clear, 2040 mm tall.
    #[default]
    Door,
    /// A window: 1200 mm square at the picked height.
    Window,
}

impl OpeningKind {
    /// The schedule defaults, in metres as every kernel length is.
    const fn defaults(self) -> (f64, f64) {
        match self {
            Self::Door => (0.915, 2.04),
            Self::Window => (1.2, 1.2),
        }
    }

    /// The prompt's word for the thing.
    const fn noun(self) -> &'static str {
        match self {
            Self::Door => "door",
            Self::Window => "window",
        }
    }

    /// The `Class=` keyword the filling mint takes — the spelling
    /// [`class_keyword`](super::mint::class_keyword) emits for the kind's
    /// filling class, which is `ElementClass::Door` for `Door` and
    /// `ElementClass::Window` for `Window`. The keyword for the second mint
    /// is the kind's, never a typed `Class=`'s: the user's own override
    /// governs the *opening's* class alone (a `Class=` of their own declines
    /// the forced `Opening`), and the filling is always the class the command
    /// is named — a `Door` run never mints a window.
    const fn class_keyword(self) -> &'static str {
        match self {
            Self::Door => "Door",
            Self::Window => "Window",
        }
    }
}

/// How far the void overshoots each host side face, so it always passes
/// through: a void flush with a face is the boolean's coplanar boundary
/// case. A millimetre is invisible at every scale anyone details at.
const THROUGH_OVERSHOOT: f64 = 1.0e-3;

/// A `Width=` / `Height=` value as typed, resolved at commit — the shape
/// [`super::wall::WallTool`] established: the typed string is held so a typo
/// is refused as [`ToolError::BadOption`] at commit, with the sentence every
/// other refusal uses, rather than failing at capture where no prompt can
/// show it. Last write wins, the registry's rule for every option.
#[derive(Clone, Debug, Default, PartialEq)]
struct OpeningOptions {
    width: Option<Result<f64, String>>,
    height: Option<Result<f64, String>>,
    /// The shared `Class=` / `Level=` capture, which every minting tool
    /// accepts and only the shared type resolves.
    shared: ElementOptions,
}

impl OpeningOptions {
    /// Record one option set. `key` is the registry's canonical spelling, so
    /// this compares whole words; an option this tool does not know is the
    /// shared capture's to know.
    fn set(&mut self, key: &str, value: Option<&str>) {
        if key.eq_ignore_ascii_case(WIDTH) {
            self.width = Some(parse_length(value));
        } else if key.eq_ignore_ascii_case(HEIGHT) {
            self.height = Some(parse_length(value));
        } else {
            self.shared.set(key, value);
        }
    }

    /// The width in metres, or this kind's default; refused once, with the
    /// option quoted.
    fn width(&self, kind: OpeningKind) -> Result<f64, ToolError> {
        resolve(&self.width, WIDTH, kind.defaults().0)
    }

    /// The height in metres, or this kind's default.
    fn height(&self, kind: OpeningKind) -> Result<f64, ToolError> {
        resolve(&self.height, HEIGHT, kind.defaults().1)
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

/// The host's own frame, recovered from its solid's bounding box — see the
/// module docs for why a recovery and not a recorded field.
///
/// All directions are world directions: the solid is authored in model
/// coordinates (D49's rule 1), so the box is the wall's own, and the
/// recovery needs no placement read.
struct HostFrame {
    /// The axis's start corner: the box's min corner at the axis's near end,
    /// at the host's base height.
    axis_start: DVec3,
    /// The axis's unit direction, along the wall's run.
    axis_dir: DVec3,
    /// The axis's length in metres.
    axis_len: f64,
    /// The horizontal unit direction the wall's thickness measures along.
    through_dir: DVec3,
    /// The vertical unit direction the height measures along. World +Z for
    /// every wall [`super::wall::WallTool`] mints on an upright CPlane, and
    /// the box's remaining extent for one drawn on a tilted plane.
    up_dir: DVec3,
    /// The host's base and top heights along its vertical — the clear band
    /// an opening's `Height=` must fit inside.
    base: f64,
    /// See `base`.
    top: f64,
    /// Where the host's material spans across `through_dir` — the wall's
    /// two face positions, so the void's overshoot can be *signed outwards*
    /// rather than guessed from the bounding box's min corner (an inverted
    /// wall's min sits on its far side, and an unsigned offset read as an
    /// insetting, which is the failure the subtract op's `HostCut` caught
    /// in this row's first test run).
    through_span: (f64, f64),
}

impl HostFrame {
    /// Recover the frame of the element `host` names, from its live solid.
    /// `None` when the element died since the pick (generational id,
    /// invariant 7), holds no solid, or its box reads as no wall — square in
    /// plan, or not separable into axis/thickness/vertical at the working
    /// tolerance.
    fn of(workspace: &Workspace<'_>, host: ElementId) -> Option<Self> {
        let element = workspace.state.document.element(host)?;
        let solid = element.solid()?;
        let (min, max) = solid_bounds(&workspace.state.topology, solid)?;
        let span = max - min;
        // The three extents, ranked: the vertical is the one closest to the
        // world's up, and of the two horizontal ones the longer is the axis
        // and the shorter the thickness. A wall WallTool mints on an upright
        // plane is exact here; one on a tilted plane reads its own rise as
        // the vertical, which is the rise the opening should parallel.
        let tol = workspace.tol.linear();
        let mut axes: [(DVec3, f64); 3] =
            [(DVec3::X, span.x), (DVec3::Y, span.y), (DVec3::Z, span.z)];
        // The vertical: the extent most aligned with the world's up, so a
        // wall standing on the ground reads its height as vertical whatever
        // the other two spans are.
        axes.sort_by(|a, b| {
            b.0.dot(DVec3::Z)
                .abs()
                .partial_cmp(&a.0.dot(DVec3::Z).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let (up_dir, up_span) = axes[0];
        // Of the remaining pair the longer is the axis. The two must differ
        // and both must be real: a square plan gives no axis to measure
        // along, and a zero thickness is a sheet, not a wall.
        let horizontal = [axes[1], axes[2]];
        let (long, short) = if horizontal[0].1 >= horizontal[1].1 {
            (horizontal[0], horizontal[1])
        } else {
            (horizontal[1], horizontal[0])
        };
        if long.1 <= tol || short.1 <= tol || (long.1 - short.1) <= tol || up_span <= tol {
            return None;
        }
        // Orient every direction so its extent reads positive from the min
        // corner: a -Y wall measures its axis backwards, and the
        // along-distance a user types must run the same way the axis reads.
        let orient = |axis: DVec3| {
            if min.dot(axis) > max.dot(axis) {
                -axis
            } else {
                axis
            }
        };
        let axis_dir = orient(long.0);
        let through_dir = orient(short.0);
        Some(Self {
            axis_start: min,
            axis_dir,
            axis_len: long.1,
            through_dir,
            up_dir,
            base: min.z,
            top: max.z,
            through_span: (min.dot(through_dir), max.dot(through_dir)),
        })
    }
}

/// Draws one hosted opening — a `Door` or a `Window`, which is which default
/// and nothing else — from a clicked host, an along-distance, and the two
/// schedule numbers.
///
/// The state is the four answers so far; what the tool asks next is a
/// function of how many it holds, so there is no mode field that could
/// disagree with them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpeningTool {
    kind: OpeningKind,
    /// The clicked host and the click's point on it, told through the
    /// widened [`Tool::set_pick`] seam. `None` until a click names one — a
    /// typed point at the first prompt never does, which is the refusal
    /// `commit` composes.
    host: Option<ElementId>,
    /// The point the host was clicked at: the along-position's projection
    /// target and the opening's base height.
    picked: Option<DVec3>,
    /// Whether the host prompt's own point answer has arrived. The runner
    /// tells the pick and then hands the same click over as the prompt's
    /// answer, so the first `Answer::Point` after a pick is the host click
    /// itself — consumed here, never mistaken for the along answer.
    host_answered: bool,
    /// The along-distance as resolved by `advance`: a click projected onto
    /// the axis, or a bare number read from the axis start. Kept as the
    /// picked point until commit, where the host frame is readable — the
    /// document is not visible from `advance`, and a number's conversion
    /// needs only the axis, which is.
    along: Option<AlongAnswer>,
    options: OpeningOptions,
}

/// The along answer as given: a picked point, projected onto the host's axis
/// at commit, or a typed distance from the axis start.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AlongAnswer {
    /// A click: the world point, projected at commit where the axis is
    /// readable.
    Picked(DVec3),
    /// A typed distance along the axis from its start — negative from the
    /// far end, metres as typed.
    Typed(f64),
}

impl OpeningTool {
    /// The prompt for the next answer, re-composed from the state each time
    /// so the prompt and the tool's answers cannot drift apart.
    fn next_step(&self) -> Step {
        if self.host.is_none() {
            return Step::Ask(Prompt::point(format!(
                "Host wall for the {} — click one; a typed point cannot name it",
                self.kind.noun()
            )));
        }
        if self.along.is_none() {
            return Step::Ask(Prompt::point(format!(
                "Position along the wall — click on the axis, or a distance from its start ({}={} m, {}={} m)",
                WIDTH,
                self.kind.defaults().0,
                HEIGHT,
                self.kind.defaults().1,
            )));
        }
        Step::Commit
    }

    /// The whole behaviour, shared by both wrappers: `Door` and `Window`
    /// differ in their spec's name and their two defaults and nothing else,
    /// so the run is one implementation and the registration is the thin
    /// shell below.
    fn begin(&mut self) -> Step {
        self.next_step()
    }

    /// The pick the run was given, told rather than asked — the seam
    /// `TOOL-262` shipped and this row widened to elements. A click at the
    /// host prompt names the element under it; the curve half is nothing
    /// this tool reads.
    fn set_pick(&mut self, pick: super::Pick) {
        if let super::Pick::Element { element, at } = pick {
            if self.host.is_none() {
                self.host = Some(element);
                self.picked = Some(at);
            }
        }
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            Answer::Point(point) => {
                if self.host.is_some() && !self.host_answered {
                    // The host prompt's own click, already recorded by
                    // `set_pick`: consumed, and the run moves to the along
                    // prompt.
                    self.host_answered = true;
                } else if self.host.is_some() && self.along.is_none() {
                    self.along = Some(AlongAnswer::Picked(*point));
                }
                // A point at the host prompt that named no element leaves
                // the state as it was and the prompt re-asks, which is the
                // refusal the commit composes.
            }
            Answer::Number(distance) => {
                if self.host.is_some() && self.host_answered && self.along.is_none() {
                    self.along = Some(AlongAnswer::Typed(*distance));
                }
            }
            Answer::Keyword(_) => {}
        }
        self.next_step()
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        self.options.set(key, value);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        // Resolve the options before anything is minted, for
        // `mint_extrusion`'s own reason: a typo'd `Width=` must not leave a
        // cut host behind.
        let width = self.options.width(self.kind)?;
        let height = self.options.height(self.kind)?;
        // The host must still be there, and read as a wall: the id is
        // generational, so a host deleted between the pick and the commit
        // resolves to nothing rather than to whatever took the slot — and a
        // host whose solid reads as no wall (a column, a slab, a square
        // pier) is refused with the same sentence the mint's own probe
        // gives, rather than an axis guessed from a square.
        let (Some(host), Some(picked)) = (self.host, self.picked) else {
            // A typed point at the host prompt names no wall — refused with
            // the hosting path's own sentence, so a missed pick and a
            // blank-clicked model read the same.
            return Err(ToolError::NoHost {
                candidates: Vec::new(),
            });
        };
        let frame = HostFrame::of(workspace, host).ok_or(ToolError::NoHost {
            candidates: Vec::new(),
        })?;
        // The host must still be one: an opening voids a wall, slab or other
        // host element, and the clicked element's class is the document's
        // own rule — asked here so a clicked opening or space refuses with
        // the same sentence rather than reaching `choose_host`'s probe,
        // which would say it less well.
        if !workspace
            .state
            .document
            .element(host)
            .is_some_and(|element| element.class().can_host_openings())
        {
            return Err(ToolError::NoHost {
                candidates: Vec::new(),
            });
        }

        // The along-position: a click projected onto the axis, or the typed
        // distance — negative from the far end, so `-0.9` reads the way a
        // schedule's "from the far jamb" column does.
        let along = match self.along {
            Some(AlongAnswer::Picked(point)) => {
                let parameter = (point - frame.axis_start).dot(frame.axis_dir);
                parameter.clamp(0.0, frame.axis_len)
            }
            Some(AlongAnswer::Typed(distance)) if distance >= 0.0 => distance,
            Some(AlongAnswer::Typed(distance)) => frame.axis_len + distance,
            None => {
                // Enter at the along prompt ends the run with nothing drawn:
                // the runner's rule for every tool, and `Polyline`'s.
                return Ok(Effect::Nothing);
            }
        };
        // The opening's sides must stay strictly inside the axis — clear of
        // the wall's ends by the working tolerance, so no host end edge
        // enters the void and no void side kisses a host end face. The
        // refusal quotes the axis and the clear span, which is what the user
        // can act on, rather than the kernel's entity ids.
        let half_w = width / 2.0;
        let clearance = workspace.tol.linear();
        if along - half_w < clearance || along + half_w > frame.axis_len - clearance {
            return Err(ToolError::BadOption {
                key: "Along",
                expects: "a position keeping the opening clear of the wall's ends",
                typed: format!(
                    "{along} m along a {len} m axis, {width} m wide",
                    len = frame.axis_len,
                    width = width
                ),
            });
        }
        // The opening's top must stay strictly inside the host's top — a
        // void poked past the head breaks the wall's vertical edges
        // (`SubtractError::HostCut`, the op's family boundary), and a door
        // that fills the wall floor-to-head is honestly out of this row's
        // family. The base needs no such gate: a door SITS on the floor,
        // which is the click's own height, and the void's base is dropped
        // under the host's below — so what is refused here is the top, with
        // the clear height quoted, the measured sentence rather than the
        // kernel's.
        let base = picked.z;
        if base + height > frame.top - clearance {
            return Err(ToolError::BadOption {
                key: HEIGHT,
                expects: "a height fitting inside the host, clear of its top",
                typed: format!(
                    "{height} m from {base} m in a host {clear} m tall",
                    clear = frame.top - frame.base
                ),
            });
        }

        // The opening's prism: `width` along the axis, centred on the
        // along-position; through the host's full thickness plus the
        // overshoot, centred on the wall; `height` tall from the click's
        // height along the host's vertical. The footprint is the section
        // laid horizontal — axis × thickness at the base height — because
        // the mint sweeps along world +Z only. The class is forced to
        // `Opening` unless the user typed a `Class=` of their own, the same
        // rule `WallTool` applies to `Wall` and for the same reason: a
        // stubby void must never come out `Generic`.
        let mut options = ElementOptions::default();
        self.options.shared.forward(&mut options);
        if options.resolve_class()?.is_none() {
            options.set(ElementOptions::CLASS, Some("Opening"));
        }
        // The level is the shared resolution, off the opening's own
        // underside: a window at sill height belongs to the storey its void
        // sits on, which the mint re-asks below.
        let level = self
            .options
            .shared
            .resolve_level(&workspace.state.document, base)?;
        options.set(
            ElementOptions::LEVEL,
            level
                .and_then(|id| workspace.state.document.level(id))
                .map(|level| level.name()),
        );

        let centre = frame.axis_start + frame.axis_dir * along;
        // The void's underside is the click's height, flush with the host's
        // base when a door sits on the floor: the subtract op's eruption
        // family (TOOL-279) accepts the base breaking the host's base plane
        // whole, so there is no recess step at the door's foot. A window's
        // sill is strictly inside already and keeps its height.
        let z = base;
        // The through span, measured from the host's own faces and signed
        // OUTWARDS past each — never from the box's min corner, which an
        // inverted wall puts on the far side.
        let through_near = frame.through_span.0 - THROUGH_OVERSHOOT;
        let through_far = frame.through_span.1 + THROUGH_OVERSHOOT;
        let centre_through = centre.dot(frame.through_dir);
        let at = |w: f64, t: f64| {
            let point = centre + frame.axis_dir * w + frame.through_dir * (t - centre_through);
            DVec3::new(point.x, point.y, z)
        };
        let footprint = [
            at(-half_w, through_near),
            at(half_w, through_near),
            at(half_w, through_far),
            at(-half_w, through_far),
        ];
        // The sweep runs from the void's underside to the opening's honest
        // top — `base + height`, inside the host by the gate above — so the
        // void the user reads is exactly `Width=` x `Height=` at the click's
        // height, flush with the floor for a door.
        let sweep = (base + height - z) * frame.up_dir.dot(DVec3::Z).signum();
        mint_extrusion(workspace, &footprint, sweep, &options)?;
        // The filling half (TOOL-280): the same prism driven through the one
        // mint a second time, its class the kind's — so `fill_opening` swaps
        // its block for the void's solid and links the `Fills` edge rather
        // than cutting anything again. Its refusal is logged and the run
        // still reports the opening: the hole is real whether or not what
        // closes it could be named, and one run is one undo record either
        // way — both mints inside the one `Effect::Model`.
        let mut filling = ElementOptions::default();
        filling.set(ElementOptions::CLASS, Some(self.kind.class_keyword()));
        filling.set(ElementOptions::LEVEL, options.get(ElementOptions::LEVEL));
        if let Err(error) = mint_extrusion(workspace, &footprint, sweep, &filling) {
            log::warn!(
                "the {}'s filling mint was refused ({error}); the hosted opening stands",
                self.kind.noun()
            );
        }
        Ok(Effect::Model)
    }
}

impl OpeningTool {
    /// A fresh run of the named kind — the constructor the two wrappers
    /// build from, so the kind is fixed at construction and never run state.
    fn of_kind(kind: OpeningKind) -> Self {
        Self {
            kind,
            host: None,
            picked: None,
            host_answered: false,
            along: None,
            options: OpeningOptions::default(),
        }
    }

    /// The shared half of both specs: the two schedule numbers beside the
    /// shared three.
    fn spec_options(spec: CommandSpec) -> CommandSpec {
        ElementOptions::declare(spec).option(WIDTH).option(HEIGHT)
    }
}

/// `Door` — a hosted opening at passage-door defaults (915 × 2040 mm).
///
/// The thin registration half of [`OpeningTool`]: one command name, one
/// default pair, and every method forwarded, so the reachability gate's
/// `register::<Door>` turbofish and `CommandSpec::new("Door")` literal read
/// exactly as they do for every other tool — one type per command, which is
/// what the whole crate's registration contract is built on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door(OpeningTool);

impl Tool for Door {
    fn spec() -> CommandSpec {
        OpeningTool::spec_options(CommandSpec::new("Door"))
    }

    fn begin(&mut self) -> Step {
        self.0.begin()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        self.0.advance(answer)
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        self.0.set_option(key, value);
    }

    fn set_pick(&mut self, pick: super::Pick) {
        self.0.set_pick(pick);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        self.0.commit(workspace)
    }
}

/// `Window` — a hosted opening at window defaults (1200 × 1200 mm), at the
/// clicked height.
///
/// [`Door`]'s twin: the same one-line forwarding shell, so the two commands
/// can never drift apart in behaviour — only in their two defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct Window(OpeningTool);

impl Default for Window {
    fn default() -> Self {
        Self(OpeningTool::of_kind(OpeningKind::Window))
    }
}

impl Tool for Window {
    fn spec() -> CommandSpec {
        OpeningTool::spec_options(CommandSpec::new("Window"))
    }

    fn begin(&mut self) -> Step {
        self.0.begin()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        self.0.advance(answer)
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        self.0.set_option(key, value);
    }

    fn set_pick(&mut self, pick: super::Pick) {
        self.0.set_pick(pick);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        self.0.commit(workspace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::command::tools::Workspace;
    use crate::model::{ElementClass, Level};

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

        /// Mint one wall through the real tool, so the host the tests pick
        /// is exactly what a user draws: 5 m along +X from the origin,
        /// 200 mm wide, 3 m tall, centred on the axis.
        fn wall(&mut self) -> ElementId {
            self.wall_at(DVec3::ZERO, 3.0)
        }

        /// The same wall at a chosen base and height — the level test's
        /// wall starts at the storey elevation and rises past the window's
        /// head.
        fn wall_at(&mut self, at: DVec3, height: f64) -> ElementId {
            let mut tool = super::super::wall::WallTool::default();
            tool.set_context(crate::cplane::CPlane::world());
            tool.set_option("Height", Some(&height.to_string()));
            tool.advance(&Answer::Point(at));
            tool.advance(&Answer::Point(at + DVec3::new(5.0, 0.0, 0.0)));
            assert_eq!(
                tool.commit(&mut self.workspace()),
                Ok(Effect::Model),
                "the wall mints"
            );
            self.state
                .document
                .elements()
                .next()
                .map(|(id, _)| id)
                .expect("one element")
        }

        fn element_count(&self) -> usize {
            self.state.document.element_count()
        }

        /// The volume of the one non-void element — the host, after the cut.
        fn host_volume(&self) -> f64 {
            let (_, element) = self
                .state
                .document
                .elements()
                .find(|(_, element)| !element.class().is_void())
                .expect("a host");
            let solid = element.solid().expect("geometry");
            self.state.topology.solid_volume(solid).expect("a solid")
        }
    }

    /// Drive a run of the given kind to its commit: the host clicked at
    /// `click`, the along answer given, the two options as typed.
    fn drive(
        bench: &mut Bench,
        kind: OpeningKind,
        click: DVec3,
        along: AlongAnswer,
    ) -> Result<Effect, ToolError> {
        let mut tool = OpeningTool::of_kind(kind);
        let host = bench
            .state
            .document
            .elements()
            .next()
            .map(|(id, _)| id)
            .expect("a wall to pick");
        tool.set_pick(crate::command::tools::Pick::Element {
            element: host,
            at: click,
        });
        tool.advance(&Answer::Point(click));
        match along {
            AlongAnswer::Picked(point) => {
                tool.advance(&Answer::Point(point));
            }
            AlongAnswer::Typed(distance) => {
                tool.advance(&Answer::Number(distance));
            }
        }
        tool.commit(&mut bench.workspace())
    }

    /// The spec names the command and declares the five options — the two
    /// schedule numbers beside the shared three.
    #[test]
    fn the_spec_names_the_command_and_declares_its_options() {
        assert_eq!(<Door as Tool>::spec().name(), "Door");
        assert_eq!(<Window as Tool>::spec().name(), "Window");
        assert_eq!(
            <Door as Tool>::spec().options(),
            ["Class", "Level", "Name", "Width", "Height"]
        );
    }

    /// The first prompt asks for the host and says a typed point cannot name
    /// it; the second asks for the position with the defaults quoted.
    #[test]
    fn the_prompts_walk_the_four_answers() {
        let mut tool = OpeningTool::of_kind(OpeningKind::Door);
        let Step::Ask(first) = tool.begin() else {
            panic!("a prompt");
        };
        assert!(
            first.message().contains("Host wall"),
            "{:?}",
            first.message()
        );
        assert!(first.message().contains("door"), "{:?}", first.message());

        // Without a pick a point does not advance: the host prompt re-asks.
        let Step::Ask(again) = tool.advance(&Answer::Point(DVec3::ZERO)) else {
            panic!("a prompt");
        };
        assert!(
            again.message().contains("Host wall"),
            "{:?}",
            again.message()
        );
    }

    /// The whole of the happy path: a clicked wall, a typed along-distance,
    /// and the defaults — one opening minted through the one mint, the host
    /// cut by exactly the door's prism, and the class `Opening` because the
    /// tool says so.
    #[test]
    fn a_clicked_wall_and_an_along_distance_mint_a_hosted_opening() {
        let mut bench = Bench::default();
        bench.wall();
        let before = 5.0 * 0.2 * 3.0;

        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Door,
                DVec3::new(2.5, 0.0, 0.0),
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        assert_eq!(bench.element_count(), 3, "host, opening and door");
        let opening = bench
            .state
            .document
            .elements()
            .find(|(_, element)| element.class().is_void())
            .map(|(_, element)| element)
            .expect("the opening");
        assert_eq!(opening.class(), ElementClass::Opening);
        // The host is cut by the door's prism: 0.915 wide x the wall's own
        // thickness (the overshoot pokes past the faces and cuts nothing) x
        // the full height — the void is flush with the base, so nothing is
        // recessed.
        let cut = 0.915 * 0.2 * 2.04;
        assert!(
            (bench.host_volume() - (before - cut)).abs() < 1.0e-9,
            "{} m3 cut of {}",
            bench.host_volume(),
            before
        );
        // And the host element still names a solid: the cut re-seated it,
        // rather than leaving the pre-cut shell behind.
        let host = bench
            .state
            .document
            .elements()
            .find(|(_, element)| !element.class().is_void())
            .map(|(_, element)| element)
            .expect("the host");
        assert!(host.solid().is_some());
    }

    /// A clicked along-point projects onto the axis: a snap to the wall's
    /// midpoint is a distance of 2.5 m, exactly as the typed `2.5` is — so
    /// the two routes land the one prism.
    #[test]
    fn a_clicked_along_point_projects_onto_the_axis() {
        let mut bench = Bench::default();
        bench.wall();
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Door,
                DVec3::new(2.5, 0.0, 0.0),
                AlongAnswer::Picked(DVec3::new(2.5, 0.5, 0.0)),
            ),
            Ok(Effect::Model),
            "the projection lands the prism even picked off the axis"
        );
        assert_eq!(bench.element_count(), 3);
    }

    /// A negative along-distance measures from the far end — the schedule's
    /// other column. `-0.9` on a 5 m wall is 4.1 m from the start, and the
    /// prism lands there.
    #[test]
    fn a_negative_along_distance_measures_from_the_far_end() {
        let mut bench = Bench::default();
        bench.wall();
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Door,
                DVec3::new(4.1, 0.0, 0.0),
                AlongAnswer::Typed(-0.9),
            ),
            Ok(Effect::Model)
        );
        assert_eq!(bench.element_count(), 3);
    }

    /// An along-distance past the end is refused with the axis length
    /// quoted, and nothing is minted — rather than a void in the air beside
    /// the wall that the mint's own probe would report as NoHost, the
    /// consequence instead of the cause.
    #[test]
    fn an_along_distance_past_the_end_is_refused_and_mints_nothing() {
        let mut bench = Bench::default();
        bench.wall();
        let error = drive(
            &mut bench,
            OpeningKind::Door,
            DVec3::new(2.5, 0.0, 0.0),
            AlongAnswer::Typed(6.0),
        )
        .expect_err("refused");
        assert!(
            matches!(error, ToolError::BadOption { key: "Along", .. }),
            "{error}"
        );
        assert_eq!(bench.element_count(), 1, "the wall alone");
    }

    /// A typed point at the host prompt names no wall, and the refusal is
    /// the hosting path's own sentence — so a missed pick and a
    /// blank-clicked model read the same.
    #[test]
    fn a_typed_point_at_the_host_prompt_is_the_no_host_refusal() {
        let mut bench = Bench::default();
        bench.wall();
        // No set_pick: the click named nothing, so the tool holds no host.
        let mut tool = OpeningTool::of_kind(OpeningKind::Door);
        tool.advance(&Answer::Point(DVec3::ZERO));
        tool.advance(&Answer::Number(2.5));
        let error = tool.commit(&mut bench.workspace()).expect_err("refused");
        assert!(matches!(error, ToolError::NoHost { .. }), "{error}");
        assert_eq!(bench.element_count(), 1);
    }

    /// A typo'd `Width=` refuses the run and mints nothing — composed the
    /// way every refusal is, with the option and expectation quoted, rather
    /// than a console line nobody renders.
    #[test]
    fn a_bad_option_refuses_the_run_and_mints_nothing() {
        let mut bench = Bench::default();
        bench.wall();
        let mut tool = OpeningTool::of_kind(OpeningKind::Door);
        let host = bench
            .state
            .document
            .elements()
            .next()
            .map(|(id, _)| id)
            .expect("a wall");
        tool.set_pick(crate::command::tools::Pick::Element {
            element: host,
            at: DVec3::ZERO,
        });
        tool.advance(&Answer::Point(DVec3::ZERO));
        tool.set_option("Width", Some("wide"));
        tool.advance(&Answer::Number(2.5));
        let error = tool.commit(&mut bench.workspace()).expect_err("refused");
        assert_eq!(
            error,
            ToolError::BadOption {
                key: WIDTH,
                expects: "a positive length in metres",
                typed: "wide".to_string(),
            }
        );
        assert_eq!(bench.element_count(), 1);
    }

    /// `Width=` and `Height=` size the void: a 900 x 2100 door cuts exactly
    /// that prism.
    #[test]
    fn the_width_and_height_options_size_the_opening() {
        let mut bench = Bench::default();
        bench.wall();
        let mut tool = OpeningTool::of_kind(OpeningKind::Door);
        let host = bench
            .state
            .document
            .elements()
            .next()
            .map(|(id, _)| id)
            .expect("a wall");
        tool.set_pick(crate::command::tools::Pick::Element {
            element: host,
            at: DVec3::ZERO,
        });
        tool.advance(&Answer::Point(DVec3::ZERO));
        tool.set_option("Width", Some("0.9"));
        tool.set_option("Height", Some("2.1"));
        tool.advance(&Answer::Number(2.5));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        let cut = 0.9 * 0.2 * 2.1;
        let before = 5.0 * 0.2 * 3.0;
        assert!(
            (bench.host_volume() - (before - cut)).abs() < 1.0e-9,
            "{} m3",
            bench.host_volume()
        );
    }

    /// A window is the other default pair and the other registration of the
    /// one tool: 1200 x 1200 at the clicked height, minted as an `Opening`
    /// exactly as the door is.
    #[test]
    fn a_window_mints_at_its_own_defaults_at_the_clicked_height() {
        let mut bench = Bench::default();
        bench.wall();
        let before = 5.0 * 0.2 * 3.0;
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Window,
                DVec3::new(2.5, 0.0, 0.9), // clicked at sill height
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        let cut = 1.2 * 0.2 * 1.2;
        assert!(
            (bench.host_volume() - (before - cut)).abs() < 1.0e-9,
            "{} m3",
            bench.host_volume()
        );
    }

    /// The level the opening lands on is the storey its own underside sits
    /// on: a window clicked at the storey elevation on a wall that rises
    /// from it lands on that storey, which is the shared elevation rule
    /// re-asked on the opening's own base.
    #[test]
    fn the_opening_lands_on_the_storey_its_underside_sits_on() {
        let mut bench = Bench::default();
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));
        // A wall standing on the storey, rising past the window's head.
        bench.wall_at(DVec3::new(0.0, 0.0, 3.0), 4.0);
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Window,
                DVec3::new(2.5, 0.0, 3.0),
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        let opening = bench
            .state
            .document
            .elements()
            .find(|(_, element)| element.class().is_void())
            .map(|(_, element)| element)
            .expect("the opening");
        assert_eq!(opening.level(), Some(first));
    }

    /// Enter before the along answer ends the run with nothing drawn and
    /// says `Nothing` — the runner's rule for every tool, so no record is
    /// taken for a command that changed nothing.
    #[test]
    fn an_unfinished_run_mints_nothing() {
        let mut bench = Bench::default();
        bench.wall();
        let mut tool = OpeningTool::of_kind(OpeningKind::Door);
        let host = bench
            .state
            .document
            .elements()
            .next()
            .map(|(id, _)| id)
            .expect("a wall");
        tool.set_pick(crate::command::tools::Pick::Element {
            element: host,
            at: DVec3::ZERO,
        });
        tool.advance(&Answer::Point(DVec3::ZERO));
        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Ok(Effect::Nothing),
            "no along answer: nothing drawn"
        );
        assert_eq!(bench.element_count(), 1, "the wall alone");
    }

    // -- TOOL-280: the run mints the filling element beside the opening ----

    /// The done-condition, whole: one `Door` run is three elements — the
    /// host, the opening (class forced) and the door filling it — with the
    /// `Fills` edge linked both ways, the door carrying the **void's own
    /// solid** (not a second block: two solids in the topology serve the
    /// three elements, the cut host's and the shared void's), the host cut
    /// exactly once, and the document validating.
    #[test]
    fn a_door_run_mints_the_opening_and_the_door_filling_it() {
        let mut bench = Bench::default();
        let host = bench.wall();
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Door,
                DVec3::new(2.5, 0.0, 0.0),
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        assert_eq!(bench.element_count(), 3, "host, opening and door");
        let opening = bench
            .state
            .document
            .elements()
            .find(|(_, element)| element.class().is_void())
            .map(|(id, _)| id)
            .expect("the opening");
        let door = bench.state.document.filling_of(opening).expect("filled");
        let door_element = bench.state.document.element(door).expect("live");
        assert_eq!(door_element.class(), ElementClass::Door);
        assert_eq!(bench.state.document.filled_by(door), Some(opening));
        assert_eq!(bench.state.document.host_of(opening), Some(host));
        // The door carries the void's own solid — the authored placeholder
        // TOOL-216 scopes — and its level is the opening's.
        let opening_element = bench.state.document.element(opening).expect("live");
        assert_eq!(door_element.solid(), opening_element.solid());
        assert_eq!(door_element.level(), opening_element.level());
        // Two solids in the topology, not three: the cut host and the void
        // the opening and door share — the door's swept block is gone (the
        // mark-and-sweep rule `fill_opening` applies to its own mint's
        // solid), the host's pre-cut solid went with the cut, and no second
        // subtraction ran. The same count the mint's own TOOL-216 test pins.
        assert_eq!(bench.state.topology.solids().len(), 2);
        assert_eq!(bench.state.document.validate(), Vec::new());
    }

    /// A `Window` run is the other kind on exactly the same contract: the
    /// filling mints as an `ElementClass::Window`, at the clicked height.
    #[test]
    fn a_window_run_mints_the_opening_and_the_window_filling_it() {
        let mut bench = Bench::default();
        bench.wall();
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Window,
                DVec3::new(2.5, 0.0, 0.9),
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        assert_eq!(bench.element_count(), 3, "host, opening and window");
        let opening = bench
            .state
            .document
            .elements()
            .find(|(_, element)| element.class().is_void())
            .map(|(id, _)| id)
            .expect("the opening");
        let window = bench.state.document.filling_of(opening).expect("filled");
        assert_eq!(
            bench.state.document.element(window).expect("live").class(),
            ElementClass::Window
        );
        assert_eq!(bench.state.document.validate(), Vec::new());
    }

    /// The level the opening lands on is the level the filling lands on: one
    /// resolution answers for both, so a window clicked at the storey
    /// elevation seats its filling on that storey beside it.
    #[test]
    fn the_filling_lands_on_the_openings_storey() {
        let mut bench = Bench::default();
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));
        bench.wall_at(DVec3::new(0.0, 0.0, 3.0), 4.0);
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Window,
                DVec3::new(2.5, 0.0, 3.0),
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        let opening = bench
            .state
            .document
            .elements()
            .find(|(_, element)| element.class().is_void())
            .map(|(id, _)| id)
            .expect("the opening");
        let window = bench.state.document.filling_of(opening).expect("filled");
        assert_eq!(
            bench.state.document.element(window).expect("live").level(),
            Some(first)
        );
    }

    /// A typed `Class=` governs the *opening's* override — never the
    /// filling's: `Door Class=CurtainWallPanel`-style input keeps the typed
    /// class on the void and the door is still a door. The filling then
    /// *refuses* its fill (the void is no longer an `Opening`, so the probe
    /// finds nothing it may fill) and the run still stands — the hole is
    /// real whether or not what closes it could be named.
    #[test]
    fn a_typed_class_governs_the_opening_never_the_filling() {
        let mut bench = Bench::default();
        let host = bench.wall();
        let mut tool = OpeningTool::of_kind(OpeningKind::Door);
        tool.set_pick(crate::command::tools::Pick::Element {
            element: host,
            at: DVec3::new(2.5, 0.0, 0.0),
        });
        tool.advance(&Answer::Point(DVec3::new(2.5, 0.0, 0.0)));
        tool.set_option("Class", Some("Generic"));
        tool.advance(&Answer::Number(2.5));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        // The void carries the typed class — `Generic` is not a void, so no
        // element reads `is_void` here — and nothing fills it: the probe's
        // class rule (`is_void`) found no opening to fill, the filling's mint
        // refused, and the door was un-minted by the mint's own rule — one
        // run, one typed hole, two elements.
        let classes: Vec<ElementClass> = bench
            .state
            .document
            .elements()
            .map(|(_, element)| element.class())
            .collect();
        assert_eq!(classes, [ElementClass::Wall, ElementClass::Generic]);
        let void = bench
            .state
            .document
            .elements()
            .map(|(id, _)| id)
            .find(|&id| {
                bench.state.document.element(id).expect("live").class() == ElementClass::Generic
            })
            .expect("the typed void");
        assert_eq!(bench.state.document.filling_of(void), None);
        assert_eq!(bench.element_count(), 2, "host and the typed void");
        assert_eq!(bench.state.document.validate(), Vec::new());
    }

    /// One undo record restores the wall whole: the runner's `Snapshot` the
    /// run reported once takes back the opening, the filling and the cut in
    /// one restore — the three elements and their two relations are one
    /// command's product, taken back as one.
    #[test]
    fn undoing_a_run_restores_the_wall_without_opening_or_filling() {
        let mut bench = Bench::default();
        let host = bench.wall();
        let before = bench.state.clone();
        assert_eq!(
            drive(
                &mut bench,
                OpeningKind::Door,
                DVec3::new(2.5, 0.0, 0.0),
                AlongAnswer::Typed(2.5),
            ),
            Ok(Effect::Model)
        );
        assert_eq!(bench.element_count(), 3);

        bench.state = before.clone();
        assert_eq!(bench.element_count(), 1, "the wall alone");
        let solid = bench
            .state
            .document
            .element(host)
            .expect("live")
            .solid()
            .expect("geometry");
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!((volume - 3.0).abs() < 1.0e-9, "{volume} m3: the whole wall");
        assert_eq!(bench.state.document.validate(), Vec::new());
    }
}
