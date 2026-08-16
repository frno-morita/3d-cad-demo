### TOOL-343 -- Import DXF from the app: File-menu entry + drag-drop routing the F7 parser through History::push

Filed by saros.20260816-120114-5a1 on 2026-08-16 via `task.sh file` (TOOL-98),
executing the 2026-08-16 board-refinement synthesis's product-seat row --
its answer to "which D8 roadmap gap gets filed this week": the only one
worth filing is the hook that makes IFC importable later, and it is not
the IFC importer itself. Deps are the overlap leg's honest ordering:
TOOL-289 (commands.rs registry constructor), TOOL-318 (objects.rs import
seam), TOOL-330/331 (state.svelte.ts) -- all four touch this row's
boundary files, so this lands behind them rather than racing them.

**The evidence.** `crate/src/persist/import/mod.rs` module docs: "Nothing
here is wired to anything: no boundary, no drag-drop" -- the F7 ASCII DXF
parser (`import_dxf`, the trace-the-survey workflow's parser half) exists,
is tested, and is unreachable from the running app. PLAN.md's roadmap
records the importer as *done* and names the app hook "a separate filing"
that was never made. The DEM importer shows the whole shape of the route:
`crate-wasm/src/wasm_api/objects.rs#fn import_dem` (the `importDem`
export) is a one-call door with defaults, `App::import_terrain` is its
free-standing core, and the FileMenu/drag-drop chrome hands it bytes. Aurora's category
difference (PLAN.md's drafting-tier prose) is "an imported model you can
snap to, cut, and export exactly" -- the survey-DXF import is the
cheapest importer on which to prove the seam, and IFC-in's precondition
lands with it.

**What done looks like.** A user drops a `.dxf` on the canvas (or picks
it from FileMenu): the bytes route through a `importDxf` wasm export to
`import_dxf`, the parsed `DxfDrawing` becomes document curves through
`History::push` (one undo record, the shape `importDem` establishes), the
unit the file declares is respected or refused loudly (the parser's
`DxfUnit` handling, no silent metre assumption), and the command-line
`ImportTerrain`-style flow is NOT the route (this is the no-prompt door:
defaults, one call). Host tests cover the routing decisions the boundary
makes (unit, refused entity classes, empty drawing); the parser's own
tests are F7's and unchanged. The FileMenu entry sits beside the terrain
import; drag-drop sniffs `.dxf` by extension.

**What it must not do.** Do not extend the parser -- refused entity
classes stay refused (F7's scope; a parser gap is a new row, not a ride-
along). Do not wire the IFC importer (PERSISTENCE.md's direction; its
row comes after this seam is proven). f64 through the kernel, f32 only
at the GPU (invariant 2); imported geometry enters the document, not the
render path directly. One undo record per import -- never a per-entity
history flood.

**The extension it leaves room for (D12).** The `importDxf` export's
shape (bytes in, summary out, defaults filled) is the template the IFC
import hook copies -- the named extension is IFC-in, and this row's
boundary seam (sniff-by-extension, one-call door, History::push
adoption) is what it reuses.
