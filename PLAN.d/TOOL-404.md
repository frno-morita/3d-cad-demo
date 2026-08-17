### TOOL-404 -- Extend the awk local-list leg to check_citations.sh and agent_stats.sh: 24 awk functions, 16 of them carrying local lists, unguarded -- both pass the scanner today (measured), so the cost is the leg's file list plus a pin

Filed by lapland.20260817-185845-940 on 2026-08-17 via `task.sh file` (TOOL-98),
from inside TOOL-398, whose brief scoped its own leg to two files ON PURPOSE
("a static leg over the two scripts ONLY") -- so the extension is this row
rather than scope creep in that one.

**The evidence.** TOOL-398 shipped the leg in `scripts/task_selftest.sh`: the
prelude runs TOOL-389's `awk_locals_scan` over `$SCRIPT_UNDER_TEST` and the
suite file, and refuses before any chunk runs. Two more coordination scripts
carry awk and are NOT scanned, measured on 2026-08-17 with the shipped scanner:
`scripts/check_citations.sh` holds 12 awk functions, 10 of them with a
two-space local list, and `scripts/agent_stats.sh` holds 12, 6 with one -- 24
functions, 16 already practising the very discipline nothing enforces on them.
Both are green under the scanner as it stands today (rc 0, no OFFENDER), so
this is not a repair job. It matters because the class WEDGES and both files
are gate-critical: `check_citations.sh` IS a leg of `done` (and two CI steps),
and `agent_stats.sh` is what `stats` execs. The 2026-08-17 original cost
`status` 3m51s and ~443 MB before anyone knew what was wrong.

**What done looks like.** The leg's file list names all four coordination
shell scripts, and the suite is green. Non-vacuity is asserted the way
TOOL-398 asserts it, not assumed: a planted copy with one local dropped from
a function in EACH newly-scanned file refuses the suite and names that
function. The prelude cost stays in the tens of milliseconds (it was ~15 ms
for two files) -- measure it, because the prelude runs once per chunk worker
as well as in the dispatcher.

**What it must not do.** It must not edit `check_citations.sh` or
`agent_stats.sh`: they are read as data, and the row owns neither -- if the
scan goes red on one, that is a REPORT, not a fix, and a row for their owner.
It must not become a general awk linter (TOOL-398's boundary, unchanged): the
scanned shapes stay the loop index and the split target, and a function with
no local list is still skipped by design. It must not scan the fixture `.awk`
files the suite writes, which are undeclared on purpose and are what keeps the
guard's own red cases red. Deliberately-broken awk declares itself with
`# awk-locals: fixture` on its header line -- reuse that marker, do not invent
a second exemption mechanism.

**The extension it leaves room for (D12).** None named. The obvious next step
would be a scan of awk embedded in files that are not shell at all, and there
are none in this repo -- so the simpler design wins and the file list stays a
literal list rather than a glob over `scripts/*.sh`, which would silently pick
up whatever lands there next.
