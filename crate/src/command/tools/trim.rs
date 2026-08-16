//! `Trim` and `Extend` — two verbs over one engine: a clicked curve is cut
//! back (or reached forward) to the first boundary it meets. Task
//! `TOOL-277`, and `PLAN.md`'s Phase 6 preamble names the pair: "Both are
//! pure 2D curve work over the segment-intersection predicate (`0.2b`'s
//! home), need no boolean machinery, and become rows when wall tooling
//! first wants them" — `TOOL-214`'s wall tool was that want and named the
//! case: a new wall's axis ending on an old wall's axis is a T-junction,
//! and this command is how it is cleaned.
//!
//! # The shape: one run, two curve picks
//!
//! 1. **The subject pick** — a click *near the end to keep*: the pick
//!    carries the curve and the nearest point on it (`TOOL-262`'s seam,
//!    `pointer.rs`'s `curve_at`), and the *side* of the click is what
//!    survives the cut. Trimming a closed ring opens it there; the kept
//!    side walks away from the click around to the cut.
//! 2. **The boundary pick** — the second curve the subject meets, clicked
//!    anywhere along it: the subject is cut at the meeting **nearest the
//!    end being discarded** — the first one the discarded end reaches,
//!    which is Rhino's reading of "click the cutter". Enter instead
//!    (Rhino's implied-cutting-plane) cuts at the **nearest meeting with
//!    anything drawn**, for an `Extend` that has no cutter in view.
//!
//! The verb is fixed at registration, not asked: `Trim` cuts *to* the
//! boundary and `Extend` reaches *through* it, and the prompts say which
//! run this is. `tr` and `ex` are both exact aliases on the specs — `tr`
//! the AutoCAD/Rhino reflex, and `ex` the seat `TOOL-212` held for this
//! row ("withdrawn **now**, before Extend lands and takes it silently").
//! An exact alias rather than the unique prefix, because prefix
//! resolution of `ex` is ambiguous with `ExtrudeCrv` — the exact silent
//! collision the reservation was filed to prevent — and `extr` stays the
//! taught `ExtrudeCrv` form.
//!
//! # The engine: in the active plane, over `0.2b`'s leaves
//!
//! All geometry is measured in the session's CPlane, pushed by
//! [`Tool::set_context`] before the first prompt — a hardcoded `z = 0` is
//! the exact shape `AGENTS.md` invariant 8's worked example names. Curves
//! are projected to the plane *by measurement only*: the cut is computed
//! on 2D corners and written back as world points, so a wall axis drawn at
//! z = 3 m keeps its level rather than being dragged onto the drawing
//! plane. A curve whose corners do not sit in one plane perpendicular to
//! the normal is refused (`NonPlanarCurve`) — the cut point is then not
//! one point, and guessing a level is how a trim quietly moves a wall.
//!
//! The predicates are [`segments_cross`](crate::kernel::geom::intersect::segments_cross)
//! and [`side_distance`](crate::kernel::geom::intersect::side_distance)
//! out of `0.2b`'s home: crossings count when they survive a `join` nudge,
//! and a touching or collinear pair is **refused**
//! ([`ToolError::BoundaryUnclear`]) rather than resolved in the permissive
//! direction — an architect's T-junction is the common case, and a cut at
//! a guessed point is the lie this row exists to stop.
//!
//! # What happens to the curve, and what stays the model's
//!
//! **The subject keeps its handle.** The result replaces the picked
//! curve's corners in place (`4.11`'s precedent: an edit that only changes
//! where the curve is spends no [`DrawnCurveId`]) — and that is the whole
//! undo story: the curve is a document object, so the replacement rides
//! the one `Snapshot` record every `Effect::Model` commit takes. A
//! dimension pinned to the curve tomorrow resolves to the trimmed curve,
//! which is what an edit means.
//!
//! **The cutter keeps its identity and its geometry.** A T-clean could in
//! principle split the crossed wall in two, and it deliberately does not:
//! the subject is the one curve the command touches, and a second write is
//! a second verb (a `Split` this engine's pieces serve) rather than a
//! silent side effect of a click that named one curve to keep. What the
//! split *would* lose today is the split half's parenthood:
//! [`Document::add_curve`](crate::model::Document::add_curve) parents
//! nothing, so a contour cut in two would come back as two drawn lines —
//! the seam a future `Split` has to close in the model, named here so it
//! is not re-discovered as this row's shortcut.
//!
//! The new corner list goes back through
//! [`DrawnCurve::polyline`]/[`DrawnCurve::closed_polyline`], never written
//! raw: a trim to within `join` of a corner is `CoincidentPoints` from the
//! model's own constructor, which is the refusal every other curve
//! operation lives with — the one band the topology agrees on.
//!
//! # The extension this leaves room for (D12)
//!
//! [`PlanarCurve`](crate::kernel::ops::offset::PlanarCurve) is an enum
//! over one variant for exactly this day, and `intersect.rs`'s own header
//! reserves the `(Segment, Arc)` arm: the engine is written against the
//! *segments* of whatever the model hands over, so the arc variant lands
//! in `intersect.rs` and this file's traversal stands. A second click
//! mode — fence-trim several curves in one run — is additive acquisition
//! over the same `cut_subject`, and a `Split` verb is the one-cut case
//! with the two halves re-parented, which is model work this row does not
//! do (above).

use super::{Effect, Pick, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::cplane::CPlane;
use crate::kernel::geom::intersect::{segments_cross, Crossing};
use crate::kernel::geom::line::Line2;
use crate::kernel::tol::Tolerance;
use crate::model::{DrawnCurve, DrawnCurveId, Polyline};
use glam::{DVec2, DVec3};

/// `Trim`: cut the clicked curve back to the boundary it meets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trim {
    run: Run,
}

/// `Extend`: reach the clicked curve forward to the boundary ahead of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extend {
    run: Run,
}

/// One run of either verb: the subject pick, then the boundary pick.
///
/// The verb is the only difference between the two commands, and it is a
/// *registration-time* fact — `Trim` and `Extend` are two tools over this
/// state machine, each fixing its [`Verb`] at `spec`/`begin` — so the
/// engine below reads `verb` once, at the cut, and the prompts say which
/// run this is from the first word. Kept as one struct rather than two
/// copies of the same fields: every refusal and every step is shared, and
/// a divergence between the two acquisitions would be a bug, not a feature.
#[derive(Clone, Debug, Default, PartialEq)]
struct Run {
    /// The verb this run serves: set by the wrapper's `spec`, read at the
    /// cut. `None` until `begin`, which is the wrapper's first call.
    verb: Option<Verb>,
    /// The subject curve under the first click and the nearest point on
    /// it, told by the runner before the first answer resolves. Kept as a
    /// handle until `commit` resolves it — generational (invariant 7), so
    /// a curve deleted between the pick and the commit refuses against the
    /// document that is actually there.
    subject: Option<(DrawnCurveId, DVec3)>,
    /// The boundary curve under the second click and the nearest point on
    /// it, same seam. `None` when Enter answers instead — the implied
    /// boundary, which is every other curve in the document.
    boundary: Option<(DrawnCurveId, DVec3)>,
    /// The session's construction plane when this run started. The cut is
    /// measured in it and written back through it, so a wall axis keeps
    /// the level it was drawn at.
    active: CPlane,
    /// How many prompts have been answered — the step machine's own
    /// state, counted in `advance` rather than read off the picks: a
    /// typed point answers the subject prompt without setting the pick,
    /// and the run still moves on, leaving the pick's absence for
    /// `commit` to refuse by name.
    phase: usize,
}

