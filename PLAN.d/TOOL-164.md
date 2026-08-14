### TOOL-164 -- session_kind schema-2 key for stats rows, retro-filled by backfill; claimless sessions gain the stats step ... done 2026-08-14

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** 58 of 316 stats rows carry `task='-'` ($733.41 estimated
spend; **19% of wall-clock / 17% of llm time unattributed** — the flat-rate
re-framing, user 2026-08-14); 44 of the 58 lack even `aurora_session`.
Decomposed by model the blind spot is almost entirely Fable ($635.79
untasked vs $96.76 Opus, $0.85 Kimi): the pipeline cannot name a quarter of
its own activity. The original diagnosis proposed pseudo-task ids
(EVAL-*/MIGRATION-*/MENU) minted into the `task` field — **three panel seats
independently rejected that shape**: it pollutes every per-task-family
aggregate the corpus exists to produce, re-teaches agents the field
tolerates non-board ids, and (ritual seat) hands menu sessions a second
claim-shaped thing to park. The row format is key-value append-only
precisely so a new key breaks nothing (`scripts/agent_stats.sh` — the
schema-2 header chapter: "a metric later does not break every existing
row").

**What done looks like.** A new schema-2-compatible key `session_kind` with
a **closed vocabulary** (`task|eval|ideas|menu|migration|user-order`),
written at cut time from what `task.sh` already knows (whether the caller
holds a claim — `cmd_stats` ~line 6049), and **derived, not claimed**: eval
when `agent=evaluate`, menu/ideas/migration by the session's recorded
shape. `--backfill --update` retro-classifies all 58 existing rows. The
run-mode menu (`.opencode/run-mode.md`) and the ideas-pass template
(`.opencode/command/ideas-pass.md`) gain the missing ritual step: claimless
sessions cut a stats row like everyone else (menu sessions today cut no
row). `task_source` keeps its meaning; the `task` field keeps holding real
board ids or an honest `-`. The lint gains no new surface (the key is
stats-side, not graph-side). TOOL-163's report groups by `session_kind`;
the closed vocabulary is named in the report's header comment so pseudo-kind
sprawl reads as a finding.

**What it must not do.** Never mint pseudo-task ids into `.aurora/tasks.d/`
or the `task` field (the category error the panel killed: an evaluation
pass has no `done` gate to pass, and forcing one re-introduces
invent-work-to-close-the-ritual); never make kinds claimable; never break
schema-2 readers (`row_val` returns `-` for absent keys — the mechanism is
already there). Dep on TOOL-162 (same file; the guard re-tier lands first)
and TOOL-163 (the report groups by this key).

**The extension it leaves room for (D12).** TOOL-165 (gate-pass-first-try)
is the next key added by this same discipline — "adding a metric later does
not break every existing row" is the stated design (`scripts/agent_stats.sh`
schema-2 header chapter);
this row is the proof of that seam and the template for the next one.
