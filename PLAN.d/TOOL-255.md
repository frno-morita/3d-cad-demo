### TOOL-255 -- task.sh file: write rows into the claim's workspace, not the command's cwd -- a session whose shell sits in the primary strands untracked rows there (TOOL-97's failure mode, re-hit 2026-08-14); resolve the live claim's workspace from the board and write there, or refuse when cwd is not that workspace (IDEA-242, triaged 2026-08-15) ... done 2026-08-15

Filed by solstice.20260815-081515-fec on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `cmd_file` in `scripts/task.sh` (from line 7384) writes its
row and brief into `$ROOT` — the tree the command happens to run from — with
no cross-check against the caller's claim. A claimed session whose shell sits
in the primary checkout strands its rows there untracked: the workspace's
`show`/`lint`/`done` cannot see them (measured on TOOL-69 and PERF-3, both of
which spent a session hunting `unknown task` for ids they could see on
screen), and the rows ride no finishing commit. Re-hit by
parhelion.20260814-175830-542 on 2026-08-14 (IDEA-242). The machinery to do
better already exists: `in_linked_worktree` (scripts/task.sh:942),
`workspace_path` (964), and `carry_claim_files` (invoked at 384/410) which
already moves a claimed id's row into its workspace at cut time.

**What done looks like.** `task.sh file` run by a caller with a live claim
writes the row and brief into that claim's workspace (resolved from the
board, not from cwd), or refuses with a message naming the workspace path and
the fix, when its cwd is neither the workspace nor a claimless tree. A
claimless run (ideas pass, evaluation follow-up) keeps writing in the primary
exactly as today, and `--land` (TOOL-246) is untouched. A selftest case
asserts the claimed-shell-in-primary shape refuses or redirects rather than
stranding the row.

**What it must not do.** Do not change the mint/CAS sequence, the burn path,
or `--land` semantics (TOOL-246/247/248 all landed 2026-08-15 and own those
shapes). Do not guess a workspace when the caller holds no claim — claimless
is a legal filing mode (idea-capture's own route). Do not move the failure to
`done` time: the stranding is silent today precisely because nothing refuses
at write time.

**The extension it leaves room for (D12).** The workspace-resolution seam
(claim -> workspace path from the board) is the same lookup a future
"file on behalf of another row's workspace" or a multi-workspace session
would need; resolving it in one helper here leaves that room without building
it.