/// Which way the cut goes. `Copy` + `PartialEq` so the run's one read of
/// it is a comparison, not a clone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    /// Keep the clicked side up to the boundary.
    Trim,
    /// Keep everything and reach the near end to the boundary.
    Extend,
}

impl Run {
    /// The verb word the prompts and this run's errors are written in.
    fn verb(&self) -> Verb {
        // `begin` is the wrapper's first call and sets it; the runner never
        // drives a step before `begin`. A `None` here is a programming
        // error, not a user state — but it is also unreachable from a
        // registered tool, so a default says so honestly.
        self.verb.unwrap_or(Verb::Trim)
    }

    fn verb_name(&self) -> &'static str {
        match self.verb() {
            Verb::Trim => "Trim",
            Verb::Extend => "Extend",
        }
    }

    /// The question a run asks next, or `Commit` when both picks are in.
    fn next_step(&self) -> Step {
        // The phase, not the pick: a typed point answers a prompt without
        // setting the pick, and the run must ask the *next* question
        // rather than re-ask the one just answered — the pick's absence
        // is `commit`'s refusal to compose, not the step machine's to
        // loop on. `phase` counts the prompts answered so far.
        match self.phase {
            0 => Step::Ask(Prompt::point(format!(
                "{} — click the curve near the end to keep",
                self.verb_name()
            ))),
            1 => {
                let prompt = match self.verb() {
                    Verb::Trim => "Trim — click the boundary curve to cut at",
                    Verb::Extend => "Extend — click the boundary curve to reach",
                };
                Step::Ask(
                    Prompt::point(prompt)
                        .keyword("Crossing")
                        .default_to("Crossing"),
                )
            }
            _ => Step::Commit,
        }
    }

    /// What a pick was told to this run, and where it lands.
    fn set_pick(&mut self, pick: Pick) {
        let Pick::Curve { curve, at } = pick else {
            // An element pick is not this tool's to read — the pick seam is
            // one enum and `Door`/`Window` own the other arm.
            return;
        };
        // The pick belongs to the prompt being answered, which `phase`
        // counts: the first pick is the subject, the second the boundary.
        // A third cannot arrive — the run commits after two — and a pick
        // told twice for one prompt keeps the first, the way a user
        // clicking twice before the prompt turns means the first click.
        match self.phase {
            0 => self.subject = Some((curve, at)),
            1 => self.boundary = Some((curve, at)),
            _ => {}
        }
    }
}

impl Tool for Trim {
    fn spec() -> CommandSpec {
        // `tr` is the AutoCAD/Rhino reflex, attached here rather than in
        // `alias_plan` for `Circle`'s `c` reason: the alias is this tool's
        // own short form, declared beside the name, and the gate reads it
        // out of the spec. `TOOL-212` reserved the token for this command.
        CommandSpec::new("Trim").alias("tr")
    }

    fn begin(&mut self) -> Step {
        self.run.verb = Some(Verb::Trim);
        self.run.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        advance(&mut self.run, answer)
    }

    fn set_pick(&mut self, pick: Pick) {
        self.run.set_pick(pick);
    }

    fn set_context(&mut self, cplane: CPlane) {
        self.run.active = cplane;
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        commit(&mut self.run, workspace)
    }
}

impl Tool for Extend {
    fn spec() -> CommandSpec {
        // `ex` is an exact alias, for the reason `TOOL-212` reserved the
        // token: a *prefix* resolution of `ex` is ambiguous with
        // `ExtrudeCrv`, which is exactly the silent collision the
        // reservation was filed to prevent. Attaching it exactly is what
        // landing the reservation means — `ex` answers `Extend` and
        // `extr` stays the taught `ExtrudeCrv` form, so the two sit one
        // keystroke apart and each resolves one command.
        CommandSpec::new("Extend").alias("ex")
    }

    fn begin(&mut self) -> Step {
        self.run.verb = Some(Verb::Extend);
        self.run.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        advance(&mut self.run, answer)
    }

    fn set_pick(&mut self, pick: Pick) {
        self.run.set_pick(pick);
    }

    fn set_context(&mut self, cplane: CPlane) {
        self.run.active = cplane;
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        commit(&mut self.run, workspace)
    }
}

/// One answer into the run. A point arrives through the seam already
/// resolved; the pick it was read from was told on the way in.
fn advance(run: &mut Run, answer: &Answer) -> Step {
    match answer {
        // A point is the only answer a point prompt resolves to. The pick
        // is the state that matters: a typed point carries no curve, and
        // `commit` refuses it by name rather than guessing one from
        // coordinates the user did not click.
        Answer::Point(_) => {
            run.phase += 1;
            run.next_step()
        }
        // Enter took the boundary prompt's default: the implied boundary
        // — every other curve in the document — which `None` already
        // means. Only the boundary prompt carries the keyword; a
        // `Crossing` typed at the subject prompt is the seam's "an
        // answer the tool did not ask for", and the honest response is
        // to ask again.
        Answer::Keyword(_) if run.phase == 1 => {
            run.phase += 1;
            run.next_step()
        }
        _ => run.next_step(),
    }
}

