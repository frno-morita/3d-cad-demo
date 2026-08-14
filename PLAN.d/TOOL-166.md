### TOOL-166 -- Report joins done markers: wall from claimed_at to land per task, and claim-hold blocking time per dependent ... done 2026-08-14

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** Under the flat-rate premise (user, 2026-08-14) the scarce
resources are user attention and board throughput, and the one number
telemetry cannot see is **board-side time**: the hours a claim sat blocking
its dependents. Session rows carry `claimed_at`; done markers exist on the
board; claims are board-remote refs (D73). The telemetry seat's schema
verdict: this needs **no schema change and no new row field** — it is a
derivation-time JOIN over data that already exists, and recording it in the
row would duplicate board state into telemetry, the two-sources-of-truth
failure D73 was decided against. The cost seat's re-measure motivates it:
parked claims cost the only currencies left (user attention, board
throughput) — TOOL-108 held its claim 10.0 h through 9.8 h of one
unanswered question while TOOL-157-shaped dependents waited.

**What done looks like.** TOOL-163's report tool gains a leg joining each
row's `claimed_at` against its task's done-marker timestamp: wall from
claim to land per task, and — across the dep graph — claim-hold blocking
time per dependent (sum over a row's dependents of the overlap between the
claim's hold and their availability). Printed per task family; flagged only
as an outlier listing (advisory, never a gate). The join lives report-side
in `scripts/agent_report.sh` (or its helper), not in the stats row.

**What it must not do.** Never write the join results into stats rows or
the board (derivation, not record — the D73 caution); never treat
claim-hold time as agent waste by default (a claim held through a long test
run is honest work; the flag shape is hold-time with low session activity,
which TOOL-163's parking leg already characterises); never gate.

**The extension it leaves room for (D12).** TOOL-167's suspended-claim
trigger reads exactly this leg's output (claim-held parking over budget) —
the measurement exists before the state machine is built, which is the
panel's stated sequencing. A future "board critical-path wall" view (which
claims are on the longest blocking chain right now) is the named extension
of the same join.
