### TOOL-277 -- Trim/Extend commands for drawn curves: click a curve near the end to keep, click the cutter (or crossing) -- PLAN.md:1855-1860's pair, deferred 'until wall tooling first wants them'; TOOL-214 is that want and did not ride along (a T-junction cleaner is curve work with its own click-side acquisition, not a wall option). Wall runs mint butt joints at corners today, and cleaning the T where a new wall meets an old one's axis is the P1 usability gap the eval panel named. Both are pure 2D curve work over the segment-intersection predicate (0.2b's home), aliases tr/ex reserved since TOOL-212

Filed by corona.20260815-160042-3be on 2026-08-15 via `task.sh file` (TOOL-98).
Shipped by daybreak.20260816-061020-c4c on 2026-08-16.

**The evidence.** PLAN.md's Phase 6 preamble (PLAN.md:1855-1860) names the
pair and defers them "until wall tooling first wants them"; TOOL-214's wall
tool shipped 2026-08-15 minting butt joints at corners, and its own done-note
records "Trim/Extend does not ride along: filed as its own row (a T-junction
cleaner is curve work with its own acquisition, not a wall option)". The eval
panel (2026-08-14, usability P1) named the T where a new wall meets an old
one's axis as the gap. TOOL-212 reserved `ex` for Extend and `tr` beside it;
the segment-intersection predicate is `0.2b`'s `kernel/geom/intersect.rs`.

**What done looks like.** `Trim`/`Extend` in
`crate/src/command/tools/trim.rs`: two thin `Tool` wrappers over one engine
(two curve picks — subject near the end to keep, then boundary, or Enter for
the implied nearest-crossing boundary). The cut is measured in the session's
CPlane at the curve's own level (planarity at `join`, `NonPlanarCurve`
refusal with the corner named), computed over `segments_cross`'s
three-valued discipline (`BoundaryUnclear` refuses the touch/collinear band),
and written back in place through the model's own constructors — the subject
keeps its `DrawnCurveId`, the cutter is never touched. Trimming a ring opens
it; extending one is `RingHasNoEnd`. `tr`/`ex` are exact aliases on the
specs (a prefix read of `ex` is ambiguous with `ExtrudeCrv` — the exact
collision TOOL-212's reservation was filed against, so landing the
reservation means the exact alias, and the `RESERVED_TOKENS` entry and its
gate arm are updated with it). Registered in `command_registry`; the Toolbar
gains a `Modify` group (`needsSelection: false` — the subject is clicked,
never gated on the selection). 17 tool tests, the alias-gate arms for both
tokens, suite green: 1975 lib tests, all four `check:core` legs,
`svelte-check` clean.

**What it must not do.** Never split the cutter: a T-clean touches the
subject alone, and the split half would lose its Site parenthood
(`Document::add_curve` parents nothing — a contour cut in two comes back as
two drawn lines), which is model work a future `Split` verb owns. Never
guess the undecidable band: a meeting within `join` that does not cross
cleanly is refused with the snap remedy named, `0.2b`'s fail-closed rule.
Never world-XY: the CPlane is pushed through `set_context`, and the curve's
own level is the measurement plane. The pointer arm (recording the curve
pick while Trim/Extend ask) lives in `pointer.rs`, which this row does not
own — filed as TOOL-284; without it a clicked trim reads as a typed point
and refuses `NoCurvePicked`, so the typed path works today and the click
path lands with that row.

**The extension it leaves room for (D12).** `PlanarCurve` and
`intersect.rs`'s `FlatEdge` are enums over one variant for the arc arm
(`intersect.rs`'s own header reserves `(Segment, Arc)`), and the engine
walks *segments*, so the arc lands in the leaves and this traversal stands.
A fence-trim is additive acquisition over the same `cut_subject`; a `Split`
verb is the one-cut case with both halves re-parented (model work, named
above). `flat_click` is kept `#[allow(dead_code)]` for the fence walk's
distance-along-subject ordering.
