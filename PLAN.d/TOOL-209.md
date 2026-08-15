### TOOL-209 -- Surface Document::sections() in the chrome: a boundary getter and a listing (ObjectPanel section beside Levels, or the CPlane dropdown's stored-frame row annotated) -- a stored section is visible nowhere until DXF export (the command's own success message says so, `crate-wasm/src/wasm_api/commands.rs#Document::add_section`) (eval panel 2026-08-14, usability T2) ... done 2026-08-15

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate-wasm/src/wasm_api/commands.rs` — the `Section`
command's own success message says a stored section "is visible nowhere else
until" DXF export. `Document::sections()` exists
(`crate/src/model/document.rs#fn sections`) but no boundary getter exposes
it; ObjectPanel shows Levels but nothing else document-scoped. The feature
is invisible twice: undiscoverable (TOOL-205 fixes that) and uninspectable
after use (this row).
**The evidence.** `crate-wasm/src/wasm_api/commands.rs` — the
`Section` command's own success message says a stored section "is visible
nowhere else until" DXF export. `Document::sections()` exists
(`crate/src/model/document.rs#fn sections`) but no boundary getter exposes it;
ObjectPanel shows Levels but nothing else document-scoped. The feature is
invisible twice: undiscoverable (TOOL-205 fixes that) and uninspectable after
use (this row).

**What done looks like.** A stored section appears in the chrome without
exporting: a boundary getter over `Document::sections()` and a listing in
ObjectPanel (beside Levels) or the CPlane dropdown's stored-frame row
annotated. Adding `Section Name=A` updates the listing on the next frame.

**What it must not do.** Read-only listing — no rename, no delete, no
per-section viewport clip (a live clip is a named Phase 5 extension, not this
row). The getter crosses the boundary once per document change, never per
frame (invariant 6). Keep clear of TOOL-155/161/171's chrome regions (deps
order it behind them).

**The extension it leaves room for (D12).** The listing row is the seam a
future "zoom to section frame" or live-clip toggle hangs off; returning
name+frame (not a display string) leaves room for both.
