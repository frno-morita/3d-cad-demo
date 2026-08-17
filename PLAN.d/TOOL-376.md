### TOOL-376 -- Sweep companion to TOOL-375: re-anchor any further brief still naming terrain.rs's deleted segments_cross

Filed by twilight.20260817-061141-cec on 2026-08-17 via `task.sh file` (TOOL-98).
The id pair is a double-fire of one `task.sh file` call — the bash invocation
was sent twice and both mints landed; the id is kept and re-pointed at the
sweep half of the same work rather than burned (a burn after the row landed
would contradict the file).

**The evidence.** TOOL-310 deleted terrain.rs's private `segments_cross`
(cite:unchecked — the deleted function's name; no file carries it any more,
which is this row's whole subject), routing the survey-boundary crossing
check through `geom::intersect::edges_cross`. `done`'s citations leg then
refused on two anchor findings, both in `PLAN.d/TOOL-304.md` — the whole
finding set *today*. But the leg only sees the tree at the moment it runs:
another landed brief citing the same deleted function anywhere else would be
the next finisher's red leg, the same shape TOOL-346 exists to sweep.

**What done looks like.** After TOOL-375 lands the two re-anchors in
`PLAN.d/TOOL-304.md`: run `scripts/check_citations.sh` over the tree. Any
further landed brief still anchoring on the deleted function gets
re-anchored at the new `edges_cross_strict` / the `edges_cross` routing and
named in this row's done line; a clean check means the sweep found nothing
and this row completes with that stated. `done`'s own citations leg passing
is the gate either way.

**What it must do.** Must not touch `crate/` — the code change landed with
TOOL-310; this row is coordination-file only. Must not duplicate TOOL-375
(the two known anchors are its), TOOL-346 (the general sweep of the
D24-frozen findings family), or TOOL-304's brief beyond re-pointing its
anchors.

**The extension it leaves room for (D12).** None — a sweep row, closed when
the check is clean.
