### TOOL-159 -- Edge-redundancy sweep: drop dep edges already implied transitively (TOOL-155's F9d is the measured case), keeping the minimal file-lock set -- one lint-clean pass after TOOL-126 lands so task.sh isn't doubly owned; optional lint 'redundant-edge' report (advisory, never a finding) ... done 2026-08-14

Filed by eval.20260814-000000-000 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** A dep edge is load-bearing in exactly two ways: it records a
prerequisite the row cannot start without, and it ORDERS two rows that share a
file (the overlap check, scripts/task.sh:2227-2237). An edge already implied by
a path through the row's other deps does neither — it is noise a reader must
discount, and it misstates what the row actually waits on. Measured 2026-08-14
on the 295-row board: 30 such edges across the 21 not-done rows, concentrated
where TOOL-110's Innovation filings (TOOL-152..156) over-declared. The measured
case: TOOL-155 declared 11 deps (`7.0,7.1,7.3,2.8,F9d,TOOL-142,TOOL-143,
TOOL-152,TOOL-153,TOOL-149,TOOL-154`); 8 are implied transitively, and its own
brief (PLAN.d/TOOL-155.md) cites exactly three prerequisites — add_derived_element
(7.1), replace_recipe (7.3), 2.8's panel precedent — with the rest present only
to order file overlaps (F9d over wasm_api/objects.rs; the chain over
state.svelte.ts), which the implied paths already order. Its `waiting on:` line
read six names where the minimal set reads three. F9d carried the same shape:
`F9c` and `TOOL-136` both implied via `TOOL-137` (deps F9c,TOOL-136).

**What done looks like.** Every not-done row's deps field is the minimal set:
no direct dep is reachable from the row's other direct deps (checked against
the full transitive closure, done rows included). 14 rows changed, 30 edges
dropped: F9d (F9c, TOOL-136), TOOL-142 (F9d), TOOL-143 (F9d, TOOL-139),
TOOL-144 (F9d, TOOL-140), TOOL-145 (F9d), TOOL-146 (TOOL-154), TOOL-147
(TOOL-145, TOOL-154), TOOL-149 (F9d, TOOL-146, TOOL-154), TOOL-151 (TOOL-143),
TOOL-152 (F9d, TOOL-143), TOOL-153 (F9d), TOOL-155 (2.8, 7.0, 7.1, F9d,
TOOL-142, TOOL-143, TOOL-152, TOOL-154), TOOL-156 (F6c), TOOL-158 (7.2,
TOOL-149, TOOL-153). After the sweep, simulated: zero wave violations and zero
unordered open/open file-sharing pairs — and `./scripts/task.sh lint` exits
clean on the result (both measured, the second on the real board). Genuine
prerequisites are KEPT even when transitively implied: TOOL-143 keeps TOOL-144
(its brief makes the size policy's warning part of the refusal text), TOOL-144
keeps TOOL-154 (the z-convention must reconcile before the estimator ships),
TOOL-155 keeps TOOL-153 (drape is the panel's second recipe surface, and the
remaining path through TOOL-149→TOOL-148 is infrastructure, not a surface
precedent). The sweep is one pass on row deps fields only; no brief text
rewritten, no wave touched.

**What it must not do.** It must not drop an edge that is the ONLY path
ordering two file-sharers — that is the lint failure the task exists to avoid,
and the check was re-run on the post-sweep graph, not assumed. It must not
touch `scripts/task.sh`: TOOL-126 holds a live claim on it (the row title's
"after TOOL-126 lands" is why this pass edits rows only and adds no lint
check). It must not touch done rows' deps — they are the historical record of
what the row waited on, and the overlap check already skips done-sided pairs
(TOOL-96). And it must not collapse a dep a brief names as design intent
merely because the graph implies it — the three keeps above are exactly that
call, stated so the next sweep does not re-litigate them.

**The extension it leaves room for (D12).** The row title's optional half: a
lint `redundant-edge` report — advisory, never a finding — printing edges a
filing just added that are already implied, so the graph stays minimal as new
rows land rather than needing a sweep per quarter. That check lives in
scripts/task.sh's lint awk, which is precisely the file TOOL-126 owns today,
so it is named here and deliberately NOT built in this pass. Simpler-design
test otherwise passes: the sweep itself is plain row edits, no mechanism.
