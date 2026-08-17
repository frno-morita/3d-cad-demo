### TOOL-389 -- awk functions in task.sh must declare every loop/index variable in their local list: an undeclared i in ordered_rows's iskind() clobbered the END loop's counter and printed one row in an infinite loop (measured 2026-08-17, 30k+ duplicate lines wedging sort/cut on a pipe that never closed); add a selftest or lint note catching awk functions whose bodies assign a variable absent from the parameter local-list

Filed by lodestar.20260817-101943-8b5 on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Filed while fixing TOOL-342. The `iskind()` awk function added
to `ordered_rows` (scripts/task.sh) declared its locals as `nf, f, k, p, one` but
omitted the loop index `i`. In awk, any variable not in the parameter local-list
is GLOBAL. `iskind` is called inside `ordered_rows`'s final `for (i = 1; i <= nid; i++)`
print loop, so `iskind`'s own `for (i = 1; ...)` inner loop RESET the outer loop
counter to 1 on every call. The outer loop never advanced past the first not-done
row (`0.1a`), printing it in an infinite loop — measured 30,358 duplicate lines,
~443 MB of output captured, and the downstream `sort`/`cut` wedged at 0:00 CPU on
a pipe that never closed (the classic pipeline-deadlock shape: producer spins,
consumer starves). `task.sh status` hung for 3m51s before being killed. The fix
was one word: add `i` to `iskind`'s local list. The trap is that the sibling
`natkey()` function DOES declare `i` (`natkey(s, out, i, c, num)`), so the file
already models the correct discipline — the bug was a single omission, and BSD
awk gives no warning: the program is syntactically valid and runs forever.

**What done looks like.** A guard that fails when an awk function in
scripts/task.sh (or a selftest fixture) assigns to a variable that is neither in
its parameter local-list nor a declared global, so the next omission is caught at
author time rather than as a hung `status`. Concretely: a selftest case in
scripts/task_selftest.sh that feeds a synthetic awk function with an undeclared
loop variable to the guard and asserts it is flagged, plus a green case (a
function that declares every assigned variable, like `natkey`) that passes. The
guard itself may be a lint leg, a selftest check, or a documented convention with
a regression fixture — the implementer picks the cheapest form that catches the
class; the requirement is that a function whose body assigns an undeclared index
variable is REJECTED or named, not that any specific mechanism is used.

**What it must not do.** Do not rewrite `ordered_rows` or the existing awk
programs — the classification logic TOOL-342 shipped is correct; this row adds a
guard against a bug CLASS, not a fix to live logic (that fix already landed with
TOOL-342). Do not introduce a new dependency (no gawk/mawk requirement, no perl
rewrite) — the guard runs against the same BSD awk the repo targets (bash 3.2 /
macOS awk is the floor). Do not flag awk's legitimate intentional globals
(`ncp`, `cp`, the `DW_`-primed table): the guard reads the local-list, not every
assignment, and a variable the program deliberately keeps global is declared so
at its definition site. Keep it cheap — this is a regex/parse-level check, not a
runtime instrument.

**The extension it leaves room for (D12).** None — a correctness guard over one
bug class. The simpler design wins. If a future awk-style migration (a single
`task_n.sh`, a different interpreter) makes the class moot, the guard retires
with the programs it scans; nothing here constrains that.
