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

**Shipped 2026-08-11 (moonbow.20260811-134348-1df).** All five conditions. No
new metric, no schema bump — rows still read `schema 2`.

1. **Re-measured first, against the live database and against a session run to
   time itself.** `state.time` is not the call window and, in this corpus,
   never was: its start stamp is written at COMPLETION, so over 19,126 tool
   parts the median `end − start` is **4 ms on every single day** from 08-02 to
   08-11. A deliberate `sleep 5` recorded 4 ms of it. Only tools that update
   their part mid-run keep a true window — `question` (the user thinking) and
   `task` (a subagent) — which is why the shape looked sound wherever those
   dominated, and why the brief's 217 calls could sum to 16.9 s.
2. **The window that IS recorded is the part row's own two columns.** Measured
   in `ses_00eefcd5effe…`: `sleep 5` → a 5,024 ms row window; two PARALLEL
   sleeps of 3 s and 9 s → 3,582 ms and 9,029 ms, the excess being the earlier
   call's argument-streaming lead (~0.6 s at worst). `time_updated` is the
   harness's own completion stamp — within 5 ms of `state.time.end` for 19,089
   of 19,126 parts, never more than 34 ms — so only the START of the window is
   an inference. `tool_s` is now the **union** of those windows, not their sum:
   parallel calls in one step overlap, and a sum bills the same seconds twice.
3. **`stall_s` reads the same source** (it must, or a long call would be
   subtracted twice) and compares against the running MAX end rather than the
   previous window's end, since parallel calls finish out of order.
4. **The shape guard (D12's room).** ≥10 calls whose median window is <50 ms
   means the source has stopped measuring, and `tool_s`, `tool_question_s`,
   `stall_s`, `stall_n`, `llm_active_s` all write `-` — absent evidence,
   TOOL-78's `compactions` precedent — with a note on stderr saying why. They
   degrade together because they read one source. Today's median call window is
   1.0–2.0 s, 20× over the floor; the shape this replaces would have tripped it
   on every day of the corpus.
5. **What the corpus says now** (209 rows, `--backfill --update`):
   `llm 112.7h → 99.8h`, `tool 48.2h → 80.0h`, `stall 17.4h → 0.0h`. All 406
   "stalls" were tool calls with collapsed windows, and **no row now shows an
   in-message gap no part covers**. The overnight S5 run reads
   `wall 463m = llm 42m + tool 419m + stall 0m + idle 1m`, against D76's
   `llm 55m + stall 402m` "hours of rate-limit backoff": 6.2 h of it is ONE
   bash call's window — a tool call that waited for a human — and nothing in
   the database says whether that wait was a permission dialog or a hung
   command, so the row does not guess. D76's decision row carries the
   correction.

Selftest: 1174 checks pass (was 1155). The eleven new ones were **watched
fail** against the pre-change collector — including the headline one, where a
fixture holding 50 s of real execution reported `tool_s 0`. Two fixture
sessions were added rather than editing `ses_statA`, whose hand-built spans
still pin the arithmetic: `ses_statShape` writes tool parts the way the harness
writes them today, laid out so each wrong derivation gives a different number
(summing `state.time` → 0, summing row windows → 79, the union → 50), and
`ses_statBlind` writes twelve calls whose window is a point, which must degrade
to `-`. `ses_statA`'s own stall moves 35 → 34 s, the honest consequence of
measuring its gap from a call window instead of a state stamp.

**Not done, deliberately:** the five rows a `--backfill` would have written for
sessions still in flight were deleted before committing — each of those agents
cuts its own row at its own finish, and an add/add conflict on their land is
not a cost this row gets to impose on them. Filed as TOOL-86.