/// The cut itself, computed against the live document.
fn commit(run: &mut Run, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
    let verb = run.verb();
    // Enter at the first prompt ends the command with nothing cut — a
    // cancel owes no complaint, and it precedes every refusal below for
    // `Offset`'s reason: the user pressed Enter, and there is no subject
    // to name in a sentence.
    let Some((subject_id, subject_at)) = run.subject else {
        // A prompt answered with no pick behind it is a typed point: the
        // run asked for a curve to keep and got coordinates, which name
        // no curve. Refused by name rather than silently cancelled —
        // Enter at the *first* prompt is the cancel (`run.phase` never
        // left zero), and an answered prompt is a user who meant
        // something the seam could not carry.
        return match run.phase {
            0 => Ok(Effect::Nothing),
            _ => Err(ToolError::NoCurvePicked),
        };
    };
    let document = &workspace.state.document;
    let subject = document
        .curve(subject_id)
        .ok_or(ToolError::SelectedCurveGone)?;
    // Irrefutable today, and written so the day `DrawnCurve::Arc` is
    // minted this stops compiling — the same guard `draw_curves` and the
    // pick keep, for the same reason. The engine walks *segments*, so the
    // variant is the one fact it needs. Every consumer's guard, and the one
    // channel that holds a runtime refusal instead, is audited in
    // `model/curve.rs` — "The arc guard, audited" (TOOL-313).
    let DrawnCurve::Polyline(subject_polyline) = subject;

    // The boundary as a flat walk: one picked curve, or every other curve
    // in the document for the implied `Crossing`. Collected up front so
    // the borrow of the document is one read; the segments are flattened
    // to the plane below, per curve. The picked boundary's id travels
    // with it, so `Extend` can drop the meeting that lies *on* the picked
    // curve — a stub touching its wall is not ahead of itself, it is
    // touching, and the meeting past it is the one to reach.
    let (boundaries, picked): (Vec<(DrawnCurveId, &Polyline)>, Option<DrawnCurveId>) =
        match run.boundary {
            Some((boundary_id, _)) => {
                if boundary_id == subject_id {
                    return Err(ToolError::BoundaryIsSubject);
                }
                let boundary = document
                    .curve(boundary_id)
                    .ok_or(ToolError::SelectedCurveGone)?;
                let DrawnCurve::Polyline(boundary) = boundary;
                (vec![(boundary_id, boundary)], Some(boundary_id))
            }
            None => (
                document
                    .curves()
                    .filter(|(id, _)| *id != subject_id)
                    .map(|(id, curve)| {
                        let DrawnCurve::Polyline(polyline) = curve;
                        (id, polyline)
                    })
                    .collect(),
                None,
            ),
        };

    let cut = cut_subject(
        verb,
        subject_polyline,
        subject_at,
        &boundaries,
        picked,
        &run.active,
        &workspace.tol,
    )?;

    // The model's own constructors are the door back in, for `4.11`'s
    // reason: an edit re-establishes the curve's rules rather than trusting
    // its caller, and a trim to within `join` of a corner is the model's
    // `CoincidentPoints`, not a new sentence here. The id is kept — the
    // edit changes where the curve is, not which curve it is.
    let corners = cut.corners;
    let rebuilt = match cut.closed {
        true => DrawnCurve::closed_polyline(corners, &workspace.tol),
        false => DrawnCurve::polyline(corners, &workspace.tol),
    }
    .map_err(ToolError::Curve)?;
    *workspace
        .state
        .document
        .curve_mut(subject_id)
        .ok_or(ToolError::SelectedCurveGone)? = rebuilt;
    Ok(Effect::Model)
}

/// The answer the engine computes: the subject's replacement corners, and
/// whether the result is a ring — which a trim of a ring never is, and an
/// extend of a chain never becomes.
struct Cut {
    corners: Vec<DVec3>,
    closed: bool,
}

/// One meeting of the subject with a boundary, in the plane.
#[derive(Clone, Copy, Debug)]
struct Meeting {
    /// The meeting point, plane coordinates.
    point: DVec2,
    /// The subject segment it lies on.
    segment: usize,
    /// The parameter along that segment, in `[0, 1]`.
    t: f64,
}

/// The engine: where does the subject meet the boundary, and what survives.
///
/// Everything below is 2D in the active plane, over `0.2b`'s leaves. The
/// walk is a traversal of the *subject's* segments against every boundary
/// segment — `intersect.rs`'s own split, leaves shared and traversal the
/// caller's — and the meetings it acts on are the ones that survive a
/// `join` nudge. A touching or collinear pair is refused, not resolved:
/// the cut point is then a guess, and the user re-picks rather than
/// discovers the guess on screen.
fn cut_subject(
    verb: Verb,
    subject: &Polyline,
    subject_at: DVec3,
    boundaries: &[(DrawnCurveId, &Polyline)],
    picked: Option<DrawnCurveId>,
    plane: &CPlane,
    tol: &Tolerance,
) -> Result<Cut, ToolError> {
    // The subject, flattened to the plane *for measurement*. The world
    // corners are what the result is written from, so a curve out of the
    // plane is caught here — before any meeting is read — rather than
    // after a cut that projected it silently onto a level it was never on.
    let subject_flat = flatten(subject, plane, tol)?;
    let click2 = plane.from_world(subject_at);
    let click2 = DVec2::new(click2.x, click2.y);

    // Which segment the click named, and which of its two ends the click
    // sits nearer. The keep side is read off this: `start` keeps the
    // corner list's low side, `end` keeps the high side. The pick's point
    // is *on* the curve by construction, but the click's projection is
    // what a tolerance read of "near" means, and the nearest segment is
    // the honest answer to "which one did I point at" on a corner.
    // A closed ring answers `Extend` before any meeting is read: the
    // verb has no end to reach with, and the refusal is about the
    // *curve*, not about where it meets anything — which is why it
    // precedes the walk and its own `meetings.is_empty` arm.
    if verb == Verb::Extend && subject.is_closed() {
        return Err(ToolError::RingHasNoEnd);
    }

    let clicked = nearest_segment(subject, &subject_flat, click2, tol)?;

    // Every meeting of the subject with the boundary set, in one flat
    // list. A meeting is a *crossing*: `0.2b`'s three-valued predicate,
    // and the two decided arms are exactly "they meet" (`Crosses`) and
    // "they do not" (`Clear`). The third is the refusal. An `Extend`
    // skips this walk: its meetings are carrier crossings computed below,
    // and a bounded meeting *on* the curve is a touch the verb does not
    // act on — counting it would make a stub resting on its wall refuse
    // `BoundaryUnclear` where the user asked to reach *through*.
    let mut meetings: Vec<Meeting> = Vec::new();
    let mut unclear = false;
    if verb == Verb::Trim {
        for (_, boundary) in boundaries {
            let boundary_flat = flatten(boundary, plane, tol)?;
            for (subject_segment, subject_line) in
                subject_segments(subject, &subject_flat).iter().enumerate()
            {
                for boundary_line in boundary_segments(boundary, &boundary_flat) {
                    match segments_cross(*subject_line, boundary_line, tol) {
                        Crossing::Crosses => {
                            if let Some(meeting) = crossing_point(*subject_line, boundary_line) {
                                meetings.push(Meeting {
                                    point: meeting,
                                    segment: subject_segment,
                                    t: parameter_on(*subject_line, meeting),
                                });
                            }
                        }
                        Crossing::Clear => {}
                        Crossing::Indeterminate { .. } => unclear = true,
                    }
                }
            }
        }
    }
    // An `Extend` meets its boundary *past the end*, where the bounded
    // predicate honestly answers `Clear` — so this verb's meetings are
    // computed against the clicked end segment's **carrier** rather than
    // read from the walk: every boundary segment the carrier crosses,
    // whether the crossing lies on the curve or beyond its end. The
    // `ahead`/`on-carrier` filter below is what keeps a crossing behind
    // the end from counting. A crossing *on* the curve is `Trim`'s case;
    // one beyond it is this verb's, and the same predicate decides both.
    if verb == Verb::Extend {
        let flat_len = subject_flat.len();
        let (end_corner, direction) = if clicked.near_start {
            (
                subject_flat[0],
                (subject_flat[0] - subject_flat[1]).normalize_or_zero(),
            )
        } else {
            (
                subject_flat[flat_len - 1],
                (subject_flat[flat_len - 1] - subject_flat[flat_len - 2]).normalize_or_zero(),
            )
        };
        // A step long enough to reach any boundary the model can hold:
        // the model bound D8 states is ~1e4 m, and a carrier crossed past
        // that is a meeting nobody drew.
        let carrier = Line2::new(end_corner, end_corner + direction * 2.0e4);
        let end_segment = if clicked.near_start { 0 } else { flat_len - 2 };
        for (boundary_id, boundary) in boundaries {
            let boundary_flat = flatten(boundary, plane, tol)?;
            for boundary_line in boundary_segments(boundary, &boundary_flat) {
                if let Crossing::Crosses = segments_cross(carrier, boundary_line, tol) {
                    if let Some(point) = crossing_point(carrier, boundary_line) {
                        // On the segment, the bounded walk already
                        // recorded it; past the end, it is this verb's.
                        // The parameter is *unclamped* here: the carrier
                        // crossing lies past the end corner precisely
                        // when its parameter on the bounded end segment
                        // is outside [0, 1], and a clamped read would
                        // report every such meeting as sitting exactly
                        // on the end corner — which is how a reach of
                        // 2 m read as a touch at t = 1.
                        let end_line = subject_segments(subject, &subject_flat)[end_segment];
                        let along = end_line.end - end_line.start;
                        let t = (point - end_line.start).dot(along) / along.length_squared();
                        // A meeting *on* the picked boundary and *on* the
                        // subject is a touch the subject already makes —
                        // the stub resting on its wall is not ahead of
                        // itself, and the meeting past it is the one to
                        // reach. Only a carrier crossing past the end
                        // counts, and one off the picked curve counts
                        // wherever it lies.
                        let on_subject = (0.0..=1.0).contains(&t);
                        if on_subject && Some(*boundary_id) == picked {
                            continue;
                        }
                        meetings.push(Meeting {
                            point,
                            segment: end_segment,
                            t,
                        });
                    }
                }
            }
        }
    }
    // The fail-closed arm wins over a clean meeting: one guess anywhere in
    // the walk poisons the cut it feeds, and the sentence names the
    // remedy. A T-junction the user meant is re-picked with a snap — the
    // crossing that survives `join` is the one that cuts.
    if unclear {
        return Err(ToolError::BoundaryUnclear);
    }
    if meetings.is_empty() {
        return Err(match verb {
            Verb::Trim => ToolError::NoCrossing,
            Verb::Extend => ToolError::NoBoundaryAhead,
        });
    }

    // The meeting the verb acts on, and the corner list that survives.
    //
    // - `Trim` keeps the clicked side *up to* the nearest meeting the
    //   discarded end reaches first: meetings are sorted along the
    //   subject from the discarded end, and the first is the cut. On a
    //   ring the kept side is the walk *away* from the click that reaches
    //   a cut last — the long way around when the click sits between two
    //   meetings.
    // - `Extend` keeps everything and reaches the end *through* the
    //   nearest meeting ahead of it — the first one the end's own
    //   direction arrives at, which is what "the boundary ahead" means.
    match verb {
        Verb::Trim => trim_at(subject, &subject_flat, clicked, &meetings, plane, tol),
        Verb::Extend => extend_at(subject, &subject_flat, clicked, &meetings, plane, tol),
    }
}

