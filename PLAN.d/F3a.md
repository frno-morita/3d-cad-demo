### F3a — autosave stops clearing the dirty flag (promotes `IDEA-168`, user-ordered 2026-08-09) — done 2026-08-09

**Evidence.** `crate-wasm/src/wasm_api/document.rs#fn save` is the boundary's only encoder
and unconditionally calls `crate-wasm/src/wasm_api/document.rs#fn mark_saved`; `F3`'s
autosave (`src/lib/aurora/state.svelte.ts`, `autosaveNow`) uses it, and its
own comment records the trade — "an autosave is a save … this row may not
change Rust". So the FileMenu dot and the `beforeunload` guard now mean "not
yet in any durable copy" rather than "differs from your file": a user who
opened `tower.aurora`, edited, and sees no dirty dot can close believing the
on-disk file is current when only OPFS is. Data-loss-shaped, on exactly the
file-based seat architects live in.

**What done looks like.** The boundary gains a read-only encode — same bytes,
no `mark_saved`, no head mutation (the revision bump is `save`'s; an autosave
that bumped `revision` would fork lineage semantics) — and `autosaveNow` calls
it. `isModified` then answers "differs from the last *explicit* save/load",
the dot reappears after an autosave-only session, and `beforeunload` warns
again. The `AutosaveScheduler`'s stand-down rules in
`src/lib/aurora/persistence.ts` are re-read against the new meaning of clean
(a document continuously dirty across autosaves must not re-arm the ceiling
forever — that is why the scheduler file is in this row's list).

**Must not.** Do not make autosave a second header-writing save path; do not
touch `crate/src/persist` (encode is already pure — the change is which
boundary caller marks saved); do not change recovery's "autosave newer than
explicit save" rule, which this row makes *more* often true, not differently
true.

**D12 room.** None claimed beyond `IDEA-168`'s own: a later "snapshot to
service" caller wants exactly this read-only encode, and it arrives as a new
caller of the same export.

**Shipped as `snapshotDocument(now_ms)`**, beside `saveDocument` and named for
what it produces rather than for autosave, which is the D12 room above taken
literally: the service snapshot arrives as a second caller. `App::save` and
`App::snapshot_bytes` now share `crate-wasm/src/wasm_api/document.rs#fn encode_as`, which
holds the nil-identity refusal and the one `encode` call, so the two cannot
drift into writing different files. The snapshot's bytes still carry a fresh
`modified` stamp and `next_feature` (`decode` refuses a counter that is not
past every feature id in the file), and deliberately **not** a bumped
`revision`: two byte strings under one revision number is the lineage fork the
brief rules out.

**The chrome needed a second flag, and that is the cost worth recording.**
`modified` was doing two jobs under `F3`: the dirty dot *and* P8's skip-write
("do not encode what is already in the store"). Once an autosave stops marking
saved it can only do the first, so `src/lib/aurora/state.svelte.ts` tracks
`#dirtySinceAutosave` beside it — raised in `#afterModelChange` and nowhere
else, so no mutation path has to remember it, and lowered only by an encode.
Not a second dirty bit (§5's ban): it answers a different question, and it is
derived from the core's `isModified()` rather than from a guess about which
calls mutate. Its one imprecision is stated in the file — an edit undone back
to the autosaved state costs one duplicate revision, never a wrong answer.

**`AutosaveScheduler.noteClean` became `noteSettled`** (`src/lib/aurora/
persistence.ts`), because "clean" and "nothing left to encode" stopped being
the same question the moment an autosave left the document dirty. The
re-arm-forever hazard the brief names is closed by construction rather than by
a rule: the timers are armed by *changes* only — `#afterModelChange`, and
`#whileBusy`'s re-arm, which now asks `#dirtySinceAutosave` rather than
`modified` — so a document nobody is editing encodes once and stops, and a
failed store write is retried by the next trigger rather than by a timer that
schedules itself.

**Left for another row.** `src/lib/components/AppShell.svelte#onbeforeunload`
is correct (it warns on `modified || autosavePending`) but its comment still
explains itself with "Since `F3` an autosave is a save" — a file this row does
not own; filed as `IDEA-176`. Recovering an autosave still opens *clean*,
because `loadDocument` marks saved for every adopt: the user's file is behind
the restored work with no dot to say so. That is the same family as this row
and needs a boundary call this row's brief does not authorise — filed as
`IDEA-177`.

