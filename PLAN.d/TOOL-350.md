### TOOL-350 -- task.sh file: print a one-line advisory when the new row's files: overlap a live row with no declared dep -- the shared_files walk for wave derivation (task.sh:7790-7803) already computes the owner list and discards it; naming it at filing time (advisory, never a refusal) catches the class in the session that can fix it cheapest (19 standing overlaps on 2026-08-16, all filed through cmd_file)

Filed by noctilucent.20260816-175946-ddf on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `scripts/task.sh`'s `cmd_file` walks
`shared_files "- " "$files"` in its wave-derivation pass over every live row
owning a shared file — and then says nothing about the overlap itself. The
filer discovers it seconds later in the lint dump, mixed with pre-existing
findings. Measured 2026-08-16: 19 standing overlaps, all filed through
`cmd_file`. The 2026-08-16 evaluation's tooling-infrastructure seat named
this as the class fix.

**What done looks like.** When `task.sh file` writes a row whose files:
column overlaps a live row with no declared dep, it prints a one-line
advisory naming the overlapping row(s) and suggesting a dep edge or files:
narrowing. Advisory only — never a refusal. The selftest exercises both the
overlap and clean shapes.

**What it must not do.** Must not refuse the filing. Must not duplicate the
lint leg's full pair loop — this is the cheap owner-list the wave derivation
already computed. Must not touch the overlap lint's logic.

**The extension it leaves room for (D12).** None — a UX advisory on an
existing computation. The lint leg remains the enforcement; this is the
early warning.
