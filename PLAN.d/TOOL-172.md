### TOOL-172 -- Diagnose the 3 remaining macOS-only selftest reds (2 citations-anchor + 1 fmt_fail-under-parallel): TOOL-157 fixed the 2 workspace-path checks and IDEA-230's board-order leak, but these three need a Mac to reproduce -- the citations pair live in chunk 3 (the NON-VACUOUS section over write_sandbox_plan broken/clean), the fmt_fail check is expect_out 'cargo fmt --manifest-path' in the refusal loop (red only in the full parallel run on macOS, passing in isolation). Run scripts/task_selftest.sh (default and --jobs 1) on macOS on the unmodified base tree and capture the actual last-output dumps before touching anything: the checker and its fixture are POSIX-clean per a line-by-line BSD audit, so the divergence is likely in task.sh's own pipelines (plan_done_convention awk, show_log head/tail) or in timing. Do not weaken the checks to pass. ... done 2026-08-14 (the fmt_fail-under-parallel red only: the OUT matchers' `grep -q` closed the pipe past ~64 KiB and pipefail read the SIGPIPE as a failure -- now `grep -c`, with a pipe-buffer-crossing regression case; the 2 citations-anchor reds are proven outside that mechanism's reach and re-filed as TOOL-174, which still needs a real Mac)

Filed by sundog.20260814-071701-3e3 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** IDEA-225 (filed by veidis.20260813-093246-e95, promoted to
TOOL-157): `scripts/task_selftest.sh` was red on 5 checks on macOS reproducing
on the UNMODIFIED base tree. TOOL-157 fixed 3 of the 6 named reds:

- the 2 workspace-path checks (chunk 8's workspace chapter): macOS `mktemp`
  prints the unresolved `/var/folders/...` spelling while git may report the
  worktree as `/private/var/...`; both sides now canonicalize through
  `git rev-parse --show-toplevel` before comparing (same shape as the TOOL-90
  fix at the stats fixture).
- IDEA-230's board-order check: reproduced deterministically on Linux under
  `--jobs 1` — the lintbox (scripts + .aurora only, no git repo) had its
  `board_sync`/`is_claimed` calls climb parent directories into the MAIN
  sandbox's repo, where earlier chapters hold claims on the same short ids
  (A by `corona`); `next` then saw fixture row A as claimed and dropped it.
  Fixed by giving the lintbox its own git repo + board (`make_box_board`).

The 3 remaining reds need a Mac to reproduce: (a) 2 citations-anchor checks in
chunk 3's NON-VACUOUS section over `write_sandbox_plan broken/clean`
(scripts/task_selftest.sh around lines 2589-2620), named by IDEA-225 as
"check_citations.sh anchor handling differs under BSD grep/sed"; (b) 1 fmt_fail
attribution check — `expect_out "cargo fmt --manifest-path"` in the
refusal-per-leg loop (chunk 3, line ~2541) — passing in isolation, red only in
the full parallel run on macOS. A line-by-line BSD audit of
`scripts/check_citations.sh` found every construct POSIX-clean (no interval
quantifiers in awk regexes, no backslashes through `-v`, every builtin POSIX);
the divergence is therefore likely in `scripts/task.sh`'s own pipelines
(`plan_done_convention`'s awk at task.sh:3755-3805, `show_log`'s head/tail at
task.sh:3420-3425) or, for the fmt check, in parallel-run timing/contention.

**What done looks like.** `scripts/task_selftest.sh` runs green end to end on
macOS on the unmodified base tree, in both the default parallel mode and
sequential `--jobs 1`, across consecutive runs — the same bar TOOL-157's brief
set, carried over for the three checks TOOL-157 could not reproduce. Each fix
names which of the three it closes, and is grounded in a captured last-output
dump from a real macOS run (the selftest's own `---- last output ----` blocks),
not in conjecture.

**What it must not do.** Do not weaken, skip, or delete a check to make it pass
(TOOL-157's brief, carried verbatim — a check that no longer tests anything
teaches agents to `--force`). Do not touch the board logic under test
(`scripts/task.sh` behaviour) unless a check is red *because the tool is
wrong* — in which case the fix is the tool, and the check stays. Stay inside
the two named scripts; the selftest's own fixtures are in scope, the product
crates are not. If the machine available is not a Mac, do not guess: capture
the failure output first (a run redirected to a file preserves the
`---- last output ----` blocks), or add the macOS CI leg as a separate
user-approved change (ci.yml is not in this row's files).

**The extension it leaves room for (D12).** None named — this is a repair to
an existing gate, and D12 does not apply to making a gate honest. The simpler
design wins. (If the resolution is "add a macOS CI job so the reds stop being
invisible", that is a roadmap conversation for the user, not a silent addition
here.)
