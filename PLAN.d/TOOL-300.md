### TOOL-300 -- Board hygiene sweep: stale pins + garbage pin tokens + 30 stale overlap waivers + IDEA-234 promotion + 8 hand-filed wave recomputes + 4 redundant dep edges ... done 2026-08-16

Filed by panel on 2026-08-16 via `task.sh file` (TOOL-98). Depends on
TOOL-288 because both touch PLAN.md (the lint overlap leg ordered it).

**The evidence.** `./scripts/task.sh lint` on 2026-08-16 prints 61
findings. The sweep owns four classes of them plus one advisory:

1. **Pins (`.aurora/pins`).** 9 lines name done rows (F9d, TOOL-126/141/
   142/143/144/145/154/271) -- D70 sinks a done row regardless, so the pin
   is stale. 10 more "pins" are garbage tokens (`one-sentence`, `message`,
   `fix;`, `wording-only,`, `ordered`, `by`, `pin`, `not`, `deps`,
   `(user-ordered`, `follow-up)`) -- the TOOL-271 line was hand-written as
   prose (`TOOL-271<TAB>one-sentence message fix; ...`) and the parser
   (splits on `[ \t]+`) read each word as a pin. Nothing in task.sh writes
   this file; it is the user's override, hand-edited, and lint is the
   schema check that caught it.
2. **Waivers (`.aurora/waivers`).** 30 stale `overlap TOOL-* TOOL-263/264/
   270` lines -- the counterpart rows are done, and a pair with a done side
   is not reported (TOOL-96), so the waiver matches nothing. Keep the 12
   LIVE burned-idea waivers (IDEA-212/220/222 etc.): lint says "kept legal;
   delete when convenient" and mixing stale-delete with live-delete in one
   mechanical row is the error class this row exists to avoid.
3. **Waves.** 8 rows carry hand-filed waves violating the
   never-below-your-dependency rule the file command derives
   (`max(dep wave)+1`): TOOL-235 (14, deps in 16/22), 236 (10, dep 21),
   238 (0, dep 22), 239 (0, dep 22), 244 (17, dep 22) -- all lint-RED
   inversions born in the 2026-08-15 perf-panel filings (ccddc5d) -- plus
   TOOL-290 (->1), 293 (->1), 297 (->38), born at their deps' own waves in
   54f9af3. Recompute every touched row from the rule; do not hand-bump.
   TOOL-295 (10, deps 9/0/0) is already correct -- the sweep verified it,
   it does not change.
4. **IDEA-234** (`.aurora/ideas.d/IDEA-234.tsv`, settled). Its outcome
   starts with `TOOL-154`, which is not a decision in PLAN.md's log, and
   one TSV column cannot hold a design rule (IDEA-26's failure mode). The
   samples-absolute-z convention is a real rule settling a real split
   (validator vs tess vs volume fan): promote it to a PLAN.md decision-log
   entry (or confirm TOOL-154's brief already records it as the convention
   of record), then cite that entry in the outcome column. Do NOT just
   reword the TSV -- that silences lint by losing the rule.
5. **Redundant edges (advisory, TOOL-159 precedent).** Delete
   TOOL-294->7.3 (implied via TOOL-280), TOOL-294->TOOL-291 (implied via
   TOOL-293), TOOL-295->TOOL-289 (implied via TOOL-290), TOOL-297->TOOL-295
   (implied via TOOL-296) -- after reading TOOL-294's brief: if it names
   7.3 or 291 as an explicit sequencing statement, keep that edge (an
   implied edge is legal where a brief makes the intent); otherwise delete.

**Scope absorbed at claim time (2026-08-16, saros, per the board-refinement
panel's hygiene seat N1 + the synthesis's accepted P1).** Between filing
and claim the redundant-edge advisory grew from 4 edges to 10, and the
panel's P1 deleted TOOL-327 (a whole claimable row to drop one edge).
Disposition rule, stated so the advisory block reads zero-or-kept-intent
after the sweep: an advisory edge is deleted UNLESS the row's brief names
the edge as sequencing intent (the TOOL-159 kept-intent precedent clause
5 already applies). Applied: the six new edges (310->304, 312->306,
314->304, 314->305, 319->304, 325->313) name none and go. The panel's
rider: 319 keeps TOOL-306 (vocabulary adjacency over shared topology.rs,
TOOL-327's own brief made it the claimer's call) and 312 keeps TOOL-305.
TOOL-327's row+brief are deleted as this sweep's fifth-sibling edge, its
edit landing here. Every row whose deps changed is wave-recomputed under
the clause-3 rule (306->0, 310->2, 312->2, 313->0, 314->3, 319->1;
322/325 unchanged: their max-dep waves did not move).

**What the sweep actually measured (recorded at execution, same session).**
The wave recomputes were not local: the five perf-chain corrections
(235/236/238/239/244) and the six dep-drop recomputes pushed a live
longest-chain cascade -- 185->192/194/208->197->199/231->205/212->213->
214/220/226/261->215/221/224/225/276->216/279->217->218/274->222/227->
228/275/277/283->268/280/282/284/285->287/294->296->297, propagated
single-step under lint's wave leg to quiescence (13 passes). Per the
brief's own rule (a wave equals max(dep)+1 or the row is the lint
finding), every row on a touched chain moved; rows outside every touched
chain are untouched. The cascade is the strongest form of the P5 case:
stored waves are one recompute away from lying again, and the derive-
never-store row (to be filed from this session) deletes the class. The
dep drops trade 11 NEW overlap findings (TOOL-304 vs 305/306/310/312/
313/314/319/321/322/323/325 -- 304 is now a parallel doc leaf over
files the code rows own; the synthesis accepted this as the price of
un-gating the correctness chain) for the wave leg reading 0 and the
redundant-edge advisory reading 0.

**What done looks like.** Lint's finding count drops from 75 (at claim)
to the 23 live overlaps the synthesis left standing (11 new 304-doc-leaf
pairs + the 12 pre-existing pairs the pass ordered, waived, or deferred
to other rows) -- 0 wave findings, 0 pin findings, 0 waiver findings, 0
redundant-edge advisory lines, IDEA-234's outcome citing D97. The pins
file header gains one sentence: a line is one id and nothing else;
comments go on their own `#` line.

**What it must not do.** Do not touch the 12 live burned-idea waiver
lines. Do not renumber any id (IDEA-24: holes are evidence). Do not
"fix" the wave of any row not named above -- the derivation rule decides,
and a row already equal to it (TOOL-295) is untouched. Do not add a
pin-parser validation row -- the panel considered and rejected it: lint
already catches prose-in-pins for free, and a gate against a hand-edit
mistake is building against a class lint owns. Do not amend any row's
title, files, or deps beyond the four edge deletions above.

**The extension it leaves room for (D12).** None -- a sweep. The
systemic sibling that keeps the NEXT hand-filed wave honest is TOOL-301
(lint flags `wave[id] <= wave[dep]`), filed separately.
