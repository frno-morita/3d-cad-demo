### TOOL-161 -- Wire the terrain import into the chrome: a File menu Import Terrain item that openForImport's a .asc, hands the bytes to importTerrainBytes and submits the ImportTerrain command; route dropped .asc files in AppShell to the same door, and surface the TerrainSummary in the file notice -- F9d landed the exports dark ... done 2026-08-15

Filed by zodiacal.20260814-055626-f22 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** `F9d` landed the whole wasm seam — `importTerrainBytes`
(byte delivery + header readout), `importDem` (one-call import at defaults),
the `ImportTerrain` command (window/datum/base/fill/stride prompts) and the
`TerrainSummary` record — with `KNOWN_DARK` entries in
`crate/tests/registry_reachability.rs` naming this row as the one that wires
the chrome. Nothing under `src/` calls either export yet, so the only route
to a terrain today is typing `ImportTerrain` with no bytes held, which
refuses. `src/lib/aurora/state.svelte.ts#importDocument` is the DXF precedent
to mirror, and `src/lib/components/AppShell.svelte#isDrawingImport` is the
extension router a `.asc` arm joins.

**What done looks like.** From the app: File menu → Import Terrain opens F8's
`openForImport` picker filtered to `.asc`; the picked bytes go to
`importTerrainBytes` (a `false` return shows the parser's sentence as the
file notice), then the chrome submits `ImportTerrain` through the ordinary
command line, so the user answers the window prompt exactly as if they had
typed the command. A `.asc` dropped on the window routes the same way — the
AppShell extension check gains an arm beside `.dxf`. After a completed
import, `importDem`-style callers are NOT needed for the menu path, but the
`TerrainSummary` the command path cannot show (it reports by sentence) is
surfaced where the chrome can use it: the file notice or equivalent, so the
datum decision is visible without re-reading the console. `pnpm typecheck`
green (offline install + `build:wasm:dev` first, per AGENTS.md), and the two
`KNOWN_DARK` entries come out of `registry_reachability.rs` in the same
change.

**What it must not do.** Do not re-implement the import in TypeScript — the
parse, the datum rule, the origin policy and the solid are all Rust-side
already, and the chrome's whole job here is picking bytes and submitting a
command. Do not edit `wasm_api/objects.rs` or `commands.rs` to change the
seam's shape (TOOL-155/TOOL-156 own the neighbouring rows this is sequenced
after; the seam F9d landed is the contract). No network fetch: bytes come
from the user's disk.

**The extension it leaves room for (D12).** A live-service fetch
(Lantmäteriet API) later feeds the same `importTerrainBytes` door — the
brief F9d landed against names it, and the API takes bytes either way, so
nothing here changes when it arrives.
