### TOOL-160 -- Lint 'redundant-edge' advisory report: print dep edges already implied transitively through the row's other deps (advisory listing, NEVER a finding and never waived) -- TOOL-159's sweep measured 30 across 14 rows; keeps the graph minimal as filings land, so the sweep need never rerun ... done 2026-08-14

Filed by sundog.20260814-055815-c8f on 2026-08-14 via `task.sh file` (TOOL-98),
as TOOL-159's deferred optional half (its brief's D12 section names this row
and why it was not built there: scripts/task.sh was TOOL-126's, and a sweep
session must not grow a lint check in a file under a live claim).

**The evidence.** TOOL-159 swept the 295-row board on 2026-08-14: 30 dep edges
across the 21 not-done rows were already implied transitively (a direct dep
reachable from the row's other direct deps), concentrated where bulk filings
over-declared — TOOL-155 alone carried 8 (11 declared deps where 3 were
load-bearing). Each such edge misstates what the row waits on (`status`/`next`
print it in `waiting on:`), and costs every reader a discount. The sweep was a
one-off pass with an uncommitted Python script; the graph re-accumulates the
moment a new bulk filing lands (TOOL-110's five Innovation rows were the
measured source), so the check belongs where every filing already runs lint.

**What done looks like.** `task.sh lint` gains a `redundant-edge` advisory
block: for each not-done row, any direct dep reachable from that row's other
direct deps (over the full transitive closure, done rows included — exactly the
reachability lint already computes for the cycle and overlap checks, so the
cost is one extra loop over edges, not a second closure). Output is a LISTING
after the findings, in the shape of the burned-reservations block: printed,
counted, never added to `nfind`, never matched against `.aurora/waivers`,
never an exit-code change. Wording names it advisory and says the fix is to
delete the edge from the row, not to waive. A kept-but-implied edge is LEGAL
by design (TOOL-159 kept three where a brief makes the dependency design
intent — TOOL-143→TOOL-144, TOOL-144→TOOL-154, TOOL-155→TOOL-153), so the
report must read as information, not accusation; those three edges appearing
in the listing is the expected steady state, and the selftest pins one such
case so a future tightening to a finding is a deliberate, reviewed change.

**What it must not do.** NEVER a finding: no `add()` call, no waiver
interaction, no red output, no gate — an advisory that can fail the build is
just a finding with worse wording, and the three legal keeps above are the
standing counterexample. It must not suggest dropping an edge into a DONE row
that records history (done rows' deps are the record of what the row waited
on; the overlap check already skips done-sided pairs since TOOL-96). It must
not change what `unmet_deps`/`next` compute — this reports on the graph, it
does not alter it. Ordered behind TOOL-126 and TOOL-110 (both own
scripts/task.sh today) so it never lands mid-theirs; if a third task.sh row
appears first, re-check the dep set at claim time.

**The extension it leaves room for (D12).** None named — the report is the
end state. If a future board stays clean for quarters, deleting the report is
a one-line removal; if redundancy keeps accumulating, promoting it to a
finding is its own decision (and must answer the three-keeps precedent
first). The simpler design wins: advisory listing, no mechanism beyond it.
