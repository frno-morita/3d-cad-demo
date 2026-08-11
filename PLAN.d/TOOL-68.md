### TOOL-68 — drop the dep edges that only one shared file ever justified (filed by `TOOL-64`, 2026-08-11)

**The evidence.** `TOOL-64` split `crate/src/wasm_api.rs` into ten per-domain
modules and re-pointed nineteen rows' `files:` columns at the module each
actually edits — `2.10` at `draw.rs`, `4.6` at `commands.rs`, `F6b` at
`export.rs`, `1.9`/`1.10`/`3.12` at `pointer.rs`, and so on. **It changed no
`deps:` column, and that is why the board looks exactly as it did.**
Claimability is computed from `deps`, not from files; the ordering edges exist
because `task.sh lint` requires every pair of rows sharing a file to be ordered
by a dependency path, and for two days that one file put twenty rows in one
~15-deep chain. Splitting the file removed the *requirement* for those edges and
left the edges. `status` still shows one available row behind a queue of
eighteen blocked ones, which is the state `TOOL-64` was ordered to end.

**What done looks like.** For every pair of rows in that chain, the edge is
kept or dropped **on stated grounds, one line each, recorded in the dependent
row's brief**:

* **Kept** when the dependency is semantic — the later row reads something the
  earlier one builds, or a brief says so in writing. Two are already written
  down and must survive: `3.12`'s note that "that dep is semantic, `1.10`'s is
  the `acquire.rs`/`wasm_api.rs` one", and `1.9`'s sequencing after `1.7` "so
  the number shown matches the number typed".
* **Dropped** when the two rows now share no file and no brief claims a
  semantic order. That is the whole product: rows that can run in parallel
  become claimable in parallel.
* `SETUP-3` and `TOOL-56` own the whole `crate/src/wasm_api` directory and
  therefore still overlap everything under it — their edges stay by
  construction, and `lint` will say so if one is dropped.

`./scripts/task.sh lint` ends `0 finding(s)` afterwards, and
`./scripts/task.sh next` lists **more than one** claimable row — the observable
condition. Record the before/after count of available rows in the session log,
because that number is the row's only measurement.

**What it must not do.** No new rows, no re-scoping of anyone's work, no
`files:` edits (`TOOL-64` made those, and a second pass over them would be
re-deciding a finished row). Do not touch `.aurora/pins` — the user's file. Do
not drop an edge to make `next` longer when a brief gives a semantic reason;
a wrongly parallel pair is two agents editing one file, which is the failure
`lint` exists to prevent and costs a whole session to unpick.

**D12 room.** The judgement is per-pair and belongs in the briefs, so the same
pass runs again unchanged after `TOOL-56` (which extracts the pure half) and
`SETUP-3` (which splits the crate) move files again. Nothing here should
hard-code the current partition.
