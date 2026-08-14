### TOOL-168 -- Flat-rate attention rules: question placement off the claim, claim-aware end-of-run menu, recorded flat-rate decision ... done 2026-08-14

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** The user stated on 2026-08-14 that the agent seat is a
FLAT-RATE subscription: dollars are not the scarce resource. The four-seat
panel's re-synthesis (this session's fragment) re-pointed every surviving
instrument at what IS scarce: **user attention and wall-clock, board
throughput, context safety, gate-passed quality.** Measured corpus facts
(316 rows): 61.7 h of question-tool time (24.5% of all wall); 46.3 h of it
claim-held; 86.5% concentrated in 10 sessions; Pearson(msgs_user,
question_min) = -0.04 — parking is user ABSENCE (overnight), not
deliberation; 3 of the 4 overnight menu parks were end-of-run menus
presented WHILE a claim was live. User steering bandwidth: median 1
message/session, p90=3, busiest day 75 sessions on 91 messages — the user's
message budget is the binding constraint on parallelism, so flat-rate buys
zero-question autonomous work, not more questions. The ritual seat's
central finding: **the fix is question PLACEMENT, not question count** —
adding confirmations taxes the cheap 95% (median menu: 0.8 min) to guard a
failure the expensive 5% never had.

**What done looks like.** Prose changes, all in one row:

1. **PLAN.md decision log** gains the flat-rate entry: dollars are not the
   scarce resource; attention/wall-clock are; every cost_est reading from
   now on is provenance, never a threshold; this re-points every future
   evaluation pass. (One entry, citing the panel session's fragment.)
2. **AGENTS.md** gains the question-placement rule: a question that can be
   asked is asked BEFORE `task.sh start` (pre-claim) or AFTER `land`
   (post-release); a mid-claim question expected to outlast the work so far
   ends the session instead (the answer re-opens it — the menu protocol
   already treats a typed answer as a session instruction). Claims are not
   held through unanswered long pauses. TOOL-167 is named as the recorded
   upgrade path when the measured trigger fires.
3. **`.opencode/run-mode.md`** gains the claim-aware end-of-run menu: a
   session holding a live claim presents the Exit/Do-fixes menu only after
   `finish` lands, else defaults to Exit. (This deletes the mechanism
   behind 3 of the 4 overnight menu parks at zero tooling cost.)
4. **`AGENTS.md` routing habit, re-motivated**: model routing by task shape
   stays a RECOMMENDATION (never a fixed gate — the routing seat's
   no-exit-criteria fight), justified on latency/attention/quality axes
   (gate-pass-first-try, TOOL-165), never on dollars. The passive
   model comparison lives in TOOL-163's report; no imposed alternation.
5. **Premium recorded-order rule, re-justified as an attention rule**: a
   claimless premium-model session names the user's order in its first
   report block — a premium session is a claim on the user's next decision
   (9.8 h question stalls), and the record is what distinguishes
   user-chosen from agent-drifted.
6. `.opencode/skill/task-coordination/SKILL.md` mirrors the placement rule
   where the claim lifecycle is taught.

`task.sh lint` stays clean; no mechanism changes hands (this row is prose
only; TOOL-163/167 carry the instruments).

**What it must not do.** Never add mandatory confirmations "because dollars
are free" (the panel's named failure: new questions spend the user's
60-90 messages/day budget that cannot be purchased); never turn the routing
recommendation into a model pin (D55's gate is a special case, twice
relaxed; the repo's trajectory is away from pins as evidence accumulates);
never frame `tool_question_s` as agent waste — it is user time, and fewer
better-placed questions is the only honest fix.

**The extension it leaves room for (D12).** TOOL-167 (suspended-claim
state) is the named mechanism this prose defers; the placement rule's
"expected to outlast the work so far" is deliberately judgment-shaped so
the future suspension command has a semantic to hook (the pause that would
have ended the session becomes a suspend instead).
