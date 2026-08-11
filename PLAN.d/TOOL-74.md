### TOOL-74 — the done gate runs its ~2 s citations leg first — done 2026-08-11

**Evidence.** `task.sh events done` (D77 telemetry,
`scripts/task.sh#record_done_event`): 16 gate runs recorded as of 2026-08-11,
12 green, 4 red — and all four reds are `leg=citations`. Each red was
discovered only after the tests/clippy/fmt/wasm legs had already run: the cold
reds cost 64 s (0.4n) and 71 s (TOOL-69) before a leg that itself takes ~2–3 s
(the warm green re-runs measured 3 s total). The leg order is tests → clippy →
fmt → wasm → citations (`scripts/task.sh#V_LEG=citations` sits at the bottom
of the verify chain), so the cheapest check with the worst observed red rate
runs last, and ~27 % of gate runs so far have paid one full extra gate cycle
for an anchor typo.

**What done looks like.**

1. The citations leg runs before the build/test legs inside `done`'s verify
   phase; everything else keeps its relative order.
2. The test-total reporting (`V_TESTS`, read from the tests leg's log — the
   comment in the tests leg says why it must be read there) still works, and
   `done`'s green output still prints the same totals line.
3. `leg_is_attributable` semantics are unchanged: citations remains the leg
   that is never attributed to a neighbour (its citing prose and cited symbol
   are in different files by construction — the comment above the leg says
   so), and the foreign/unheld blame paths still behave identically for the
   legs that are attributable.
4. `commit`'s own re-run of the citations check (`scripts/task.sh#cmd_commit`,
   TOOL-58) is untouched — it exists because `done` runs before the session
   log is written, which stays true under any leg order.
5. Selftest: a broken anchor now reds the gate before any cargo leg runs
   (observable by duration or by leg order in the refusal), and a green gate
   is byte-identical in its OK lines apart from order.

**Must not.** Do not scope or weaken the leg (D23: it has no scoped form and
is not optional). Do not touch the events schema — `leg=citations` in old rows
must keep meaning what it meant. Do not reorder the Rust legs relative to each
other without evidence; this row's evidence covers only citations-first.

**Shipped 2026-08-11** (chorus). The citations block moved to the head of
`scripts/task.sh#run_verification`; nothing else moved, so the chain is now
citations → tests → clippy → fmt → wasm → (shellcheck, selftest, typecheck,
each still scoped by `files:`). Measured on this workspace: the leg itself
costs **0.20 s** against the 64–71 s of cold Rust legs it used to sit behind,
so a broken anchor is now refused before a compiler runs. The leg's body,
message strings, `V_LEG=citations` key and `V_ADVICE` text are byte-identical
— only the position changed — so the D77 event rows keep their meaning, D23's
"not optional, no scoped form" is untouched, and `leg_is_attributable` still
excludes citations (a PLAN.md line number cannot name whose break it is, the
0.4l case). `V_TESTS` still comes out of the tests leg's own log at the moment
it is written, which is why that read did NOT follow the reorder; the green
gate prints the same totals line (1279 tests pass on this run). `cmd_commit`'s
TOOL-58 rider is untouched: it re-runs the check because `done` precedes the
session-log write, which holds under any leg order. Selftest: 1005 checks
pass, 2 skipped, with the ordering asserted by POSITION — a new
`expect_out_before` helper compares output line numbers, because every
existing citations check passes just as happily with the leg at the bottom.
Verified by regression: a copy of `task.sh` with the old order fails exactly
the two new ordering checks and nothing else.
