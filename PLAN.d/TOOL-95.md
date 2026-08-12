### TOOL-95 — two dead `.aurora/*.tsv` pointers, and the waivers holding them — done 2026-08-12

Filed by `nacreous.20260811-194737-403` at the end of **TOOL-92**, which is both
the evidence and the reason this is a separate row: TOOL-92 taught
`scripts/check_citations.sh` to read source comments, the new scan found these
two, and TOOL-92 owned neither file — its `files:` column is that one script,
deliberately, because "a checker that rewrites its own inputs proves nothing"
(`PLAN.d/TOOL-92.md`).

**Evidence.** Both are real rot of exactly the class the scan exists for: D69
replaced two whole-file queues with one-file-per-row directories, and the
comments still send a reader to the file that was deleted.

1. `crate/src/kernel/mod.rs#Module map, with the owning task` names
   `.aurora/tasks.tsv`. The directory is `.aurora/tasks.d/` (D69).
2. `scripts/task.sh` names `.aurora/ideas.tsv` in the comment above its idea
   queue handling. The directory is `.aurora/ideas.d/` (D69).

Each is silenced today by a row in `COMMENT_WAIVERS` in
`scripts/check_citations.sh#COMMENT_WAIVERS`, tagged `ROT, real` and naming this
task. Nothing else about them is broken: the gate is green *because* of the
waiver, which is the state this row ends.

**What done looks like.**

1. Both comments name the directory that exists. A sentence about the old file
   may stay if it is genuinely historical — then it carries `cite:unchecked`
   with its reason, which is the durable form the waiver was standing in for.
2. The two `ROT, real` rows are **deleted** from `COMMENT_WAIVERS`.
3. `./scripts/check_citations.sh` is green with no `COMMENT_WAIVERS row matches
   nothing any more` note — that note is what a forgotten waiver prints, and
   leaving one is the failure this row is closing, not opening.
4. `pnpm lint:core`, `shellcheck` and `scripts/task_selftest.sh` clean: the row
   owns two shell-adjacent files, so `done` runs the coordination suite.

**What it must not do.**

- **Do not touch the other five waiver rows.** They are prose about a deletion
  (`wasm_api.rs`, four sites) and illustrations naming files that never existed
  (`x.rs`, `ops.rs`, `ops_test.rs`). Retiring those means putting
  `cite:unchecked` into `crate/tests/purity.rs`,
  `crate/tests/registry_reachability.rs`, `crate-wasm/src/wasm_api/mod.rs` and
  `scripts/task.sh` — three of them files this row does not own, and no bug is
  fixed by doing it. If someone wants that cleanup it is its own row, and its
  value is only that the list gets shorter.
- **Do not widen the scan.** The stale *directory* prefix on a file that moved
  (`crate/tests/shaders.rs` for `crate-wasm/tests/shaders.rs`, 8 sites) passes
  by design — TOOL-92's header argues that case out, and re-opening it here
  would put eight more files in this row's `files:` column.
- **Do not edit `crate/src/lib.rs`** (SETUP-1) — `kernel/mod.rs` is a module
  header, not the registration file.

**Room left (D12).** The `cite:unchecked` marker is the extension already built
for this: whoever writes the next sentence about a deleted file needs no change
to the checker and no row here.

---

**Added 2026-08-12 by `vesper.20260812-055035-a21` (user-ordered general
evaluation) — a second, unrelated stale-text fix in a file this row already
owns.** Filed here rather than as a new row because a second row over
`scripts/task.sh` would be two agents queueing for one file; take it or leave
it, but it is three lines and you will have the file open.

`scripts/task.sh` tells agents the stem vocabulary is **closed**, in the three
places an agent actually reads, while the rule and the code both say it is
open:

- `scripts/task.sh` — `session`'s usage line: "The suffix is optional; a bare
  VOCABULARY name works as before."
- `scripts/task.sh` — the claim-refusal advice: "Pick an UNUSED name from the
  aurora vocabulary -- $AURORA_STEMS".
- `scripts/task.sh` — the `session` epilogue: "Stems come from the aurora
  vocabulary: $AURORA_STEMS."

Against them: `AGENTS.md` says "**Use any UNUSED single-word stem**: the
six-name vocabulary is a convenience, not a closed set (D53)", and
`scripts/task.sh`'s own comment above `owner_names_somebody` agrees — "The
vocabulary is therefore a convenience, not a cage: a seventh name is one
`session seventh` away from being claimable." The implementation accepts any
stem carrying a minted session tag.

**Consequence, measured this session:** `./scripts/task.sh session vesper`
minted `vesper.20260812-055035-a21` successfully and *then* printed "Stems come
from the aurora vocabulary: borealis australis corona airglow substorm keogram."
An agent that believes the message picks from six stems that are almost
certainly taken — 48 distinct stems appear in `SESSIONS.d/` already, 43 of them
on 2026-08-11 alone, so the six-name list has been wrong for longer than it has
been right. D53 is the decision; these three strings are the last place it did
not land.

**Suggested shape:** keep `$AURORA_STEMS` as the *suggestion* it is — e.g.
"Stems are free-form; the aurora vocabulary is a convenience: $AURORA_STEMS" —
rather than deleting the list, which is genuinely useful to an agent with no
opinion. Do not change `owner_names_somebody`; it is already correct.
