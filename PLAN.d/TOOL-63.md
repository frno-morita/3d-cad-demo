### TOOL-63 — a directory pathspec is dropped whole (filed by `F4a`, 2026-08-09) … done 2026-08-09

**Evidence.** Measured in this tree, with a commit to point at. `F7`'s claim
owned exactly one path, the directory `crate/src/persist`. Its finishing
`task.sh commit` ran at 18:46:45Z while `F4a`'s claim — live since 18:46:09Z —
held `crate/src/persist/export/gltf.rs`, one file *inside* it.
`scripts/task.sh#claim_owning_path` tests ownership with
`scripts/task.sh#shared_files`, which is containment in both directions, so the
whole entry was withheld and commit `ba2439c` carries four paths: the marker,
both TSV/doc files, and nothing of the crate. `crate/src/persist/mod.rs` and the
entire new `crate/src/persist/import/` — the row's whole deliverable, an
importer and its tests — were still uncommitted hours later, while
`.aurora/done/F7` says the row shipped and `F7a`/`F1c` read as unblocked against
code that is not at HEAD. D59 anticipated "an attribution smear, not a lost
change" for a *file*; at directory granularity the same rule loses a feature,
and the session that lost it had no way to know (the report names the held path,
which was a file it had never edited).

**What done looks like.** The drop is per **path**, not per `files:` **entry**: a
directory entry expands to the paths under it that the commit would name anyway,
and only those a live foreign claim holds are withheld. Run against this
session, `F7` commits `mod.rs` and `import/` and reports `export/gltf.rs` as
held. D59's protection is unchanged in both directions — nothing a live claim
holds is ever staged, named directly or contained — and the report still names
what was withheld, since that is what makes the smear traceable.
`scripts/task_selftest.sh` gains the case that measured this: a row owning a
directory, a live foreign claim owning one file inside it, and a third file under
the directory that MUST land.

**Must not.** Do not stage anything outside the finishing claim's own column, do
not reach for `-A` / `.` / `-u` or a bare `git commit`, and do not reopen D54's
index races. Do not answer it by *refusing* the commit when every path under a
directory is held: that strands the done marker, which is the failure the helper
exists to prevent (`TOOL-58`'s citations rider makes the same argument). And do
not answer it by narrowing rows' `files:` columns to individual files — a
directory column is how the `crate/src/persist` chain, `crate/src/geometry` and
`crate/src/model` rows are all written, and `lint`'s overlap rule depends on
that containment.

**Urgency.** `F1c` is available now and owns `crate/src/persist` wholesale, with
`F4d` holding one file inside it; `TOOL-56` and `PERF-1` own `crate/src/geometry`
beside several file-level rows. The next directory-owning row that finishes
beside any live claim inside its tree loses its source the same way. Separately
and by hand: `F7`'s uncommitted source needs committing by someone who can still
tell it apart from their own work.

**While you are in the file** (measured by this same session, minutes earlier):
`done`'s neighbour-attribution reads the blamed files, and a *test* file is in
nobody's live claim even when the failure is entirely a neighbour's.
`F4a`'s first `done` failed `crate/tests/registry_reachability.rs` because `F5b`,
live in `crate/src/wasm_api.rs`, had just added the `exportDxf` export and had
not yet written its chrome caller — the gate working exactly as designed. But
the file the panic names is owned by `TOOL-50` (done), so
`scripts/task.sh#foreign_breakage` returns nothing, `done` exits **1** rather
than 4, and the documented recovery — `done --wait`, which loops only while
`foreign` is non-empty — returns immediately. What is left in front of the agent
is `--force`, whose marker means an overridden red gate forever. The fix is not
to trust test paths: it is that a leg failing only in a file NO live claim holds
should say so distinctly from "your own work is red", and should offer the wait
rather than the override. `scripts/task_selftest.sh` can build the case from the
existing fixtures — a red leg naming a file outside every live claim's column.