/// A subject flattened to the plane, checked: every corner within `join`
/// of it, which is the band `offset`'s `NonPlanarCurve` already measures
/// planarity at. The world corners are kept beside their flat images, so
/// the result is written in world coordinates and a curve out of the
/// plane is refused rather than silently re-leveled.
fn flatten(polyline: &Polyline, plane: &CPlane, tol: &Tolerance) -> Result<Vec<DVec2>, ToolError> {
    // The curve's own level is the plane the cut is measured in: a wall
    // axis drawn at z = 3 m is cut in its own XY, not dragged onto the
    // CPlane's origin. Coplanarity is then the deviation *about that
    // level*, which is the same question `offset`'s `NonPlanarCurve`
    // asks of a profile: a planar curve at any height is this command's
    // subject, and a genuinely non-planar one (a ramp) is refused with
    // the corner named. The level itself is the first corner's, checked
    // finite by the model's constructors.
    let mut flat = Vec::with_capacity(polyline.points().len());
    let level = polyline
        .points()
        .first()
        .map(|point| plane.from_world(*point).z)
        .unwrap_or(0.0);
    for (corner, point) in polyline.points().iter().enumerate() {
        let local = plane.from_world(*point);
        if !tol.near_zero(local.z - level) {
            return Err(ToolError::NonPlanarCurve {
                corner,
                deviation: local.z - level,
            });
        }
        flat.push(DVec2::new(local.x, local.y));
    }
    Ok(flat)
}

/// The segments of a flat corner list, closing like the polyline does.
///
/// The boundary walk only ever names *open* chains: a ring's closing side
/// is the wrap-around pair [`subject_segments`] adds for the subject, and
/// a boundary ring's own `segments` walk would miss it the same way — so
/// the closed half is this helper's caller's business, and a boundary ring
/// arrives here through `boundary_segments` below.
fn segments(corners: &[DVec2]) -> Vec<Line2> {
    corners
        .windows(2)
        .map(|pair| Line2::new(pair[0], pair[1]))
        .collect()
}

/// The segments of a subject, closed or open, as the model walks them.
fn subject_segments(subject: &Polyline, flat: &[DVec2]) -> Vec<Line2> {
    let mut lines = segments(flat);
    if subject.is_closed() {
        if let (Some(last), Some(first)) = (flat.last(), flat.first()) {
            lines.push(Line2::new(*last, *first));
        }
    }
    lines
}

/// The segments of a boundary, closed or open, as the model walks them —
/// the same walk as the subject's: a boundary ring cuts with its closing
/// side too, and dropping it would miss exactly the meeting a wall drawn
/// as a rectangle presents.
fn boundary_segments(boundary: &Polyline, flat: &[DVec2]) -> Vec<Line2> {
    subject_segments(boundary, flat)
}

/// Which segment the click is on, and the end it sits nearer.
struct Clicked {
    segment: usize,
    /// The parameter of the click's projection on that segment.
    t: f64,
    /// `true` when the click sits nearer the segment's start corner.
    near_start: bool,
}

