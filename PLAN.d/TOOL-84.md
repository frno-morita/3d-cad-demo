### TOOL-84 — tool_s is ~0 on the live database, so llm_active_s absorbs it

**Evidence** (measured 2026-08-11 by `steve.20260811-131125-d7e` while doing
TOOL-78, read-only against the live 13.7 GB `opencode.db`):

- `.aurora/stats.d` rows read `tool_s=0` almost everywhere while the same rows
  carry 40–217 `tool_calls`. Four consecutive rows: `tool_calls=40 tool_s=0`,
  `47/0`, `71/0`, `217/16`.
- For `ses_02d266655ffeUMun2eAiUhocXq` (217 tool calls): every tool part DOES
  carry `state.time.start` (217 of 217) and none is missing `state.time.end`,
  yet `SUM(end - start)` is **16,889 ms**, of which a single call is
  **15,873 ms**. So 216 calls sum to about one second — the recorded windows
  are near-zero, not absent.
- The consequence is in the derivation, not the display:
  `llm_active_s = span − tool_s − stall_s` (`scripts/agent_stats.sh`, the
  timing model in its header). With `tool_s ≈ 0`, every second a tool actually
  ran is reported as **generation**. `llm_active_s` is exactly the number
  TOOL-78 just promoted to the head of `--report` as "the effort figure", and
  D76 cites the split as its evidence for tuning the orchestration — so the
  overstatement is load-bearing for analysis, though (D77) nothing gates on it.
- The selftest stays green throughout: its fixture writes `state.time.start/end`
  spans by hand (`prt_b`, 5 s), so it asserts the arithmetic, never the shape
  the harness records **today**. That is IDEA-186's prophecy happening —
  "a harness upgrade that migrates the schema … and the fixture-based selftest
  stays green while it happens" — except that it degraded silently instead of
  turning the ritual red.

**What done looks like.**

1. The part shapes are **re-measured** against the live database first
   (`ses_02d266655ffeUMun2eAiUhocXq` is a good specimen: 217 calls, ~65 min
   wall), and what is found is written into the header's timing model the way
   the existing model was — numbers, with the session they came from. Do not
   patch the query blind (IDEA-186 says this too).
2. `tool_s` reflects real tool execution, or — if the harness genuinely no
   longer records per-call windows — the row says so with the same sentinel
   TOOL-78 gave `compactions` (`-`, absent evidence) and `llm_active_s` stops
   subtracting a number that is not there, rather than quietly claiming the
   time as generation.
3. Whatever is decided, `--report`'s legend and the D76 header agree with it:
   after TOOL-78 the totals line calls `llm` "effort", so it must be one.
4. Selftest: a fixture part in the shape the harness ACTUALLY writes today
   produces the tool time that shape implies. The existing hand-built spans
   stay (they pin the arithmetic); the new case pins the shape.
5. Existing rows are corrected by `--backfill --update`, not rewritten in
   place — the same rule TOOL-78 followed.

**Must not.** No new metric: this is `tool_s` and the two numbers derived from
it. No message text, tool output or file paths may leave the database (the
privacy rule at the top of `agent_stats.sh` is load-bearing); the measurement
above needed only counts and sums, and so does this. Nothing may gate on the
result (D77). Do not widen `files` beyond the collector and its selftest.

**Room left (D12).** If the shape has changed once it will change again, so
prefer a derivation that degrades to `-` on an unrecognised shape over one that
silently sums to zero — the sentinel TOOL-78 documented on `compactions` is the
precedent, and it costs no schema bump.
