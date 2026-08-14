### TOOL-165 -- Record gate-pass-first-try in stats rows (the quality discriminant flat-rate model routing needs) ... done 2026-08-14

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** Under the flat-rate premise (user, 2026-08-14) model
routing compares wall-clock and quality, not dollars. The corpus shows
Kimi-K3 within 8% wall of Opus on tasked rows (2,848 s vs 2,640 s medians)
on a harder diff sample (157 vs 40 median lines) with tool-errors at parity
— no measured gradient justifies "strongest model everywhere." The routing
seat's verdict: the discriminant that would settle routing is
**gate-pass-first-try** (did the session's first `task.sh done` pass, or did
it refuse and re-run?), and no stats field records it. Done-gate refusals
appear in 67 of 158 session fragments (104 mentions) — heavily exercised by
design ("its value is the fix-and-re-run loop") — but their per-session
count lives only in prose fragments no report can aggregate. A refusal is a
gate-failed attempt that still consumed a claim-slot: the cleanest
per-session quality signal available under any pricing model.

**What done looks like.** Stats rows carry a `done_refusals` (or
equivalently named) count, cut at stats time. The telemetry seat's
constraint: a refusal count is derivable from `tool_errors` on the bash tool
ONLY if the done gate fails with a non-zero exit — which it does — but
`tool_errors` aggregates all bash calls, so it is NOT a refusal counter;
the honest source is either the events refs (`refs/aurora/stats/*`, D77) or
an explicit counter the stats cut records (the brief leaves the choice to
the implementer, who must say in the row which source and why). The field
follows TOOL-164's schema-key discipline (additive, `-` for absent,
backfill-friendly). TOOL-163's report prints gate-pass-first-try rate per
model per task family — the passive A/B's quality axis.

**What it must not do.** Never read message content (agent_stats.sh's
privacy rule, lines 14-16, is load-bearing — the count comes from exit
codes or events refs, never from grepping refusal text); never turn the
count into a gate (it is a routing-quality signal, not a performance
review); never break schema-2 readers.

**The extension it leaves room for (D12).** A future `done` could record
refusal REASONS by class (test red, lint red, anchor broken) through the
same key — the count is the floor, the classification is the named
extension, and neither requires touching the row format.