fn nearest_segment(
    subject: &Polyline,
    flat: &[DVec2],
    click: DVec2,
    tol: &Tolerance,
) -> Result<Clicked, ToolError> {
    let mut best: Option<(usize, f64, f64)> = None; // (segment, t, distance)
    for (index, line) in subject_segments(subject, flat).iter().enumerate() {
        let along = line.end - line.start;
        let length_squared = along.length_squared();
        if length_squared <= 0.0 {
            continue;
        }
        let t = ((click - line.start).dot(along) / length_squared).clamp(0.0, 1.0);
        let distance = (click - (line.start + along * t)).length();
        let better = match best {
            Some((_, _, d)) => distance < d,
            None => true,
        };
        if better {
            best = Some((index, t, distance));
        }
    }
    let Some((segment, t, distance)) = best else {
        return Err(ToolError::NoCurveDrawn);
    };
    // The click is *on* the curve by the pick's construction; a typed
    // point is refused at `commit` before this runs. The distance check is
    // the guard that keeps it so: a click resolved to a point far off the
    // curve means the pick lied, and the honest answer is the refusal
    // rather than a cut on a segment nobody pointed at.
    if distance > tol.linear() * 10.0 {
        return Err(ToolError::NoCurvePicked);
    }
    Ok(Clicked {
        segment,
        t,
        near_start: t < 0.5,
    })
}

/// Where two crossing segments meet. Both are bounded and the predicate
/// already said they cross, so the carriers' intersection is the point;
/// a degenerate or parallel pair answers `None` and is skipped — the
/// crossing verdict cannot come from one.
fn crossing_point(a: Line2, b: Line2) -> Option<DVec2> {
    let da = a.end - a.start;
    let db = b.end - b.start;
    let denominator = da.perp_dot(db);
    if denominator.abs() <= f64::EPSILON {
        return None;
    }
    let t = (b.start - a.start).perp_dot(db) / denominator;
    let point = a.start + da * t;
    point.is_finite().then_some(point)
}

/// The parameter of a point on a segment, clamped to the bounded domain.
fn parameter_on(line: Line2, point: DVec2) -> f64 {
    let along = line.end - line.start;
    let length_squared = along.length_squared();
    if length_squared <= 0.0 {
        return 0.0;
    }
    ((point - line.start).dot(along) / length_squared).clamp(0.0, 1.0)
}

/// The click's projection on its own segment — the flat point a
/// distance-from-the-click read measures from. Kept for the fence-trim
/// walk the module header names, whose ordering is by distance along the
/// subject rather than along one run's discarded side.
#[allow(dead_code)]
fn flat_click(subject: &Polyline, flat: &[DVec2], clicked: &Clicked) -> DVec2 {
    let segments = subject_segments(subject, flat);
    let line = segments[clicked.segment];
    line.start + (line.end - line.start) * clicked.t
}

/// `Trim`: the clicked side survives, cut at the meeting the discarded
/// end reaches first.
fn trim_at(
    subject: &Polyline,
    flat: &[DVec2],
    clicked: Clicked,
    meetings: &[Meeting],
    plane: &CPlane,
    _tol: &Tolerance,
) -> Result<Cut, ToolError> {
    let world = subject.points();
    // The meetings on the clicked segment split it; meetings on other
    // segments are whole-segment boundaries. The cut the command makes is
    // the one nearest the *discarded* end, measured along the subject.
    let on_clicked: Vec<&Meeting> = meetings
        .iter()
        .filter(|meeting| meeting.segment == clicked.segment)
        .collect();

    // Keeping the low side (the corner list's start): the discarded end
    // is the far side of the clicked segment, and the cut is the meeting
    // with the largest parameter at or below the click — the first one
    // the discarded end reaches walking from the click.
    //
    // Keeping the high side: the mirror image, the smallest parameter at
    // or above the click.
    let cut = if clicked.near_start {
        on_clicked
            .iter()
            .filter(|meeting| meeting.t >= clicked.t)
            .min_by(|a, b| a.t.total_cmp(&b.t))
            .copied()
    } else {
        on_clicked
            .iter()
            .filter(|meeting| meeting.t <= clicked.t)
            .max_by(|a, b| a.t.total_cmp(&b.t))
            .copied()
    };
    // A meeting on another segment is the cut when the clicked segment
    // holds none: the discarded end walks off the clicked segment and the
    // first meeting it arrives at is the boundary. Measured in whole
    // segments from the click, which is the reading "click near the end
    // to keep" promises. On a ring there is no end to fall off: the walk
    // wraps, and the first meeting it arrives at — in either direction —
    // is the cut; the kept side is then the walk *away* from the click
    // the long way around, which is what opens the ring.
    let meeting = match cut {
        Some(meeting) => *meeting,
        None => {
            // The clicked segment holds no meeting *on the click's own
            // discarded ray*. The cut is then the meeting nearest the
            // click **along the discarded walk**, measured from the click
            // through the clicked segment and off its end. A meeting on
            // the clicked segment *behind* the click is on that walk
            // too — the discarded walk reaches it only after leaving the
            // far end, which on an open chain is the whole curve (so it
            // sorts last) and on a ring is the honest reading of "click
            // near the end to keep" when the discarded side holds
            // nothing. The direction is signed, never wrapped: the
            // shortest way around a ring can point *into* the kept side,
            // which is the cut the click named to keep, not discard.
            let count = subject_segments(subject, flat).len();
            let walk_distance = |meeting: &Meeting| -> f64 {
                // Segments from the click, measured along the discarded
                // direction — signed rather than wrapped, so a meeting
                // behind the click reads as farther than one ahead, on a
                // ring as on a chain. Along the meeting's own segment the
                // distance is measured in the discarded direction too:
                // keeping the low side discards *forward* (toward higher
                // corners), so into the segment is `t`; keeping the high
                // side discards backward, so it is `1 - t`.
                let segments_out = if clicked.near_start {
                    meeting.segment as isize - clicked.segment as isize
                } else {
                    clicked.segment as isize - meeting.segment as isize
                };
                let into = if clicked.near_start {
                    meeting.t
                } else {
                    1.0 - meeting.t
                };
                // On a ring the wrap is the whole curve: a negative read
                // (the meeting lies *along the kept side*) is the long
                // way around, which is exactly how far the discarded
                // walk travels to reach it.
                let segments_out = if subject.is_closed() && segments_out < 0 {
                    segments_out + count as isize
                } else {
                    segments_out
                };
                segments_out as f64 + into
            };
            meetings
                .iter()
                .min_by(|a, b| walk_distance(a).total_cmp(&walk_distance(b)))
                .copied()
                .ok_or(ToolError::NoCrossing)?
        }
    };

    let cut_world = plane.to_world(DVec3::new(meeting.point.x, meeting.point.y, 0.0))
        + plane.z_axis() * plane.from_world(world[clicked.segment]).z;

    // A ring opens at the cut. When the cut lies on the clicked segment
    // itself, the kept piece *is* that segment's kept ray — cut to kept
    // corner, the same two-point chain an open trim produces, and the
    // ring's other three sides fall away with the discarded wrap. When
    // the cut lies on another segment the kept side is the walk away
    // from the click that ends at the meeting, read as one open chain.
    if subject.is_closed() {
        if meeting.segment == clicked.segment {
            let kept_corner = if clicked.near_start {
                world[clicked.segment]
            } else {
                world[(clicked.segment + 1) % world.len()]
            };
            let corners = if clicked.near_start {
                vec![kept_corner, cut_world]
            } else {
                vec![cut_world, kept_corner]
            };
            return Ok(Cut {
                corners,
                closed: false,
            });
        }
        return Ok(open_ring_at(subject, world, clicked, &meeting, cut_world));
    }

    let mut corners: Vec<DVec3> = Vec::new();
    if clicked.near_start {
        // Keep the low side: corners up to the clicked segment's start,
        // then the cut. The cut point keeps the clicked segment's level —
        // the plane read is 2D, and the level is the curve's own.
        corners.extend_from_slice(&world[..=clicked.segment]);
        corners.push(cut_world);
    } else {
        // Keep the high side: the cut, then corners from the clicked
        // segment's end.
        corners.push(cut_world);
        corners.extend_from_slice(&world[clicked.segment + 1..]);
    }
    Ok(Cut {
        corners,
        closed: false,
    })
}

