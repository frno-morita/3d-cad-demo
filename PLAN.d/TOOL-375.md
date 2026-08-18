### TOOL-375 -- Re-anchor PLAN.d/TOOL-304.md's two terrain.rs#fn segments_cross citations … done 2026-08-18

Filed by twilight.20260817-061141-cec on 2026-08-17 via `task.sh file` (TOOL-98).

**The evidence.** TOOL-310 deleted terrain.rs's private `segments_cross`
(cite:unchecked — the deleted function's name; no file in the repo carries
it any more, which is this row's whole subject), routing the survey-boundary
crossing check through `geom::intersect::edges_cross`. `PLAN.d/TOOL-304.md`
lines 19 and 29 cite the deleted anchor, so `done`'s citations leg refuses
with 2 anchor findings — the D24-frozen-findings family TOOL-346 names,
hit by TOOL-310's `done` on 2026-08-17, on a brief no live claim owns.

**What done looks like.** Both citations re-pointed: line 19's names the
`edges_cross` routing (the function now answering terrain's question);
line 29's "gains the bandless-crossing caveat" is re-anchored at
`edges_cross_strict`, the wrapper that carries the band's caveat today —
or both cite the enclosing item the checker accepts.
`scripts/check_citations.sh --only-frozen PLAN.d/TOOL-304.md` is clean.

**What it must do.** Coordination-file only: `PLAN.d/TOOL-304.md`, nothing
under `crate/`. The dep on TOOL-346 exists because that row owns the
general sweep of this finding family — this is the one instance a specific
`done` already hit, not a duplicate of the sweep. TOOL-376 (same filing,
double-fired id) sweeps for further citations after this lands.

**The extension it leaves room for (D12).** None — a re-anchor, closed
when the check is clean.
