### TOOL-138 -- SiteLocation asks the vertical datum: the command builds MapConversion::with_rotation and never calls with_vertical_datum, so no chrome path can declare RH2000 and every F9d import lands in DatumResolution::Undeclared -- add a datum question beside the CRS one (persist/doc.rs codec already round-trips it) ... done 2026-08-13

Filed by kimik3 on 2026-08-13 via `task.sh file` (TOOL-98), from a
user-ordered evaluation pass whose full findings are the session's report.

**The evidence.** `SiteLocation`'s command flow
(`crate-wasm/src/wasm_api/commands.rs#fn place_site_location`) builds
`MapConversion::with_rotation` and never calls `.with_vertical_datum` -- the
only door onto the field (`crate/src/model/georef.rs#pub fn with_vertical_datum`).
The schema-v2 codec round-trips a datum (the `VerticalDatum` leg of
`crate/src/persist/doc.rs`), so storage is ready;
only the asking is missing. Consequence: every F9d import resolves against
`None` and lands in `DatumResolution::Undeclared`
(`crate/src/model/georef.rs#pub fn resolve_vertical_datum`) even for a user
who knows their file is RH2000 -- the
three-branch rule F9c shipped is unreachable from the chrome.

**What done looks like.** The `SiteLocation` command (or its dialog, if the
chrome owns the questions) accepts a vertical-datum answer -- free text like
the CRS question, parsed through `VerticalDatum`'s verbatim-name constructor
(`crate/src/model/georef.rs#pub struct VerticalDatum`) -- and the resulting
`MapConversion` carries it.
`resolve_vertical_datum` then reaches `SameDatum`/`Offset`/`Refused` from a
document set up through the UI. A round-trip test: set datum via the command
path, save, reload, datum intact.

**What it must not do.** Not an alias table and no fuzzy matching --
`VerticalDatum::same_as` is deliberately case/space-insensitive and nothing
more (F9c's recorded choice); do not re-open it here. It does not add
projection math: the horizontal CRS stays the free-text name + similarity it
is today. It does not make the datum mandatory -- `None` remains a valid
answer and keeps today's `Undeclared` behaviour.

**The extension it leaves room for (D12).** The same question-asking seam is
where F9d's import-time datum question lands (the `.asc` case: the format
carries no datum, so the import must ask). Shape the answer-taking so an
import flow can reuse it -- but do not build the import flow here; that is
F9d.
