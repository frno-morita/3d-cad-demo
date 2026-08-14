### TOOL-163 -- agent_report.sh: read-only attention/wall report over .aurora/stats.d/ (parking leg first; cost printed, never thresholded) ... done 2026-08-14

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** Filed from a four-seat panel over all 316 stats rows
(2026-08-14, flat-rate re-synthesis; session fragment
`SESSIONS.d/*skyglow.20260814-065636-af9*`). Measured corpus facts the
report legs encode: 252.2 wall-hours total; **61.7 h (24.5%) is user-time
inside `question` windows, 46.3 h of it while holding a claim, 86.5%
concentrated in 10 sessions** (TOOL-108 alone: 10.0 h wall, 9.8 h question,
8 min llm). 30 rows exceed 2 h wall; 27 rows exceed 600 s of
`tool_question_s`; only 3 rows ever exceeded 400 k peak_context. The
subscription is flat-rate (user, 2026-08-14): dollars are not the scarce
resource — user attention and wall-clock are. Existing `agent_stats.sh
--report` output is pinned by the selftest chapter that TOOL-110 (live) is
shrinking, so **this is a NEW file `scripts/agent_report.sh`, not an
extension of `agent_stats.sh --report`** (telemetry seat's constraint).

**What done looks like.** A read-only `scripts/agent_report.sh` (thresholds
as variables at the top, report-time not cut-time, re-tunable over all
historical rows) printing, over `.aurora/stats.d/*.tsv`, era-split at
2026-08-11 (the D75/D76 instrumentation cutover):

1. **parking leg FIRST** — per-session claim-held question time
   (`tool_question_s` where the row held a live claim), flag >30 min,
   aggregated by distinct claim. This is the headline: it measures the
   scarce resource directly, and it is TOOL-167's build trigger.
2. wall outliers (>2 h) with `wall_s/llm_active_s` ratio — the
   parked-session shape (flag wall>4h AND ratio>4).
3. attention sinks (`tool_question_s`+`idle_s` as the user-attention upper
   bound, `msgs_user` as intervention count) — print coverage beside the
   number (45% of rows read zero/unreadable).
4. context-pressure (peak_context; the 400 k+ trio) and blind-split count
   (`-` time-split rows, currently 40 — all Kimi until TOOL-162 lands).
5. bash-share per model (P6 folded here — one aggregation over `tool_top`).
6. weekly totals by task family and by model: wall, messages, tool-errors —
   **passive model comparison** (the narrowed A/B; no imposed alternation —
   the ritual seat killed active experimentation as an attention tax, the
   telemetry/routing seats accepted passive observation as satisfying the
   measurement need).
7. cost_est printed as a provenance column, **never thresholded** — the
   $7.77/line session was the repo's best-spent session (it filed
   TOOL-73..78); dollar flags misprice coordination work by construction.

An optional one-line `task.sh report` passthrough may be added, sequenced to
not collide with TOOL-110's live claim on the selftest chapter.

**What it must not do.** Never write; never gate (advisory only — flags
inform, they do not trigger action on completed sessions); never extend
`agent_stats.sh --report` while TOOL-110 is in flight; never flag on any
line-count denominator (killed by the panel — TOOL-159's 30 dep-edge
deletions are exactly what line metrics misprice); never re-bill the user —
`tool_question_s` is user time, and the fix for it is question placement
(TOOL-168), never faster answering. D22 stands.

**The extension it leaves room for (D12).** TOOL-166 (done-marker join:
claimed_at→land wall per task) and TOOL-165 (gate-pass-first-try) both
extend this tool's leg set; the variables-at-the-top threshold table is the
named seam so adding a leg never touches existing ones. TOOL-167's
parking-budget trigger reads the parking leg's output.