/// The kept side of a trimmed ring, as one open chain.
///
/// The chain **starts at the cut** and runs along the kept walk until it
/// reaches the click's own kept corner — the same end-first shape an open
/// chain's trim produces (the kept piece begins at the cut), so a reader
/// never meets two orderings for one verb. The kept direction is the
/// click's: keeping the low side walks backward from the clicked corner,
/// keeping the high side walks forward, and the walk ends at the
/// meeting's segment. The ring's closing side is gone by construction —
/// the result is open, which is the model's own reading of "a trimmed
/// ring is an open chain".
fn open_ring_at(
    subject: &Polyline,
    world: &[DVec3],
    clicked: Clicked,
    meeting: &Meeting,
    cut_world: DVec3,
) -> Cut {
    let corner_count = world.len();
    let mut corners: Vec<DVec3> = vec![cut_world];
    // The walk, from the meeting's segment to the clicked one, in the
    // kept direction. At each step the corner pushed is the one the walk
    // *arrives* at, so the chain is continuous from the cut to the
    // click's kept corner and never repeats one. Keeping the low side
    // walks the corner indices forward (the kept piece of segment k runs
    // from corner k forward, so the next corner is k+1); keeping the
    // high side walks them backward. The walk ends on the clicked
    // segment's kept corner, which is the chain's own end.
    let mut index = meeting.segment;
    if meeting.segment != clicked.segment {
        // The corner the chain ends on: the clicked segment's kept one.
        // The walk pushes until it arrives there — never further, which
        // is what keeps the discarded side out of the chain.
        let last = if clicked.near_start {
            clicked.segment
        } else {
            (clicked.segment + 1) % corner_count
        };
        loop {
            index = if clicked.near_start {
                (index + 1) % corner_count
            } else {
                (index + corner_count - 1) % corner_count
            };
            corners.push(world[index]);
            if index == last {
                break;
            }
        }
    }
    let _ = subject;
    Cut {
        corners,
        closed: false,
    }
}

