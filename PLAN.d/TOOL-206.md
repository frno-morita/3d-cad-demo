### TOOL-206 -- Persist Document::sections in .aurora (F1b precedent, schema v4 always-present block): preserve Vec insertion order and permit duplicate names (`crate/src/model/document.rs#fn sections` -- do NOT lift stored_frames' BTreeMap/duplicate-refusal rule, `crate/src/persist/doc.rs#fn put_stored_frames`); sections are an export input (`crate-wasm/src/wasm_api/export.rs#fn export_dxf`) so today a deliverable regresses silently between sessions (eval panel 2026-08-14, P3 amended)

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/model/document.rs#fn from_parts` hard-codes
`sections: Vec::new()` ("Not persisted yet"). Sections are an export input:
`crate-wasm/src/wasm_api/export.rs#fn export_dxf` reads
**The evidence.** `crate/src/model/document.rs#fn from_parts`
hard-codes `sections: Vec::new()` ("Not persisted yet"). Sections are an
export input: `crate-wasm/src/wasm_api/export.rs` reads
`snapshot.document.sections()`, so a user stores `Section A`, exports a DXF
with the cut on its own layer, saves, reloads, exports again — and the second
drawing silently lacks the layer. A deliverable regressing between sessions
with no word is the F1b/`3.5` defect class.

**What done looks like.** Save/reload round-trips `Document::sections` through
the .aurora codec; `export_dxf` after reload emits the same section layers as
before save. Encoding: schema v4, an always-present-at-v4 sections block (the
curve_owners precedent, `crate/src/persist/doc.rs#fn put_curve_owners` — not
an absent-when-empty tail), Vec insertion order preserved, duplicate names
encoded verbatim.

**What it must not do.** Do NOT lift stored_frames' BTreeMap/duplicate-refusal
rule (`crate/src/persist/doc.rs#fn put_stored_frames`): sections are a Vec
precisely because two may share a name and the order is the export's
(`crate/src/model/document.rs#fn sections`). No arena machinery — a section
is `(String, CPlane)`, no handles, so `put_arena`/`take_arena` are not in
play. Undo is unaffected: sections already ride the `Snapshot` and
`PartialEq` (both beside `crate/src/model/document.rs#fn sections`).
an absent-when-empty
tail), Vec insertion order preserved, duplicate names encoded verbatim.

**What it must not do.** Do NOT lift stored_frames' BTreeMap/duplicate-refusal
rule (`crate/src/persist/doc.rs#fn put_stored_frames`): sections are a Vec
precisely because two
may share a name and the order is the export's
(`crate/src/model/document.rs#fn sections`). No arena machinery — a section is
`(String, CPlane)`, no handles, so `put_arena`/`take_arena` are not in play.
Undo is unaffected: sections already ride the `Snapshot` and the document's
`PartialEq` (both in `crate/src/model/document.rs`).

**The extension it leaves room for (D12).** TOOL-211 pins the round-trip
semantics in a test; a live viewport clip and per-section export options are
the named Phase 5/6 extensions and need no codec change — the block is
reserved-position, so later fields extend within v4's posture.
