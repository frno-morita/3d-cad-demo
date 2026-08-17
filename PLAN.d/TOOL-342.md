### TOOL-342 -- status/next: sort coordination-only rows below product rows within a wave

Filed by saros.20260816-120114-5a1 on 2026-08-16 via `task.sh file` (TOOL-98),
executing the 2026-08-16 board-refinement synthesis's delivery-seat row.
Dep TOOL-340 (the derive-waves row): both own the status/next printing in
scripts/task.sh, and the sort-key change lands cleanly on the derived
wave rather than the stored column TOOL-340 deletes. Ordering against
TOOL-346 settled 2026-08-17 by ember.20260817-075552-faa (user-ordered
quiet-tree board hygiene): both rows own scripts/task.sh; the path runs
342 -> 340 -> 346 (340's dep on 346 added in the same pass, since the
citations-leg correctness row that blocked two unrelated `done`s --
306, 310 -- lands before any display work). A direct 342 -> 346 edge was
written, then removed as redundant per lint's advisory: the transitive
path carries the ordering and this paragraph carries the intent.

**The evidence.** The 2026-08-16 evaluation burst filed ~35 rows, of
which ~15 are tooling/doc/coordination -- and they landed in the same
wave-0 band as the product rows. `status` on 2026-08-16 showed 23
available rows where the product-visible picks (TOOL-287's IFC QTO fix,
302's annotation slice, 330-333's chrome, 318's memory refusal) competed
on equal derived footing with lint-leg fixes and dep-amendment rows. D70
derives the order by dependent-count then wave then id, and a board
under burst cannot tell a claiming session which pick ships product --
the user reading `next` after a filing day reads board-maintenance first.
The delivery seat measured the cost: the next claiming session spends
its brief-reading attention 2/3 on coordination rows.

**What done looks like.** `ordered_rows`'s sort (scripts/task.sh) gains
one key BETWEEN dependent-count and wave: rows whose files column touches
only coordination paths (`.aurora/`, `PLAN.d/`, `PLAN.md`, `.opencode/`,
`scripts/task.sh`, `scripts/task_selftest.sh`, `SESSIONS.d/`) sort below
rows touching any product path, within the same dependent-count class.
Pins still lead everything (the user's override is untouched). The
coordination set is one named constant in task.sh with a comment: it is
the classification, not a per-row flag -- a row's files column already
says what it is. Selftest: a fixture with a coordination row and a
product row at the same wave and dependent-count prints the product row
first; a pure-coordination board is unchanged in order.

**What it must not do.** Do not add a row field (a `kind:` column) -- the
files column already carries the information, and D41's stored-
derivable-data failure shape is TOOL-340's whole subject. Do not change
D70's primary key (dependent-count) or pins. Do not classify by title
tokens ("lint", "sweep") -- path-prefix classification only; a title is
prose. The classification is a DISPLAY sort only: `next`'s availability
logic is untouched, and a pinned coordination row still leads (TOOL-300
was exactly that case).

**The extension it leaves room for (D12).** The classification constant
is where any future row-kind distinction (a third class, e.g. probes/
measurements) lands without a schema change -- one more prefix set, one
more sort key.
