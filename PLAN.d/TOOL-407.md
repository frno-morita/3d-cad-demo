### TOOL-407 -- check_typecheck_staleness.sh's stat probe is dead on Linux: 'stat -f %m' SUCCEEDS on GNU (there -f means filesystem status) so the '|| stat -c %Y' fallback never runs -- every mtime read is multi-line filesystem prose, the comparisons print 'integer expected' and the guard can never detect a stale pkg, which is the whole phantom-error failure it exists to catch (measured 2026-08-17 during a green pnpm typecheck; AGENTS.md names stat as a BSD/GNU divergence)

Filed by aurorae.20260817-192617-418 on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Measured on 2026-08-17 (TOOL-371's session, Linux, GNU
coreutils): `pnpm typecheck` printed filesystem prose and
`./scripts/check_typecheck_staleness.sh: line 37: [: ... integer expected`
before `svelte-check found 0 errors and 0 warnings`. The mechanism is the
`stat_mtime` probe in `scripts/check_typecheck_staleness.sh#stat_mtime`, whose
comment says "BSD and GNU stat both take -c with a format string on GNU and -f
on BSD; probe once" and then probes in the order that cannot work on GNU:

- `stat -f '%m' FILE` on GNU is `--file-system` plus a FILE operand `%m`. The
  `%m` stat fails (silently — the probe redirects stderr), so GNU exits 1 and the
  `||` fallback DOES run, but it has already written a block of filesystem prose
  to stdout. The captured value is that prose with the real mtime appended.
- Every arithmetic test on it then errors (`[: integer expected`, exit 2), so
  `newest_src` never advances past `0` and the final
  `[ "$newest_src" -gt "$pkg_mtime" ]` is false however stale `pkg/` is.

So the guard exits 0 unconditionally on Linux. It is not merely noisy: the
phantom-error failure it was built for (IDEA-203/TOOL-339 — 23 phantom errors
measured 2026-08-12, 36 on 2026-08-16) is undetected on the platform CI and
most agents run, while the missing-`pkg/` arm above it still works, which is
what has made the guard look alive. AGENTS.md's BSD-clean section names `stat`
as one of the four commands that differ, with the instruction to copy a
neighbouring call site — this is that rule violated in the opposite direction
from the usual (BSD spelling first, tried on GNU).

**What done looks like.** `pnpm typecheck` prints no `stat`/`integer expected`
noise, and the guard is probed in BOTH directions on the machine the fix is
written on: a `pkg/aurora.d.ts` older than the newest `crate-wasm/src/*.rs`
refuses with the existing message (`touch` a source file), and a freshly built
`pkg/` passes. The likely one-line fix is to probe GNU first —
`stat -c '%Y' "$1" 2>/dev/null || stat -f '%m' "$1"` — because BSD `stat` has no
`-c` and fails cleanly, while GNU `-f` does not; whatever spelling is chosen,
`stat_mtime` must return a single integer on both, and the comment above it must
say which platform each arm serves.

**What it must not do.** It owns `scripts/check_typecheck_staleness.sh` and
nothing else — not `package.json`'s `typecheck` script, not
`scripts/check_citations.sh`, not `task.sh`. It must stay bash-3.2/BSD-clean
per AGENTS.md (no `mapfile`, no GNU-only `sed`/`awk`), and it must not "fix" the
noise by swallowing stderr or dropping the comparison: a guard that cannot fail
is the defect, so silencing it would restate the bug. Owning a `.sh` file means
`done` also runs the `shellcheck` and full `selftest` legs (minutes) — budget for
that rather than being surprised by it.

**The extension it leaves room for (D12).** Nothing to leave room for; this is a
two-line correction to a probe. If a second script ever needs an mtime, the
corrected `stat_mtime` is the spelling to copy — which is what AGENTS.md already
tells the next author to do, and what the current call site would have taught
wrongly.
