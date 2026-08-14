### TOOL-206 -- Persist Document::sections in .aurora (F1b precedent, schema v4 always-present block): preserve Vec insertion order and permit duplicate names (document.rs:1142-1150 -- do NOT lift stored_frames' BTreeMap/duplicate-refusal rule, doc.rs:1044-1053); sections are an export input (export.rs:205-207) so today a deliverable regresses silently between sessions (eval panel 2026-08-14, P3 amended)

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/model/document.rs:2119-2123` — `from_parts`
hard-codes `sections: Vec::new()` ("Not persisted yet"). Sections are an
export input: `crate-wasm/src/wasm_api/export.rs:205-207` reads
`snapshot.document.sections()`, so a user stores `Section A`, exports a DXF
with the cut on its own layer, saves, reloads, exports again — and the second
drawing silently lacks the layer. A deliverable regressing between sessions
with no word is the F1b/`3.5` defect class.

**What done looks like.** Save/reload round-trips `Document::sections` through
the .aurora codec; `export_dxf` after reload emits the same section layers as
before save. Encoding: schema v4, an always-present-at-v4 sections block (the
curve_owners precedent, `persist/doc.rs:1074` — not an absent-when-empty
tail), Vec insertion order preserved, duplicate names encoded verbatim.

**What it must not do.** Do NOT lift stored_frames' BTreeMap/duplicate-refusal
rule (`persist/doc.rs:1044-1053`): sections are a Vec precisely because two
may share a name and the order is the export's
(`model/document.rs:1142-1150`). No arena machinery — a section is
`(String, CPlane)`, no handles, so `put_arena`/`take_arena` are not in play.
Undo is unaffected: sections already ride the `Snapshot`
(`document.rs:1140-1141`) and `PartialEq` (`document.rs:758`).

**The extension it leaves room for (D12).** TOOL-211 pins the round-trip
semantics in a test; a live viewport clip and per-section export options are
the named Phase 5/6 extensions and need no codec change — the block is
reserved-position, so later fields extend within v4's posture.
