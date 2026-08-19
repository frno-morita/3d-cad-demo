### TOOL-449 -- Document parameters slice 1 (creates crate/src/model/params.rs): named typed scalars -- Param add/set/list -- document state inside undo and the codec; recipes reference params by name; v1 params may NOT reference params (cycle-free by construction)

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The Grasshopper-asymmetric wedge (D102, PLAN.md "The long
horizon": text-first agent-writable grammar over recipes) has no document
state to be a grammar *over*. The 2026-08-18 committee's comp-design seat
named the missing seam and TOOL-448's brief records it verbatim: "grammar v1
must be able to spell the RecipeEdit/Param verb family before the freeze, or
version-reserve their spellings via RESERVED_TOKENS" — and TOOL-448 landed
the reservation: `crate/src/command/registry.rs` `RESERVED_TOKENS` holds
`Param` with the reason "reserved for the document-parameter verbs
(TOOL-449)", its doc comment stating this row "claims the token by removing
this line the day the model exists". What did not exist until this row is
the model the verbs would edit: no `Document` field holds a named scalar,
nothing in `crate/src/persist/doc.rs` writes one, and the downstream rows
already filed against exactly this store are blocked on it — TOOL-450 (the
expression field on recipe slots, whose param refs are these names),
TOOL-451 (batch regen, scheduling the bound elements a param edit dirties),
TOOL-482 (datum binding), TOOL-483 (option sets over params: "rides
persist/doc.rs under the PARAM ordering"), TOOL-294 (the wall recipe).

**What done looks like.** The store and its persistence, scoped to the
row's files (amended in-row 2026-08-19, TOOL-305 route, for the schema bump
the layout forced — see the codec bullet and "What it must not do"):

- A `ParamValue` — the typed scalar: `Length(f64)` (metres, finite),
  `Angle(f64)` (radians, finite), `Number(f64)` (dimensionless, finite),
  `Boolean(bool)`, `Text(String)` — constructed like `PropertyValue`'s
  (`None` unless finite), Display-ed in the document's display unit for
  lengths. The non-geometric kinds are present because a parametric
  document's toggles and labels are document state too; binding them is
  TOOL-450's, not this row's.
- A document-owned store (`params: BTreeMap<String, ParamValue>` on
  `Document`): `params()` (iterates ascending name order), `param(name)`,
  `add_param(name, value) -> Result<(), ParamError>` (`Duplicate` refuses a
  name already held, `InvalidValue` a non-finite scalar — a NaN param would
  make `Document::eq` answer false to itself, the contour-settings refusal
  TOOL-263 set the precedent for), `set_param(name, value) ->
  Result<(), ParamError>` (`Unknown` refuses a name not held, same
  `InvalidValue`), all mutations bumping `document_revision`, the map
  compared by `Document::eq`, and a `ParamError` (`Duplicate`/`Unknown`/
  `InvalidValue`) with the house Display. v1's cycle-freeness is **by
  construction**: a value is a literal scalar, not an expression, so no
  param can name another — there is no cycle check because there is nothing
  to check.
- The codec, `doc.rs`: a `params` block riding **v6**, written between the
  sections and the stored-frames tail — `count | { name | tag | value }`,
  names in strictly ascending order (the `BTreeMap`'s own iteration, the
  stored frames' determinism argument), tags written out beside the table
  (`unit_tag`'s precedent: the tag table is the thing that must not move).
  **A schema bump to 6**, user-ordered 2026-08-19: the v5 reserved-field
  answer was tried first and measured impossible — the stored-frames tail
  is itself an optional count-prefixed block, and a v5 file holding stored
  frames has them at *exactly* the params position, so two optional tails
  at one position are ambiguous (the precise sentence `head.rs`'s CURRENT
  note carries for v3, v4 and v5). At v6 the block is **always present** —
  a `0` count is the ordinary "no params" spelling, the version itself
  disambiguates — and `fixtures/v6.aurora` landed beside the five that
  stand. A file below v6 decodes the map as empty (the v1 georef datum
  arm's shape); a param saved as v5 is **dropped**, the honest lossiness of
  "save as the old format". A non-ascending or repeated name is refused
  (`take_stored_frames`' exact pair); an unknown tag is refused
  (`take_class`'s bound's shape); a non-finite scalar is refused through
  the model's own constructors (§4.3.3, a file is not a way past a check).
  Decode hands the block back through `Document::add_param` one entry at a
  time — the model's door, not a second copy of its rule (the curve owners'
  precedent). The bump joined `head.rs` (CURRENT + the v6 note), `tests.rs`
  (the v6 fixture pair, and the byte-offset walks that count the tail),
  `dump.rs` (the tail walker's v6 skip), `mod.rs` (the re-export arm) and
  the fixture itself — the in-row amendment recorded on the row.
- Host tests pin: add/set/list, `Duplicate`/`Unknown`/`InvalidValue`
  refusals changing nothing (revision unmoved), undo snapshot restoring
  params (a clone compares equal), the round trip `decode(encode(d)) == d`
  with params held, byte-identity of the no-param document, and the three
  codec refusals (zero count, unsorted/repeat, non-finite).
- The row's brief is filled in (this file); `PLAN.md` ticks the row.

**What it must not do.** The files column is the scope, and three named
non-goals follow from it:

- **No `Param` command.** The verb family (`add`/`set`/`list` as typed
  commands) needs `command/tools/*.rs` and `command/registry.rs` — files
  this row does not own — and TOOL-448's reserved-token note says the claim
  is "removing this line the day the model exists": a follow-up row files
  the tool against the now-existing model (registered at the boundary,
  `SCRIPT_RUNNABLE`, the RecipeEditTool pattern). The reservation stands
  until that row, which is exactly what a reservation is for.
- **No recipe binding.** `Recipe` (`model/element.rs`) is untouched: no
  param reference in a sweep slot, no regen scheduling. That is TOOL-450's
  own row (the expression field, which owns `element.rs`), and TOOL-451
  owns the batch schedule a param edit dirties. This slice ships the state
  those rows reference; a param nothing references is honest slice-1
  content, the same shape as a stored frame before the first consumer.
- **No `model/params.rs` module, no `Part::Param` in `persist/error.rs`.**
  The title's "(creates crate/src/model/params.rs)" names a file the row's
  files column does not; the store lands inside `document.rs` beside the
  relation store it parallels, exported through `mod.rs`'s `pub use
  document::{…}` arm — which `mod.rs`'s own rule covers ("a new public type
  in any module below belongs in that list": the list names the *types*,
  and these join `document`'s arm; the `mod.rs` edit that adds them is the
  one the bump amendment records). `Part::Params` belongs to `error.rs`,
  unowned — the codec reuses `Part::Level` for the block, the nearest
  kindred part (a named document-scoped record), and a dedicated variant
  is a one-line follow-up if wanted. Extraction to `params.rs` is a
  mechanical follow-up the moment a second consumer (TOOL-450's expr)
  makes the module earn its file; doing it now would create a file the row
  does not own.
- **No param-referencing-param.** Not checked for — *unrepresentable*: the
  value type has no reference variant (cycle-free by construction, the
  title's own words). TOOL-450's expression field is where references
  arrive, gated and acyclic there.

**The extension it leaves room for (D12).** Named and on the board, not
speculation: (1) **TOOL-450** — the expression field on recipe slots is the
consumer this store is shaped for; a `ParamValue` is a *literal*, so the
expression slot that accepts `$name` is additive over it, and this row's
"v1 params may NOT reference params" is the recorded floor the expression
grammar's acyclicity check builds on. (2) **TOOL-483** — option sets are
named valuations *over* this store ("rides persist/doc.rs under the PARAM
ordering"): one more block, one more `BTreeMap<String, …>`, no change to
this row's wire layout (additive tail blocks are the format's standing
answer). (3) **TOOL-482** — datum binding (`Height=ToLevel(L2)`) is a
second *kind* of reference, and `ParamValue`'s tag table leaves tag space
for a `Datum` variant without moving a byte. The row leaves room by keeping
the store a dumb literal carrier (no expression machinery to retire later)
and by the codec's tag-table-per-type rule, so every extension is additive
bytes at a schema-gated position — accepting a form later is
backwards-compatible, withdrawing one is not (D12).
