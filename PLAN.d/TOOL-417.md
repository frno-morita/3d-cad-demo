### TOOL-417 -- Wire TOOL-286's document report into validate: an opt-in Request flag (Request::with_quantities) that makes validate call Report::with_document, so the lineage/georeference/quantities blocks are reachable from the service rather than only from a hand-written driver -- TOOL-286 could not touch validate.rs by its own brief, so the three blocks are null on every response today; the CLI --quantities flag and the pub use of Measure/Quantity/Lineage/Georeference/Quantities belong to the bin/lib.rs-owning row (TOOL-296)

Filed by streamer.20260817-192735-769 on 2026-08-17 via `task.sh file` (TOOL-98)
while finishing TOOL-286, which built the shape this row switches on.

**The evidence.** `crate-service/src/report.rs#fn with_document` fills the three
document blocks TOOL-286 added — `Lineage`, `Georeference`, `Quantities` — and
**nothing in the crate calls it**. `crate-service/src/validate.rs#pub fn validate`
builds the report with
`Report::checked(format, document_summary(&file), input::findings(&file))` and
has the decoded `file` right there, one method call from a complete report; but
TOOL-286's brief says in as many words "do not touch `validate.rs`", so the
blocks are `null` on every response `aurora-service validate` prints today. The
row was verified as shape-complete instead: `report.rs`'s own tests build the
enriched report off the frozen fixture (`crate/src/persist/fixtures/v1.aurora`),
so what is missing is the switch, not the content.

**What done looks like.** `Request` gains an opt-in — `Request::with_quantities()`
beside `with_tolerance`/`with_limit`/`declaring`, defaulting **off** — and
`validate`'s `InputFormat::Aurora` arm calls `.with_document(&file)` when it is
set. A host test asserts both directions on the same bytes: off, the three keys
are `null`; on, `quantities.document` carries the fixture's wall group. Opt-in
and not unconditional because the block grows with the model rather than with
the number of faults: a caller asking "is this file sound?" should not be handed
a takeoff of four thousand elements, and `with_document`'s own doc comment
states that split.

**What it must not do.** No new measurement and no new key — `report.rs` and
`json.rs` are TOOL-296's files, not this row's, and the report shape landed with
TOOL-286. No CLI flag: `bin/aurora-service.rs` and `lib.rs` are owned by
TOOL-295/TOOL-296/TOOL-297, so `--quantities` and the `pub use` that lets an
external driver *name* `Measure`/`Quantity`/`Lineage`/`Georeference`/`Quantities`
ride the row that owns them. Do not change what `validate` reports about a
drawing or a refusal — a DXF has no document content, and a refused body has
nothing to measure. Do not make the flag mean "also convert".

**The extension it leaves room for (D12).** The flag is a *request* option, so
the same switch serves the other consumers of an enriched report without a
second spelling: TOOL-296's `diff` verb and the BCF-report payload both render
TOOL-286's envelope, and both want lineage without necessarily wanting a
per-element takeoff. Naming it `with_quantities` (the expensive half) rather
than `with_content` keeps room for a finer selection later — a lineage-only
option is an added method at `schema` 1, never a changed one.
