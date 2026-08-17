### TOOL-413 -- Slide-open Display toolbox: edges/grid/contour/section toggles + intervals as thin chrome over wasm_api view setters -- beginners reach display features without knowing command names (user-ordered)

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered 2026-08-17, in the user's own framing: "for beginners like me
that might not know the commands". The command line stays the power route;
this is the discoverability route.

**The evidence.** Every display feature is currently gated behind knowing a
name: edges are a Toolbar toggle whose meaning is documented at
`crate-wasm/src/wasm_api/view.rs#face-boundary edges. On by default` (the
anchor re-pointed by TOOL-409's session when that row flipped the default),
contours require typing `Contour`
(`crate-wasm/src/wasm_api/commands.rs#The contour command`), the live
section cut requires `Section Name=A`
(`crate-wasm/src/wasm_api/section_view.rs` header). The user did not find
contours or sections at all -- measured this session. TOOL-371 (live claim)
adds a Help button that *documents* commands; this row is the sibling that
*operates* the display ones.

**What done looks like.** A drawer that slides from the viewport's edge
(mounted in `AppShell.svelte`, a new `DisplayPanel.svelte` under
`src/lib/components/` -- the files column owns the directory because the
validator cannot name an uncreated file), holding, at minimum: the edges
toggle (same flag the Toolbar reads), the terrain-contour toggle + interval
field (TOOL-410's setters), and a section control (live-cut on/off backed by
the newest stored section, with "make a cut" deferring to the Section
command -- creation is not this row's scope). Every control is one wasm call
on change, mirrored through `state.svelte.ts` the way ObjectPanel state is
(TOOL-343/374 conventions); no polling, no per-frame JS (invariant 6). The
existing Toolbar edges toggle and the new panel read one flag and cannot
disagree. Keyboard/command equivalents keep working unchanged.

**What it must not do.** No command-execution engine in Svelte -- a control
maps to a dedicated `view.rs` setter, never to synthesizing command-line
text (invariant 6's "thin chrome" is the rule; the Toolbar's tooltip
already warns against pretending to be Rhino display modes,
`src/lib/components/Toolbar.svelte#must not read as one`). No display state whose truth lives client-side:
every toggle reads back from Rust. Do not restructure Toolbar/AppShell
beyond the mount point -- TOOL-371/372/374 own live work in those files,
which is why they are deps. Do not add controls for features that do not
exist yet (SSAO/shadows/sun ship their own rows).

**The extension it leaves room for (D12).** TOOL-411/412 toggles and
TOOL-415's date/time sun controls append into this panel -- so build it as a
list of control descriptors (label, kind, getter/setter pair), not bespoke
markup per row. TOOL-415 names this panel in its own files column; that is
the ordered handoff.
