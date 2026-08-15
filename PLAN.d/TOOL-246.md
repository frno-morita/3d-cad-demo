### TOOL-246 -- task.sh file: atomic file-and-land for coordination rows -- today cmd_file writes the row+brief into the CURRENT tree and leaves it UNCOMMITTED, so a claimless run (evaluation/ideas pass) strands filings in the primary with no verb to land them (measured 2026-08-15: 24 eval files sat uncommitted until the user committed by hand; carry_claim_files moves only ONE claimed task's own row, so there was no recovery path). New-row filings are path-disjoint by construction (D69), so they need no workspace isolation -- they need a LANDING path. Add --land (or a file-land verb) that publishes the new row+brief to the board in the same call, so a filing never outlives its command uncommitted … done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Measured 2026-08-15. `cmd_file` writes the row to
`$TASKS_D/$id.tsv` and the brief stub to `$PLAN_D/$id.md` under `$ROOT` —
the *current* tree — and leaves both uncommitted (scripts/task.sh,
`cmd_file`, the write at the `# --- write` leg, and the closing
"untracked coordination files … ride the session's finishing commit"
note). For a claimed task in a workspace that is correct: the filings ride
the finishing commit. For a **claimless** run (an evaluation or ideas pass
that files follow-ups) there is no finishing commit and no claim, so the
filings strand in the primary with no verb to land them. The only
relocation mechanism, `carry_claim_files` (scripts/task.sh:5112), moves
exactly ONE claimed task's own row+brief and only under a live claim — it
has no concept of a multi-row claimless filing, so 2026-08-15's 24 files
had no recovery path and the user committed them by hand. The root point:
D75's workspace isolation exists to stop two agents colliding over *shared
source files*. A brand-new row is path-disjoint by construction (D69 — its
own minted file, never an edit to a shared one), so two *filings* cannot
collide; what they need is not isolation but a **landing path**.

**What done looks like.** `task.sh file` (or a companion `file-land` verb)
publishes the new row+brief to the board in the same call that writes it,
so a coordination filing never outlives its command uncommitted. After
filing, the row is visible to every checkout (not just the filing tree) and
`git status` in the primary is clean of that filing. The claimed-task path
is unchanged: a row filed by a claimed task in its workspace still rides
that task's finishing commit — this row adds the *claimless* landing, it
does not reroute the claimed one.

**What it must not do.** This is not a backdoor around D75 for *source*
edits — the atomic land applies to the coordination artifacts the filing
itself just created (the new `.aurora/tasks.d/<id>.tsv` +
`PLAN.d/<id>.md`), never to arbitrary dirty source in the tree. It must not
become a whole-tree commit (the fe095c8 configuration the primary-tree
guard at scripts/task.sh:4960 refuses). Never push to `origin` — landing is
the board push, per D63/D75. Amendments to *existing* coordination files
(another task's brief, a dep edge, PLAN.md) are out of scope here — they
are shared-file edits and belong to TOOL-247's split, not to this
new-row-landing path.

**The extension it leaves room for (D12).** TOOL-247's quiet-tree assertion
is the direct consumer: the landing verb is what makes the quiet path
*safe* (a filing lands instantly, so nothing is left uncommitted to
strand), and the assertion is what makes it *honest* (refuses when the
quiet precondition the model assumes does not hold). The seam this row adds
— publish-on-file — is where the assertion hangs.
