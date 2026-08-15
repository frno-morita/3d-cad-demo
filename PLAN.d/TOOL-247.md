### TOOL-247 -- evaluation/claimless filing: assert the quiet-tree precondition before writing coordination files -- the run-mode model is that evaluations and ideas passes run ONLY when the board is quiet (no live claims, primary clean), but today that is a convention, not a check, so a future evaluation can silently strand work exactly as 2026-08-15's did. Make the claimless filing path REFUSE unless claims is empty and the primary tree is clean. Crucially, SPLIT the write class: brand-new rows (path-disjoint, D69) get the quiet path; AMENDMENTS to existing coordination files (another task's brief, a dep edge, PLAN.md) are shared-file edits and still need a claim or an explicit quiet assertion, because two agents amending one brief CAN collide -- 2026-08-15 amended TOOL-148/178 briefs and 3 dep edges, which is the half that was never quiet-safe … done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The run-mode model (.opencode/run-mode.md, and the user's
own statement 2026-08-15) is that evaluations and ideas passes run ONLY
when the board is quiet — no live claims, primary clean. Today that is a
*convention*, not a check: the evaluation flow reads `task.sh claims` at
menu time but nothing *enforces* it at write time, and `cmd_file` writes
coordination files with no precondition at all. So 2026-08-15's evaluation
filed 24 files into the primary with no claim and no check, and they
stranded until the user committed by hand. Worse, the session *amended*
existing coordination files — TOOL-148/178 briefs and three dep edges on
TOOL-183/185/226 — which are **shared-file edits**, not path-disjoint new
rows; two agents amending one brief genuinely can collide, so that half was
never quiet-safe and the quiet-tree *assumption* did not cover it.

**What done looks like.** The claimless filing path **refuses** unless
`task.sh claims` is empty AND the primary tree is clean — converting the
quiet-tree assumption into an enforced invariant. And the write class is
SPLIT: (a) brand-new rows (path-disjoint, D69) take the quiet path — assert
quiet, then file-and-land per TOOL-246; (b) **amendments** to existing
coordination files (another task's brief, a dep edge, PLAN.md) require a
live claim or an explicit, separately-named quiet assertion, because they
are shared-file edits. The refusal message names which leg failed (live
claims present, or a dirty primary) so the agent knows to wait or to claim.

**What it must not do.** Do not weaken the claim discipline for *source*
edits — this row governs coordination files only; a claimless run still may
not touch `crate/`, `crate-wasm/`, `src/`, or `scripts/` source. The quiet
assertion is not a licence to skip TOOL-246's landing — a quiet filing that
does not land is exactly the stranding this row exists to prevent, so the
two compose (assert quiet, THEN land). Do not make the amendment path
claimless-by-default: amendments stay under claim discipline unless a
separately-named, opt-in quiet assertion is built, and that opt-in is its
own decision. Depends on TOOL-246 (the landing verb this assertion makes
safe); it is the policy half, TOOL-246 is the mechanism half.

**The extension it leaves room for (D12).** `.opencode/agent/evaluate.md`
and the ideas-pass template are where the *agent-facing* rule lands — the
assertion is in `scripts/task.sh`, but the agents must be told the split
exists (new rows quiet-safe, amendments not). The named extension is a
future opt-in amendment-quiet mode; this row fixes the default and leaves
that door closed but unblocked.
