### TOOL-455 -- SetProperty command + ObjectPanel pset editor (creates crate/src/command/tools/properties.rs): the reserved sibling call at wasm_api/objects.rs -- typed values text/bool/length; today NO command sets a property set so real exports carry zero psets and answer no BEP compliance check

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

`crate/src/model/property.rs` has shipped a complete typed
`PropertyValue`/`PropertySet` model since `0.6` (seven variants, dimensioned
quantities, BTreeMap ordering for snapshot determinism), and
`crate/src/model/element.rs#fn property_sets` exposes `property_sets()` /
`add_property_set()` / `property_set_mut()`. The **writers** exist at the
model layer — `regen.rs`, `persist/tests.rs`, and the IFC exporter's own
tests attach sets — but nothing in the *application* does: no command, no
boundary call, no panel edit. The consequence is measured in the exports:
`persist/export/ifc.rs` transcribes `element.property_sets()` per element,
so every real IFC drop ships **zero psets**, and a BEP compliance check
(which reads exactly `Pset_*Common` columns) has nothing to read.
`crate-wasm/src/wasm_api/objects.rs#fn set_object_name` (its "Room this
leaves" D12 note) reserves the shape for this row: *address an element by its
object handle, then set one document fact* — "a `PropertySet` edit arrives as
a **sibling call**, not as a second addressing scheme."

Two seams are fixed by surroundings, not chosen here. (1) **The command is a
tool**, not a performed command: `command/tools/mod.rs` states the runner
takes exactly one undo record per completed command, and the `Levels`
edit-verbs precedent (`command/tools/level.rs`, TOOL-217) shows the
options-driven edit shape — `Name=` resolves the target by prefix (the same
`match_prefix` rule `Level=` uses), one commit, no mid-state. (2) **The
registration seat is not this row's file.** `command_registry()` lives in
`crate-wasm/src/wasm_api/commands.rs`, which TOOL-418 owns (available, wave
5); the overlap lint requires a dep path between any two rows sharing a
file. This row therefore registers `SetProperty` in `command_registry()` and
takes an explicit dep on TOOL-418 in its row — recorded in "What it must not
do" below.

**What done looks like.** The observable condition, not a vibe.

- A typed `SetProperty Name=<element> Set=<pset> Key=<prop> Text=<s>` (and
  `Bool=<bool>` / `Length=<len>`) command exists, registered in
  `command_registry()`, that attaches (creating if absent) a named
  `PropertySet` on the resolved element and sets one typed value — one undo
  record, refusals naming the missing option or unknown element.
- A boundary read/write pair in `wasm_api/objects.rs`:
  `psetsOf(handle) -> Option<Vec<PropertySetSummary>>` (pull, D1) and
  `setObjectProperty(handle, set, key, value) -> bool` (the reserved sibling
  call), with hand-written TS mirrors pinned by the purity drift gate.
- `ObjectPanel.svelte` lists a selected row's property sets and edits/ adds a
  `Text`/`Boolean`/`Length` property through `setObjectProperty`, re-reading
  via `psetsOf` after each change (the panel's `#afterModelChange` pull).
- `pnpm test:core` covers the tool's value typing (a `Text("3")` never reads
  back as a length — `property.rs`'s own invariant, exercised through the
  command), the prefix resolution refusal, and the one-undo-record rule.
- An IFC export of a document edited this way carries the pset
  (`ifc.rs`'s per-element pset loop now has content to transcribe).

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

- **Owns `crate/src/model/property.rs`, `crate-wasm/src/wasm_api/objects.rs`,
  `src/lib/components/ObjectPanel.svelte`** — plus creates
  `crate/src/command/tools/properties.rs` (a new file is unowned by
  construction) and adds the registration line + one dep to
  `crate-wasm/src/wasm_api/commands.rs` (TOOL-418's file; the dep on
  TOOL-418 orders it, and TOOL-415's `crate/src/lib.rs` is untouched — this
  row does not register a pure module, only a tool).
- **Typed values stay typed.** The command accepts `Text`/`Bool`/`Length`
  and constructs `PropertyValue::text` / `::boolean` / `::length` — never a
  stringly-typed coercion. A `Length` reads back through `as_length` only;
  `property.rs`'s no-coercion invariant is the substance of the row.
- **Length is in metres** (D8): the command parses `Length=` through the
  command line's own `parser::parse` + `Length::metres_in(display_unit)`
  (`level.rs`'s `parse_length` pattern), so `3500` under a millimetre
  document is 3.5 m. Storage is always metres.
- **One undo record** via the runner (`Effect::Model`); the boundary write
  takes its own `History::push` *after* the change (`set_object_name`'s
  primitive-not-a-tool pattern, `F4c`), gated on an actual change so a
  re-affirmation costs no Ctrl+Z.
- **Not** a free-text pset editor, not a `Number`/`Area`/`Volume`/`Count`
  surface (the brief scopes text/bool/length; more variants are additive),
  and not a change to the IFC exporter — it transcribes what the document
  holds and needs no edit.
- **Does not edit `crate/src/lib.rs`** (rule 1 — the worst conflict magnet)
  and adds **no Cargo dependency** (rule 2).

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.

Named, and already on the board: **TOOL-456** seeds standard
`Pset_*Common` sets (`IsExternal`, `FireRating`, `LoadBearing`) with
class-derived defaults "editable via SetProperty", and **TOOL-459** adds a
Door/Window `Mark` auto-number "riding the SetProperty plumbing". The row
leaves room for both by keeping the value surface open — a `Number`/`Area`/
`Count` variant is a new `PropertyValue` constructor call plus one keyword,
additive and backwards-compatible (D12's accepted-form rule) — and by
addressing elements the same `Name=`/handle way every later edit verb will,
never a second addressing scheme. The type/instance system (**TOOL-495**,
types re-homing instance psets) is the further extension the typed-value
foundation is explicitly built for; nothing here pre-builds it.
