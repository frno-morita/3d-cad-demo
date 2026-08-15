### TOOL-174 -- Reproduce the 2 remaining macOS-only citations-anchor selftest reds on a real Mac: TOOL-172 eliminated the fmt_fail parallel flake (grep -q -> grep -c SIGPIPE-under-pipefail race in the OUT matchers) and PROVED these two are outside that mechanism's reach -- both the refusal OUT (~1.9 KB) and the success OUT (~0.6 KB) sit far below the ~64 KiB pipe buffer where the race lives. The pair (chunk 3 NON-VACUOUS over write_sandbox_plan broken/clean: 'done refuses when a PLAN.md anchor no longer resolves' + 'closing message names C's dated-heading convention') needs a captured last-output dump from a real macOS run of scripts/task_selftest.sh, default and --jobs 1, before any fix is attempted. awk -v passing and the awk_xref heading scan are POSIX-clean and identical across gawk/busybox; do not guess. ... done 2026-08-15

Filed by zodiacal.20260814-112452-1e6 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-172 took the three macOS-only reds IDEA-225 left after
TOOL-157 and closed one: the `fmt_fail` parallel flake was the selftest's own
OUT matchers (`expect_out`/`expect_no_out`/`_re`, `scripts/task_selftest.sh`)
piping a captured refusal OUT into `grep -q`. `grep -q` exits at its first
match and closes the pipe; once OUT crosses the ~64 KiB pipe buffer the
still-writing `printf` dies of SIGPIPE, and the suite's own `set -o pipefail`
reads that as the check failing -- nondeterministically, and only when a busy
parallel board has inflated OUT past the buffer. Fixed there by `grep -c` +
a `> 0` test (grep consumes all of stdin), with a deterministic pipe-buffer-
crossing regression case at the top of the suite.

The remaining pair could not be reproduced off a Mac, and TOOL-172 measured
why the same mechanism cannot reach them. Both assert `done`'s citations-leg
output in chunk 3 (`write_sandbox_plan broken` then `clean`):

- "done refuses when a PLAN.md anchor no longer resolves" +
  "the refusal identifies the citations leg" (~line 2598-2599): the captured
  refusal OUT is ~1.9 KB.
- "closing message names C's dated-heading convention" (~line 2619): the
  captured success OUT is ~0.6 KB.

Both are two orders of magnitude below the 64 KiB the SIGPIPE race needs, so
the fix that closed the fmt flake leaves these untouched. A busybox (POSIX
applet) environment stood in for BSD and reproduced neither red; `awk -v`
passing and the `awk_xref` heading scan (`plan_done_convention`) are
POSIX-clean and byte-identical across gawk and busybox awk. The divergence is
therefore somewhere a Linux box cannot see -- most plausibly a BSD-specific
behaviour in a pipeline the brief already names (`show_log`'s head/tail,
`plan_done_convention`'s awk) under real macOS scheduling.

**What done looks like.** `scripts/task_selftest.sh` runs green end to end on
macOS on the unmodified base tree, default and `--jobs 1`, across consecutive
runs, with each of the two fixes grounded in a captured `---- last output ----`
dump from a real macOS run -- not in conjecture.

**What it must not do.** Do not weaken, skip, or delete a check to pass
(TOOL-157's bar, carried). Do not touch `scripts/task.sh` behaviour unless a
check is red *because the tool is wrong* -- then fix the tool and keep the
check. Stay inside the two named scripts; the product crates are out of scope.
If no Mac is available, do not guess: capture the failure output first, or
propose the macOS CI leg as a separate user-approved change (ci.yml is not in
this row's files).

**The extension it leaves room for (D12).** None named -- this is a repair to
an existing gate, and D12 does not apply to making a gate honest. The simpler
design wins. (A standing macOS CI job, so these reds stop being invisible, is a
roadmap conversation for the user, not a silent addition here.)
