### TOOL-469 -- Performance budgets + reference-scene ladder decision row for PLAN.md: interactive p95 <= 16.6ms median 8ms on named mid hardware at named scenes (S1 house-on-terrain, S2 1k campus, S3 10k block, S4 100k repetition, T1 8192^2 stride orbit, V1 50k vegetation); encoder CPU <= 2ms at 10k objects; steady-orbit upload <= 1MB/frame; headless >= 30 print-res frames/min; GPU memory <= 1GB campus; per-feature tiers AO 1.5ms shadows 2.0ms IBL 0.2ms -- breach tiers down, never eats the interactive budget

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
