### TOOL-46 — D35's fmt boundary is invisible until after the damage (promoted from `IDEA-143`, triage pass 2026-08-08) — done 2026-08-08

**The evidence.** D35 records the rule — in the shared tree, crate-wide
`cargo fmt` reformats other agents' dirty in-flight files — but only in the
decision table and the worktree notes, which nothing makes an agent read before
formatting. What an agent does read first, `AGENTS.md#Commands`, lists only
`pnpm lint:core` (check-only, safe), and `scripts/task.sh` prints its per-file
rustfmt advice (`TOOL-5`'s fix) only *after* a fmt leg has failed. The cost is
measured twice: `0.4d`'s session recorded that a crate-wide fmt would have
reformatted two other agents' dirty files (that record became D35), and on
2026-08-08 a session ran one with 8 dirty files belonging to three live claims
(`IDEA-143`). The correction on `IDEA-143` confirms the gap is unowned:
`TOOL-22`, which owned `AGENTS.md`, was cut under D41, and `TOOL-28`/`TOOL-29`
shipped without touching the file.

**What done looks like.** The rule sits where an agent reads before acting:
`AGENTS.md#Commands` carries a table row or a short paragraph beside the table
stating that formatting in the shared tree is per-file only — `cargo fmt --`
on files your claim owns, never crate-wide — and citing D35. A reader who has
loaded only `AGENTS.md` knows the rule before the session's first format.

**What it must not do.** `AGENTS.md` is the entire file set. Do not touch
`scripts/task.sh` — `TOOL-31`, `TOOL-40` and `SETUP-3` queue on it, and its
post-failure advice already names offending files. Do not add a checker or a
lint leg: D41 cut process tooling, and the failure here is pre-action
ignorance, not missed detection. Do not restate D35's worktree escape hatch —
cite it, the way D41 left it recorded (the technique is by-hand now).

**Shipped 2026-08-08 (`ribbon.20260808-201602-0a3`).** `AGENTS.md#Commands` gained
both halves: a table row for `rustfmt --edition 2021 <your files>` and a
`### Format per file, never crate-wide (D35)` subsection above the `npx` one.
**Two corrections to the brief, both measured, not argued.** The brief's
`cargo fmt -- <files>` **does not scope**: `cargo fmt` takes no path argument at
all, so the documented command is `rustfmt` directly — which is also what
`task.sh done` advises (`TOOL-5`), so the two agree rather than offering two
recipes. And a *new* sharp edge the rule did not cover: `rustfmt` descends into
the modules a file declares, so `rustfmt` on a `mod.rs` you own rewrites every
child module too — verified in a throwaway copy under `/tmp` (a deliberately
mangled `geometry/seed.rs` was reformatted by a run naming only
`geometry/mod.rs`), and `--skip-children` is nightly-only, rejected by stable
rustfmt 1.9 with or without `--unstable-features`. Hence "name the leaf files,
and read `git status` afterwards". Nothing in `scripts/task.sh` was touched.

