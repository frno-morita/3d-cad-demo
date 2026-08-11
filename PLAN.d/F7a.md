### F7a — the DXF importer reaches the app (filed by `F7`, 2026-08-09) — done 2026-08-11

**Evidence.** `F7` shipped the parser half and stopped at its own brief's
boundary: `crate/src/persist/import/dxf.rs#pub fn import_dxf` and
`DxfDrawing::footprints` are pure, host-tested, and have no caller outside
tests. PERSISTENCE.md §6.5 names the hook's shape — "`History::push` already
anticipates imports as non-command undo records; importers use it and get
undo for free" — and `F4b`/`F5b` establish how a format reaches the File
menu through `F2`'s `DocumentFiles` seam.

**What done looks like.** File ▸ Import DXF… (picker) and `.dxf` drag-drop
(`AppShell.svelte`'s existing drop path routes by extension) hand bytes to an
`importDxf` boundary call; imported linework lands as document curves — the
existing `DrawnCurve` kinds, chords at `ChordBudget::DEFAULT` where a bulge
or arc has no kind to land in (D17's own posture) — under **one**
`History::push` record so Ctrl+Z removes the whole import atomically. A
refusal (`DxfImportError`) surfaces as command-line error text verbatim; a
non-empty `DxfDrawing::skipped` is reported, not swallowed ("imported 12,
skipped 3 TEXT…"); `declared_unit() == None` is said out loud ("no unit
declared; imported at 1:1").

**Must not.** No changes under `crate/src/persist` — the parser is `F7`'s,
complete, and a defect found in it files its own row. No block expansion, no
loose-segment stitching, no underlay renderer, no solid minting: curves are
the trace layer, and the tools draw on them.

**D12 room.** A caller-supplied unit override (import this file as mm) is
the named extension — `import_dxf` records the declared unit rather than
consuming it, so the override is an additive parameter when the chrome asks
for it. Underlay display later replaces curve-minting for reference-only
imports; the neutral `DxfDrawing` is built for exactly that consumer.

**Dep widened 2026-08-09 (usability evaluation, user-directed):** `PERF-1`
added explicitly. It was transitive through `F6b` until F6b resequenced ahead
of the `wasm_api.rs` chain, and without it this row would race `TOOL-56` and
`PERF-1` on that file. Import stays at the tail deliberately — the same
evaluation ranked IFC reachability (F6b) above import, and nothing here is
blocked on semantics.

**Resequenced 2026-08-10 (second usability evaluation, user-directed),
reversing the tail placement above.** The 2026-08-09 rider itself concedes
nothing here is blocked on semantics, and with `F6b` re-chained the exchange
path was dark in both directions while a whole refactor chain queued ahead of
the read half. Deps are now `F7, F2, F6b`, and the contention ordering runs
the other way: `4.7` — the head of the tail chain — gains the `F7a` dep, so
`4.7 -> 0.7d -> 1.9 -> 2.9 -> …` and everything behind it orders itself after
this row, the exact shape of `F6b`'s own resequencing. The DXF round-trip is
claimable straight after `F6b` lands.

**Dep audit 2026-08-11 (`TOOL-68`).** `F6b` **kept** — shared
`src/lib/components/FileMenu.svelte` and `src/lib/aurora/state.svelte.ts`, and
the rider above sequences the two deliberately. The `4.7` dep that same rider
added is **dropped from `4.7`**: it existed to carry the tail chain over
`wasm_api.rs`, and since `TOOL-64` `4.7` owns only `gumball.rs`. What the
directive was actually protecting — that exchange lands before the rows sharing
this row's files — is now stated directly as `1.9` -> `F7a` over
`state.svelte.ts`, with `2.8`/`2.11`/`2.13`/`2.12` behind `1.9`. The gumball
and camera rows simply stopped being in the queue.

