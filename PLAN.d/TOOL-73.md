### TOOL-73 — status/next stop dumping the done majority of the board — done 2026-08-11

**Evidence.** From the 2026-08-11 stats evaluation (zodiacal, over the 177
rows in `.aurora/stats.d/`): `scripts/task.sh#cmd_status` prints every row via
`rows` — measured 176 lines / 32.8 KB (~8 k tokens) with 152 of them `done` at
measurement time (154/174 after the 1.8 and TOOL-68 lands) — and
`scripts/task.sh#cmd_next` falls back to a full `cmd_status` under its own
`NOTHING AVAILABLE` banner, so the state the board is in most of the time
prints the whole table twice. Every normal session runs `next` at least once
around turn 5 of ~70; the ~14–16 k tokens are then re-billed as cache-read on
every remaining turn ≈ 0.9–2 M tokens ≈ $0.8–1.7 per session — 10–20 % of the
measured post-migration per-session average ($8.24, n=9). This is the largest
single trimmable slice of fixed context, and it grows with every completed
task, forever.

**What done looks like.**

1. `status` prints not-done rows as today and collapses done rows to one
   summary line (`154 done rows -- task.sh status --full to list them`, or
   similar). `status --full` restores exactly today's dump.
2. `next` with available rows is unchanged (it already prints only available
   rows). Its `NOTHING AVAILABLE` fallback prints the banner plus claimed
   rows and the blocked frontier (rows whose unmet deps are all done/claimed,
   or simply all blocked rows) — not the done majority. The full table stays
   one `--full` away.
3. Derived order (D70) is untouched: done rows already sort last, which is
   what makes the collapse a truncation, not a re-sort.
4. Selftest cases: done rows collapsed by default, `--full` restores them,
   the summary line carries the true count, `next`'s fallback shows no done
   row, and the exit codes are unchanged (`next` keeps returning 3 on empty).
5. Anything else that consumes `cmd_status` output (run-mode docs, skills
   telling agents to "report the board") still reads correctly — grep the
   docs for `status`/`next` and adjust wording where a count replaced a list.

**Must not.** No change to `state_of`, claim/done semantics, or the row files.
Do not drop the `[STALE? >24h]` and `[FORCED ...]` annotations on the rows
that still print. Do not cache across invocations — `board_sync` still runs
first (a stale checkout printing a landed task as claimable is the bug the
sync exists to stop). `lint`'s own counting is separate and stays untouched.

**Room left.** A later `--json` or `--porcelain` form for tooling can reuse
the same row walk; the collapse decision lives in one place per command, so a
machine format is an added branch, not a rewrite.

**Shipped 2026-08-11** (sundog). `status` withholds clean done rows and ends
the table with one line — `... plus 155 done rows, FORCED past a failing
verify: 2.0, 2.3, TOOL-53 -- ./scripts/task.sh status --full lists them all`
— measured on the real board at **2,379 bytes against 34,109** (28 lines
against 182), a 93 % cut. The count is the TRUE done total, never the
withheld count, so it reads the same under both views. FORCED ids are named
INLINE rather than left as rows: the collapse must not be the one thing that
hides an overridden red gate, and three ids in the summary are more visible
than three flagged rows among 155. `next` is unchanged while work is
available; its `NOTHING AVAILABLE` fallback calls the collapsed `status`, so
an idle board prints the claimed-and-blocked frontier and no done row.
`--full` on either command restores the old dump verbatim, and an unknown
flag is exit 2 with a usage line. Nothing outside `scripts/` parses this
output (checked: `.github/`, `package.json`, `scripts/`), so the derived
order (D70) and every state predicate are untouched — the collapse is a
truncation of a tail that already sorted last. Selftest: 1001 checks pass,
2 skipped; the ordering cases now assert `--full` for the row-level order
AND the plain view for the truncation, so neither can rot without the other
going red.
