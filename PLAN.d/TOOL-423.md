### TOOL-423 -- Claimless filing protocol: narrow file --land's quiet-board gate to the filing's own path-disjoint artifacts (D69); document the busy-board fallback and foreign-dep-amendment rule (AGENTS.md + filing skills) -- 2026-08-17's main/board divergence ... done 2026-08-17

Filed by zenith.20260817-192517-ffe on 2026-08-17, at the user's direct
question ("do we need a task on how agents should file tasks when they might
not have an active claim?") after this session walked the gap by hand.

**The evidence.** Filing rows is a designed CLAIMLESS activity (task-proposal
after `done`, evaluation "Do now" filings, user-ordered roadmap work like
today's Explode arc), but the only landing route built for it refuses
exactly when it is needed: `scripts/task.sh` `cmd_file`'s `--land` asserts
the TOOL-247 quiet-board precondition — "no live claims exist on the board
under ANY stem" — and on 2026-08-17 the board has held a live claim nearly
continuously. A session that files without `--land` must then hand-commit on
the primary's `main` and `land`; the primary flow never replays (its
divergence message says "Rebase ... by hand", and `git rebase` is denied to
agents, D58), so a neighbour landing in the window leaves `main` and the
board DIVERGED with no agent-legal exit — measured this morning: sync
refused with local 20480d1 vs board d6e35bf, and a human had to reconcile.
The second half of the gap: lint rightly demands dep edges for file overlaps,
and when the true direction is "existing far-future row runs AFTER the new
row" (today: TOOL-297 at wave ~95 and TOOL-294 at wave ~93 vs the Explode
arc), the edge lands in the FOREIGN row's tsv — a shared-file edit `--land`
explicitly does not cover and TOOL-247 forbids claimless under a busy board.
Today's session did it anyway with the amendment recorded in each row's
title (the TOOL-305 in-row precedent) because depping a new near-term row on
a wave-95 row is semantically absurd; nothing written down sanctions or
bounds that move.

**What done looks like.** Three parts. (1) `--land`'s precondition narrows
to what it actually protects: a filing that creates ONLY new path-disjoint
files (the row tsv + its brief, D69) cannot collide with any claim, so it
lands under a busy board; the quiet-board assertion stays for anything that
touches an existing file. (2) A `--land`-compatible spelling for the
ordering amendment: either `file` grows a flag that appends a dep edge to a
named foreign row in the same landed commit (recording the amendment in that
row's title, TOOL-305's shape), or the protocol text states the hand route
and its bound — verify `main`==board, commit ONLY the enumerated filing
artifacts, land immediately, re-verify; on a lost race, reset the one
commit, sync, re-commit, re-land (no rebase). (3) The protocol paragraph
lands where the actor reads it: AGENTS.md (beside the finish/file rows) and
both filing skills, so the next claimless filer follows a written rule
instead of re-deriving today's judgement call.

**What it must not do.** Do not weaken TOOL-247 for shared-file edits — the
quiet-tree rule stays for amendments outside the narrowed `--land` shape. Do
not permit `git rebase` (D58 stands; the fallback is reset-and-retry, never
replay). Do not move the one-task-per-session or questions-off-the-claim
rules while editing their neighbourhood. Ordering vs the `scripts/task.sh`
chain (400->399->397->403): originally filed as dep TOOL-403 (behind the
chain's tail, wave 20); FLIPPED on 2026-08-17 at the user's order — this row
deps `-` and TOOL-400 deps it, so the protocol lands before the chain and
every claimless filing in between stops re-deriving the fallback by hand.
The chain rows rebase across a doc-plus-one-gate change trivially.

**The extension it leaves room for (D12).** If claimless filing volume keeps
growing (evaluation passes now file in batches), the recorded upgrade is a
board-side filing ref — filings land as refs the way claims/burns do, no
`main` commit at all — which TOOL-246's commit-exactly-the-artifacts shape
already points at. Build it when a narrowed `--land` still loses races, not
before.

**What shipped (zenith.20260817-192517-ffe, 2026-08-17).** Three changes in
`scripts/task.sh#file_land_artifacts`, the protocol section in AGENTS.md, and
pointers in both filing skills — plus one defect this row did not know it was
filed about:

- **The quiet-board leg is gone** (was TOOL-247's leg 1). Its stated hazard —
  a filing re-basing a claimed workspace across an unseen commit — is what
  every land does to every workspace, and the claimed flow already absorbs it
  (replay + regate). What made a coordination filing safe was never a quiet
  board; it is that the artifacts are path-disjoint NEW files.
- **Path-disjointness is now ENFORCED, not assumed**: an artifact whose path
  already exists in HEAD refuses before anything is committed, so the route
  cannot quietly widen into amending shared files. Unreachable through the
  CLI today (ids are always minted fresh); it is the tripwire for a future
  edit.
- **The dirty-tree leg was self-refusing, found mid-implementation**: it read
  `git status --porcelain` AFTER cmd_file wrote the row, so the filing's own
  untracked artifacts reddened it on every call — `--land` had never once
  landed anything, which is why it had zero selftest coverage and why
  2026-08-17's claimless filers all fell back to hand commits before the
  quiet-board leg even mattered. The leg now resolves the artifact paths
  first and refuses only FOREIGN status lines, which keeps the actual
  invariant (no in-flight work swept up or published past) intact.
- **Selftest pins** (file chapter, chunk 11; `scripts/task_selftest.sh` added
  to this row's files at build time — its four live owners are all ordered
  after this row since the 400-deps-423 flip): the claim HOLDER is still
  refused at the land leg by name; a claimless filing LANDS beside a live
  claim with the box's fixture dirt stashed as the foreign-dirt case; the box
  is restored afterwards (HEAD reset, fixture board branch force-restored or
  deleted, stash popped) so the --jobs 1 inheritance stays byte-stable.
- **AGENTS.md** gained "Claimless filings and the busy board (TOOL-423)": the
  narrowed --land contract, and the guarded hand route for the one shared-file
  edit a filing may need (the ordering edge in a foreign row, TOOL-305's
  in-row shape): verify tips agree, commit only the enumerated artifacts,
  land at once, re-verify; lost race = stash/sync/pop/re-commit, never
  `git rebase` (D58). task-proposal and idea-capture each point at it.
