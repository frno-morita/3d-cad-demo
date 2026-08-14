### TOOL-230 -- Rewrite the 21 line-number citations in the TOOL-205..211 briefs as file#anchor (D24): the citations leg of done is RED on the landed board for every claim whose own tree is clean, forcing a --force on every task until fixed (measured on TOOL-190, 2026-08-14) ... done 2026-08-14

Filed by zodiacal.20260814-212811-d23 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** On 2026-08-14 `task.sh done TOOL-190` in a workspace
whose own diff touched only `crate/src/kernel/topo/validate.rs` FAILED the
citations leg with 21 `frozen` findings, every one in a brief filed landed
by `9d8e505` (the 2026-08-14 general-evaluation panel's rows TOOL-205..211):
`PLAN.d/TOOL-205.md` lines 8/12/14, `PLAN.d/TOOL-206.md` lines
8/10/19/23/25/28(twice), `PLAN.d/TOOL-207.md` line 13, `PLAN.d/TOOL-208.md`
9/12/15/19, `PLAN.d/TOOL-209.md` 8/11, `PLAN.d/TOOL-210.md` 8/11,
`PLAN.d/TOOL-211.md` 10/12. All cite `file.rs:NNN` or `file.rs:NNN-MMM`,
which D24 forbids in a live section. The gate is repo-wide, so every
session's `done` runs red until these are rewritten — TOOL-190 shipped only
via `--force`, and so will every other task.

**What done looks like.** `bash scripts/check_citations.sh` (the citations
leg of `done`) reports `0 finding(s)` for these seven files: each of the 21
line-number citations rewritten as `file#anchor` — cite the enclosing item
(`crate/src/command/registry.rs#pub fn insert`-style), or the file alone
when the target is a module header with nothing to name. Two locations want
two citations, not one carrying a range.

**What it must not do.** Do not touch any row other than the seven named
briefs — the tasks themselves are unstarted and their files belong to their
future claimers; this row edits only the `PLAN.d/` text. Do not "fix" the
checker (`scripts/check_citations.sh`): the line-number rule is D24's, and
the findings are correct. Do not reword the briefs' substance; the panel's
evidence stays, only the citation *form* changes.

**The extension it leaves room for (D12).** None — a mechanical repair of
landed text to the recorded format. The simpler design wins.
