### TOOL-66 — landed workspaces are reclaimed, not hoarded (promotes IDEA-188) … done 2026-08-11

**Evidence.** IDEA-188 (rime, 2026-08-11), ordered directly by the user
2026-08-11 ahead of fleet scale-up: a finished session ends with its worktree
and ~865 MB per-tree build cache (the D75 measurement) still under
`../aurora-work`, and `workspace remove` is a per-id manual step from the
primary that AGENTS.md lists only as an afterwards note — so disk grows
~1 GB per landed session silently. The guards that make removal safe already
exist in `scripts/task.sh#cmd_workspace_remove` (dirty refusal, unlanded
refusal), and `scripts/task.sh#cmd_sync` is where the primary reconciles with
the integration line — it already clears landed claims via
`scripts/task.sh#sync_clear_landed_claims`.

**What done looks like.**

1. `task.sh workspace sweep` removes every workspace that is clean, landed
   (HEAD an ancestor of the board branch tip) and UNCLAIMED, printing each id
   and the size it frees; it skips — saying which and why — dirty trees,
   unlanded commits, live-claim ids, and the tree it is run from. No board
   tip proves nothing landed: sweep then removes nothing and says so.
2. `sync` runs the sweep after `sync_clear_landed_claims`, in that order: a
   landed claim cleared this run frees its workspace for the same run's
   sweep. Nothing swept adds no noise to sync's output.
3. `workspace remove <id>` refuses while a live claim holds `<id>` — the
   sweeper's liveness guard applied to the targeted path: a clean, landed
   tree under a live claim is a WIP-landing agent's base, not residue.
4. `workspace list` states claim liveness per row, so it is the sweep's
   dry run.
5. Selftest cases in the D75 workspace-section box pattern: sweep removes the
   landed-clean-unclaimed tree, keeps dirty / unlanded / claimed ones, sync
   triggers the sweep, remove refuses a live claim.
6. AGENTS.md's "Afterwards, from the primary checkout" note and the
   task-coordination skill's finishing step name sweep beside remove.

**Must not.** Never remove a dirty tree, unlanded commits, a claimed id's
tree, or the tree the command runs inside — the refusals are the feature
(IDEA-188: "safe by construction"). No `--force` flag that bypasses them; the
printed by-hand `git worktree remove --force` stays the only override. An
unreachable board fails loudly per D73 and sweeps nothing. No new telemetry
event kind and no session-liveness protocol: live-claim state is the only
liveness signal the sweep reads.

**Room left.** TOOL-65's running-session guards (D74's sessions namespace)
can later tighten the liveness signal from "no live claim" to "no live claim
and no running session", if claimless-session workspaces turn out to matter
in practice — the sweep's guard is one predicate, swappable in place.