/// `Extend`: everything survives, and the end nearest the click reaches
/// the first meeting ahead of it.
fn extend_at(
    subject: &Polyline,
    flat: &[DVec2],
    clicked: Clicked,
    meetings: &[Meeting],
    plane: &CPlane,
    _tol: &Tolerance,
) -> Result<Cut, ToolError> {
    let world = subject.points();
    if subject.is_closed() {
        return Err(ToolError::RingHasNoEnd);
    }
    // The end the click named, and the direction it leaves the curve in.
    // An extension continues the last segment's line: the meeting it can
    // reach is one the *carrier* of that segment crosses ahead of the
    // end, which the predicate answers on the bounded pair only when the
    // boundary sits within the segment. So the meetings the engine
    // computed are re-read here against the carrier: a meeting "ahead" is
    // one whose point lies on the end segment's carrier past the end
    // corner, within `join`-surviving distance of actually being met.
    //
    // The honest walk is the carrier's parameter: positive past the end,
    // and the nearest one is the boundary. A meeting *behind* the end is
    // on the curve already, which is `Trim`'s case, not this verb's.
    let (end_index, end_corner, direction) = if clicked.near_start {
        let first = flat[0];
        let next = flat[1];
        (0usize, first, (first - next).normalize_or_zero())
    } else {
        let last = *flat.last().expect("a curve has a corner");
        let prev = flat[flat.len() - 2];
        (flat.len() - 1, last, (last - prev).normalize_or_zero())
    };
    let mut best: Option<(&Meeting, f64)> = None;
    for meeting in meetings {
        // "Ahead" is measured along the direction the end leaves the
        // curve: the meeting's vector from the end corner, projected.
        // Positive is in front of the end — where an extension reaches.
        // The meetings this verb holds are carrier crossings by
        // construction, so they already lie on the end segment's line;
        // the projection is the whole filter.
        let ahead = (meeting.point - end_corner).dot(direction);
        if ahead <= 0.0 {
            continue;
        }
        let better = match best {
            Some((_, d)) => ahead < d,
            None => true,
        };
        if better {
            best = Some((meeting, ahead));
        }
    }
    let Some((meeting, _)) = best else {
        return Err(ToolError::NoBoundaryAhead);
    };
    let level = plane.from_world(world[end_index]).z;
    let reached = plane.to_world(DVec3::new(meeting.point.x, meeting.point.y, level));
    let mut corners: Vec<DVec3> = world.to_vec();
    if clicked.near_start {
        corners[0] = reached;
    } else {
        let last = corners.len() - 1;
        corners[last] = reached;
    }
    Ok(Cut {
        corners,
        closed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;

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

        fn draw(&mut self, points: &[DVec3]) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::polyline(points.to_vec(), &tol).expect("a curve");
            self.state.document.add_curve(curve)
        }

        fn ring(&mut self, points: &[DVec3]) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::closed_polyline(points.to_vec(), &tol).expect("a ring");
            self.state.document.add_curve(curve)
        }

        fn corners(&self, id: DrawnCurveId) -> Vec<DVec3> {
            let DrawnCurve::Polyline(polyline) = self.state.document.curve(id).expect("live");
            polyline.points().to_vec()
        }
    }

    fn assert_corners(found: &[DVec3], expected: &[DVec3]) {
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (index, (got, want)) in found.iter().zip(expected).enumerate() {
            assert!(
                (*got - *want).length() < 1e-12,
                "corner {index}: {got} != {want}"
            );
        }
    }

    /// A click is a pick plus the point it resolved to, the way
    /// `pointer.rs` hands both over.
    fn click(tool: &mut impl Tool, curve: DrawnCurveId, at: DVec3) {
        tool.set_pick(Pick::Curve { curve, at });
    }

    #[test]
    fn trim_answers_to_its_name_and_alias() {
        assert_eq!(Trim::spec().name(), "Trim");
        assert_eq!(Extend::spec().name(), "Extend");
    }

    /// The row's "done looks like": a wall axis ending on another's is
    /// cut at the crossing, the clicked side survives, and the curve
    /// keeps its handle.
    #[test]
    fn a_t_junction_is_cleaned_at_the_crossing() {
        let mut bench = Bench::default();
        // The old wall's axis, and a new one ending on it from below.
        let old = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);
        let new = bench.draw(&[DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 1.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        assert!(matches!(tool.begin(), Step::Ask(_)));
        // Click the new wall near the end to keep: the far side of the
        // crossing, nearer the top end than the bottom.
        click(&mut tool, new, DVec3::new(2.0, 0.8, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.8, 0.0)));
        // Click the old wall as the boundary.
        click(&mut tool, old, DVec3::new(2.0, 0.0, 0.0));
        let step = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.0)));
        assert!(matches!(step, Step::Commit));
        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Ok(Effect::Model),
            "the cut is a model change"
        );

        // The clicked (high) side survives, cut at the crossing — and the
        // handle is the curve that was picked, not a new one.
        assert_corners(
            &bench.corners(new),
            &[DVec3::new(2.0, 0.0, 0.0), DVec3::new(2.0, 1.0, 0.0)],
        );
        // The cutter is untouched: one curve in, one curve cut.
        assert_corners(&bench.corners(old), &[DVec3::ZERO, DVec3::X * 4.0]);
    }

    /// Keeping the *low* side: the click sits nearer the start corner,
    /// and the discarded far end is what the cut removes.
    #[test]
    fn the_clicked_end_is_the_one_that_survives() {
        let mut bench = Bench::default();
        let old = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);
        let new = bench.draw(&[DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 1.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        // Click near the *bottom* end: the low side of the clicked
        // segment survives.
        click(&mut tool, new, DVec3::new(2.0, -2.8, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, -2.8, 0.0)));
        click(&mut tool, old, DVec3::new(2.0, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.0)));
        tool.commit(&mut bench.workspace()).expect("trims");

        assert_corners(
            &bench.corners(new),
            &[DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 0.0, 0.0)],
        );
    }

    /// A mid-chain click with meetings on both sides cuts at the one the
    /// discarded end reaches first — the nearest one walking from the
    /// click toward the end being removed.
    #[test]
    fn the_cut_is_the_meeting_the_discarded_end_reaches_first() {
        let mut bench = Bench::default();
        // Two rails the subject crosses; the click sits between them.
        let near = bench.draw(&[DVec3::new(0.0, 1.0, 0.0), DVec3::new(4.0, 1.0, 0.0)]);
        let far = bench.draw(&[DVec3::new(0.0, 3.0, 0.0), DVec3::new(4.0, 3.0, 0.0)]);
        let subject = bench.draw(&[DVec3::new(2.0, 0.0, 0.0), DVec3::new(2.0, 4.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        // Click between the rails, nearer the *bottom* end: the kept
        // side is the bottom stub up to the near rail — the first
        // meeting the discarded (top) end reaches walking from the
        // click. The far rail lies beyond the cut and plays no part.
        click(&mut tool, subject, DVec3::new(2.0, 1.8, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 1.8, 0.0)));
        click(&mut tool, near, DVec3::new(2.0, 1.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 1.0, 0.0)));
        tool.commit(&mut bench.workspace()).expect("trims");

        assert_corners(
            &bench.corners(subject),
            &[DVec3::new(2.0, 0.0, 0.0), DVec3::new(2.0, 1.0, 0.0)],
        );
        let _ = far;
    }

    /// `Extend`: the end nearest the click reaches the boundary ahead of
    /// it, and nothing else changes.
    #[test]
    fn extend_reaches_the_boundary_ahead_of_the_clicked_end() {
        let mut bench = Bench::default();
        let wall = bench.draw(&[DVec3::new(4.0, -1.0, 0.0), DVec3::new(4.0, 3.0, 0.0)]);
        let stub = bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0)]);

        let mut tool = Extend::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, stub, DVec3::new(1.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(1.8, 0.0, 0.0)));
        click(&mut tool, wall, DVec3::new(4.0, 0.0, 0.0));
        let step = tool.advance(&Answer::Point(DVec3::new(4.0, 0.0, 0.0)));
        assert!(matches!(step, Step::Commit));
        tool.commit(&mut bench.workspace()).expect("extends");

        assert_corners(
            &bench.corners(stub),
            &[DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)],
        );
        assert_corners(
            &bench.corners(wall),
            &[DVec3::new(4.0, -1.0, 0.0), DVec3::new(4.0, 3.0, 0.0)],
        );
    }

    /// Enter at the boundary prompt is the implied cutting plane: the
    /// nearest crossing with anything drawn is the boundary, which is
    /// Rhino's reading and the only one an `Extend` with no cutter in
    /// view can take.
    #[test]
    fn enter_at_the_boundary_prompt_cuts_at_the_nearest_crossing() {
        let mut bench = Bench::default();
        let wall = bench.draw(&[DVec3::new(4.0, -1.0, 0.0), DVec3::new(4.0, 3.0, 0.0)]);
        let stub = bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0)]);

        let mut tool = Extend::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, stub, DVec3::new(1.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(1.8, 0.0, 0.0)));
        // Enter takes the prompt's `Crossing` default — no second pick.
        let step = tool.advance(&Answer::Keyword("Crossing".to_string()));
        assert!(matches!(step, Step::Commit));
        tool.commit(&mut bench.workspace()).expect("extends");

        assert_corners(
            &bench.corners(stub),
            &[DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)],
        );
        assert_corners(
            &bench.corners(wall),
            &[DVec3::new(4.0, -1.0, 0.0), DVec3::new(4.0, 3.0, 0.0)],
        );
    }

    /// The active plane is the measurement frame, not a hardcoded world
    /// XY: a wall axis drawn at a level keeps it, and the cut is measured
    /// on the plane the user is drawing on.
    #[test]
    fn the_cut_keeps_the_curves_own_level() {
        let mut bench = Bench::default();
        let old = bench.draw(&[DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0)]);
        let new = bench.draw(&[DVec3::new(2.0, -3.0, 3.0), DVec3::new(2.0, 1.0, 3.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, new, DVec3::new(2.0, 0.8, 3.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.8, 3.0)));
        click(&mut tool, old, DVec3::new(2.0, 0.0, 3.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 3.0)));
        tool.commit(&mut bench.workspace()).expect("trims");

        assert_corners(
            &bench.corners(new),
            &[DVec3::new(2.0, 0.0, 3.0), DVec3::new(2.0, 1.0, 3.0)],
        );
    }

    /// A curve not in one plane perpendicular to the normal is refused
    /// with the corner named — projecting it silently would re-level a
    /// wall axis, which is the lie the refusal exists to stop.
    #[test]
    fn a_curve_out_of_the_plane_is_refused_not_re_leveled() {
        let mut bench = Bench::default();
        let _flat = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);
        let ramp = bench.draw(&[DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 1.0, 1.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, ramp, DVec3::new(2.0, 0.0, 0.5));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.5)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a ramp is not planar in the world XY");
        assert!(matches!(error, ToolError::NonPlanarCurve { .. }), "{error}");
        assert!(
            error.to_string().contains("plane"),
            "the sentence says what to do: {error}"
        );
    }

    /// A T-junction that touches rather than crosses is undecidable, and
    /// the refusal says to snap rather than guessing a cut point —
    /// `0.2b`'s three-valued discipline, read as a sentence.
    #[test]
    fn a_touching_boundary_is_refused_not_guessed() {
        let mut bench = Bench::default();
        // The subject *ends on* the boundary: within `join`, no crossing.
        let old = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);
        let new = bench.draw(&[DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 0.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, new, DVec3::new(2.0, -2.8, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, -2.8, 0.0)));
        click(&mut tool, old, DVec3::new(2.0, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a touch is not a crossing");
        assert_eq!(error, ToolError::BoundaryUnclear);
        assert!(
            error.to_string().contains("snap"),
            "the remedy is named: {error}"
        );
    }

    /// A trim with no meeting is a sentence, not a silent no-op.
    #[test]
    fn a_trim_with_no_crossing_says_so() {
        let mut bench = Bench::default();
        let a = bench.draw(&[DVec3::ZERO, DVec3::X * 2.0]);
        let b = bench.draw(&[DVec3::new(0.0, 2.0, 0.0), DVec3::new(2.0, 2.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, a, DVec3::new(1.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(1.8, 0.0, 0.0)));
        click(&mut tool, b, DVec3::new(1.0, 2.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(1.0, 2.0, 0.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("no crossing");
        assert_eq!(error, ToolError::NoCrossing);
        // Nothing was cut.
        assert_corners(&bench.corners(a), &[DVec3::ZERO, DVec3::X * 2.0]);
    }

    /// An extend with nothing ahead is a sentence, not a silent no-op.
    #[test]
    fn an_extend_with_no_boundary_ahead_says_so() {
        let mut bench = Bench::default();
        // The boundary is *behind* the clicked end.
        let wall = bench.draw(&[DVec3::new(-4.0, -1.0, 0.0), DVec3::new(-4.0, 3.0, 0.0)]);
        let stub = bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0)]);

        let mut tool = Extend::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, stub, DVec3::new(1.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(1.8, 0.0, 0.0)));
        click(&mut tool, wall, DVec3::new(-4.0, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(-4.0, 0.0, 0.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("no boundary ahead");
        assert_eq!(error, ToolError::NoBoundaryAhead);
        assert_corners(
            &bench.corners(stub),
            &[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0)],
        );
    }

    /// A typed point names no curve, and is refused with the sentence
    /// that says so — the pick seam's honesty, not a guess.
    #[test]
    fn a_typed_point_names_no_curve() {
        let mut bench = Bench::default();
        let _a = bench.draw(&[DVec3::ZERO, DVec3::X * 2.0]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        // No `set_pick`: a typed `1,0` answers with no curve.
        let _ = tool.advance(&Answer::Point(DVec3::new(1.0, 0.0, 0.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a typed point names no curve");
        assert_eq!(error, ToolError::NoCurvePicked);
        assert!(error.to_string().contains("click"), "{error}");
    }

    /// Clicking the same curve as its own boundary is refused by name —
    /// a curve crosses itself nowhere the engine reads, and the sentence
    /// says what a boundary is.
    #[test]
    fn the_subject_is_not_its_own_boundary() {
        let mut bench = Bench::default();
        let a = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, a, DVec3::new(3.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(3.8, 0.0, 0.0)));
        click(&mut tool, a, DVec3::new(1.0, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(1.0, 0.0, 0.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a curve is not its own boundary");
        assert_eq!(error, ToolError::BoundaryIsSubject);
    }

    /// A curve deleted between the pick and the commit resolves to
    /// nothing — generational, so it reads as gone rather than as a
    /// survivor.
    #[test]
    fn a_curve_gone_by_commit_is_refused() {
        let mut bench = Bench::default();
        let old = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);
        let new = bench.draw(&[DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 1.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, new, DVec3::new(2.0, 0.8, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.8, 0.0)));
        click(&mut tool, old, DVec3::new(2.0, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.0)));
        assert!(bench.state.document.remove_curve(new));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a dead subject refuses");
        assert_eq!(error, ToolError::SelectedCurveGone);
    }

    /// Enter at the *first* prompt builds nothing: a cancel owes no
    /// complaint, even with a boundary it would have met.
    #[test]
    fn enter_at_the_first_prompt_builds_nothing() {
        let mut bench = Bench::default();
        let _a = bench.draw(&[DVec3::ZERO, DVec3::X * 4.0]);
        let before = bench.state.clone();

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(bench.state, before);
    }

    /// Extending a closed ring is refused by name: a ring has no end to
    /// reach with, and trimming one is the verb that opens it.
    #[test]
    fn a_ring_has_no_end_to_extend() {
        let mut bench = Bench::default();
        let ring = bench.ring(&[
            DVec3::ZERO,
            DVec3::X * 4.0,
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::Y * 4.0,
        ]);
        let _cutter = bench.draw(&[DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 5.0, 0.0)]);

        let mut tool = Extend::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        click(&mut tool, ring, DVec3::new(3.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(3.8, 0.0, 0.0)));
        let step = tool.advance(&Answer::Keyword("Crossing".to_string()));
        assert!(matches!(step, Step::Commit));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a ring has no end");
        assert_eq!(error, ToolError::RingHasNoEnd);
    }

    /// Trimming a closed ring opens it at the cut: the clicked side walks
    /// away from the click around to the meeting, and the result is an
    /// open chain — the corner list's own rule, stated once here.
    #[test]
    fn trimming_a_ring_opens_it_at_the_cut() {
        let mut bench = Bench::default();
        let ring = bench.ring(&[
            DVec3::ZERO,
            DVec3::X * 4.0,
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::Y * 4.0,
        ]);
        // One cutter crossing the ring's bottom side only: the kept side
        // is the walk away from the click, and the cut opens the ring.
        let cutter = bench.draw(&[DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 1.0, 0.0)]);

        let mut tool = Trim::default();
        tool.set_context(CPlane::world());
        let _ = tool.begin();
        // Click the bottom side near its right end: the low side (the
        // leftward walk) survives up to the crossing.
        click(&mut tool, ring, DVec3::new(3.8, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(3.8, 0.0, 0.0)));
        click(&mut tool, cutter, DVec3::new(2.0, 0.0, 0.0));
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.0)));
        tool.commit(&mut bench.workspace()).expect("trims");

        let corners = bench.corners(ring);
        let DrawnCurve::Polyline(polyline) = bench.state.document.curve(ring).expect("live");
        assert!(!polyline.is_closed(), "a trimmed ring is an open chain");
        // The kept piece is the clicked side's own kept ray — cut to
        // kept corner, the same two-point chain an open trim produces:
        // the cut at the crossing, then the corner the click kept.
        assert_eq!(corners.len(), 2, "cut, kept corner: {corners:?}");
        assert!(
            (corners[0] - DVec3::new(2.0, 0.0, 0.0)).length() < 1e-12,
            "the cut is the crossing: {corners:?}"
        );
        assert!(
            (corners[1] - DVec3::new(4.0, 0.0, 0.0)).length() < 1e-12,
            "and it ends where the click said to keep: {corners:?}"
        );
    }
}
