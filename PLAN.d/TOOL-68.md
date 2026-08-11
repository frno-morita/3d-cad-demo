### TOOL-68 — drop the dep edges that only one shared file ever justified (filed by `TOOL-64`, 2026-08-11) — done 2026-08-11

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

#### What landed (done 2026-08-11 by `substorm.20260811-083143-ed6`)

**Measured: available rows 1 -> 2** (`next` listed only this row before; it
lists `0.7d` and `4.7` after, with this row done). Eight `deps:` columns
changed, 19 briefs carry a `Dep audit 2026-08-11` line — keeps as well as
drops, so the next pass reads a verdict per pair rather than an absence —
and `lint` ends `0 finding(s)`.

**Eleven live-row edges dropped**, each because the two rows share no file since
`TOOL-64` and no brief claims a semantic order — three of them said so in
their own text already (`4.7`'s "nothing here reads import state", `2.8`'s
"Contention order only", `1.10`'s "contention ordering on `wasm_api.rs`, not
semantics"): `4.7` -> `F6b`, `4.7` -> `F7a`, `0.7d` -> `F6b`, `0.7d` -> `4.7`,
`1.9` -> `0.7d`, `2.9` -> `F6b`, `2.9` -> `0.7d`, `4.5` -> `2.10`,
`2.8` -> `4.5`, `2.8` -> `4.6`, `1.10` -> `PERF-1`.

**Six edges added, none of them new work** — each states an overlap the
dropped chain was carrying transitively, in the direction the chain already
ran: `1.9` -> `F7a` and `2.8` -> `1.9` (`src/lib/aurora/state.svelte.ts`),
`4.5` -> `4.7` (`crate-wasm/src/wasm_api/gumball.rs`), `4.5` -> `0.7d`
(`src/lib/components/Viewport.svelte`), `2.12` -> `4.6`
(`crate-wasm/src/wasm_api/commands.rs`), `1.10` -> `TOOL-56` (`pointer.rs` inside
the directory `TOOL-56` owns), plus `TOOL-64` (done) on `4.7` and `0.7d`,
which is what keeps two now-rootless rows ordered against the split that
created their files.

**The method, for the re-run this row's D12 note promises.** Reachability and
every overlapping pair were computed from `.aurora/tasks.d` directly, and each
candidate edge was tested by deleting it and re-checking whether ANY
overlapping pair lost its ordering — so "this edge is load-bearing" is a
measurement, not a reading. Three edges survive that way rather than
semantically (`2.10` -> `2.9`, `3.11` -> `2.9`, `4.6` -> `4.5`) and are kept
on their semantic grounds anyway, which their briefs already stated.

**What the board looks like now.** Two independent fronts instead of one
15-deep chain: the camera/gumball front (`0.7d`, `4.7` -> `4.5` -> `4.6`) and
the state.svelte.ts front (`1.8` -> `F6b` -> `F7a` -> `1.9` -> `2.9`/`2.8`,
then the panel tranche), converging at `2.12` -> `TOOL-56` -> `PERF-1`. The
residual serialization is NOT `wasm_api` any more: it is
`src/lib/aurora/state.svelte.ts`, owned by eight live rows
(`1.8`, `F6b`, `F7a`, `1.9`, `2.8`, `2.11`, `2.13`, `2.12`), which a chrome
split like `TOOL-64`'s would break the same way — `IDEA-193`.
