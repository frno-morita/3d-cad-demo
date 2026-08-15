### TOOL-259 -- PLAN.d/TOOL-254.md+TOOL-256.md: convert 3 residual D24-frozen line-number citations (georef.rs:191-198, objects.rs:771-785, task.sh:4566) to file#anchor or file-only form -- solstice-pass briefs filed 2026-08-15 with the frozen shape, red on the integration tip (IDEA-256's family, new filings after its TOOL-205..211 correction); every session's done citations leg fails on them until converted ... done 2026-08-15

Filed by solarwind.20260815-103254-5c4 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `scripts/check_citations.sh` on the integration tip
reports three `frozen` findings, all in solstice-pass briefs filed
2026-08-15: two in `PLAN.d/TOOL-254.md` (its evidence section naming
`crate/src/model/georef.rs`'s offsets table, and its boundary section
naming `crate-wasm/src/wasm_api/objects.rs`'s CRS guard, both by line
number) and one in `PLAN.d/TOOL-256.md` (its evidence section naming
`scripts/task.sh`'s `blame_context` call by line number). Same family as
IDEA-256 (the TOOL-205..211 briefs), but those rows were filed AFTER
IDEA-256's correction landed, so the tip is red again: every session's
`done` citations leg fails on lines the finisher did not write, and
TOOL-257's `done` on 2026-08-15 had to `--force` past them. cite:unchecked
— the findings are line-number citations, which this paragraph describes
without quoting any.

**What done looks like.** The three citations read as `file#anchor` where
the target is a named item (a Rust const/fn, a shell function) or the
file alone where nothing names it, per D24 — and `check_citations.sh`
reports 0 findings on the tip. Prose meaning unchanged; only the citation
form moves. TOOL-257.md's own finding was already converted by
solarwind.20260815-103254-5c4 and is NOT part of this row.

**What it must not do.** Do not edit any other brief — TOOL-254's owner
is its blocked row, TOOL-256's likewise; this row touches exactly the two
files named and only their citation lines. Do not weaken the citations
leg or waive the findings; convert them. Do not renumber or reword the
briefs' content.

**The extension it leaves room for (D12).** None named — a mechanical
conversion; the simpler design wins. If the solstice filing path keeps
emitting line-number citations, that is a `task.sh file`/triage-pass
defect, not this row's scope (file it when measured).
