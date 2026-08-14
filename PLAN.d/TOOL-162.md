### TOOL-162 -- Re-measure the TOOL-84 shape guard against fast-provider tool windows and re-tier it ... done 2026-08-14

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** `scripts/agent_stats.sh`'s SHAPE GUARD (header chapter and
the guard near lines 447-454) degrades `llm_active_s/tool_s/stall_s/stall_n/
tool_question_s` together to `-` when >=10 calls have a median window <50 ms
— TOOL-84's design, working as intended. Measured live by the telemetry seat
against the 15 GB harness DB on a Kimi-K3 row (`ses_00126d121ffe...`,
TOOL-159): 62 tool calls, sorted windows 10, 12, 13, 13... ms — median ~20
ms, tripping the 50 ms floor with 5x headroom. **40 of 43 Kimi-K3 rows are
blind on the five-field time split; zero blind rows on any Claude model.**
This is not a parser failure — it is a fast-provider harness whose tool
calls genuinely complete in ~15-20 ms (warm-cache Kimi-K3). Under the
flat-rate premise (user, 2026-08-14) wall-clock is THE metric, and the
fast-provider bench cannot decompose its own wall into
generation/execution/waiting — the passive model comparison in TOOL-163
compares nothing without this.

**What done looks like.** The guard's constants (`TOOL_SHAPE_MIN_CALLS`,
`TOOL_SHAPE_MIN_MS`) re-derived against the fast-provider shape with
evidence, using TOOL-84's own "re-measured first" method: either the floor
lowers (with the measurement recorded in the header), or a second guard tier
trusts small windows when the provider is known-fast. A `ses_statFast`
fixture in `scripts/task_selftest.sh` pins the fast-provider shape alongside
the existing `ses_statShape`/`ses_statBlind` fixtures. `--backfill --update`
then re-reads the 40 blind rows. The selftest stays green and its wall does
not grow beyond what TOOL-110's split allows.

**What it must not do.** Do not weaken the guard for the shapes it was
measured on (TOOL-84's stall-accounting correction must keep holding — the
post-fix corpus shows 0.05 h stall in 220 instrumented hours); do not touch
`scripts/task.sh` (TOOL-110 live) beyond the selftest chapter this row
co-owns with TOOL-157 (dep declared); do not "fix" by special-casing a model
name — the tier keys on measured window shape, with provider identity at
most a recorded hint.

**The extension it leaves room for (D12).** The next provider with a new
window shape gets a tier by the same re-measurement protocol, not a new
one-off guard — the fixture pattern (`ses_stat<Shape>`) is the named seam.
TOOL-165's gate-pass-first-try field assumes this row's splits are readable.
