### F4c — the starter scene is in no document (filed by `F4b`, 2026-08-08) … done 2026-08-09

**Evidence.** `crate-wasm/src/wasm_api/objects.rs#fn add_solid` — the shared body of
`addBox`, `addExtrusion` and `addPrism`, and therefore of
`crate-wasm/src/wasm_api/objects.rs#pub fn seed` — pushes a `DocumentSolid` with
`held: Held::ByCaller` and mints **no** `Element`. Everything that reads the
*document* therefore cannot see the starter scene, and three consequences are
already measurable on a freshly booted tab:

1. **Every export is empty.** `persist::export`'s walk is over
   `document.elements()`, so `F4b`'s three buttons write an 84-byte STL and a
   node-less `.glb` while the panel lists three objects.
2. **A save does not round-trip it.** The three solids are in the topology and
   in the `TOPO` chunk, but nothing references them, so reopening the file runs
   `crate-wasm/src/wasm_api/app.rs#fn adopt_document_solids` over an empty element arena
   and draws nothing.
3. **The undo ring is rebased away** at every `add_*` call
   (`crate-wasm/src/wasm_api/commands.rs#fn rebase_history`), which exists *because* these
   solids are held outside the document.

Deliberate when it was written — `crate-wasm/src/wasm_api/objects.rs#fn clear_objects` says
the element-minting row had not landed yet — and stale now that it has: `3.7`
and `crate/src/command/tools/mint.rs#fn mint_extrusion` make a drawn object an
Authored `Element`, and the `add_*` boundary is the one path that still does
not.

**What done looks like.** The `add_*` boundary mints an `Element` the way a tool
does, so `Held::ByCaller` has no producers left and can go with it. Observable:
a booted tab exports three objects, and a save then load puts the starter scene
back. `rebase_history`'s two callers should be re-examined in the same breath —
if `add_*` becomes an ordinary document mutation, the ring's floor no longer
predates anything it holds, and the whole method may be deletable (check
`clearObjects` separately; that one is `2.3`'s `Delete`).

**Must not.** Do not change `persist::export`'s predicate to chase the drawn
list instead — "what is exported" is answered once, in
`crate/src/persist/export/mod.rs`, and pointing it at a render-side `Vec` would
put a second definition of "what is in this document" in the tree, which is the
defect and not the fix. Do not touch `crate/src/persist`. Do not fold in
`clearObjects`' undo semantics.

**Ordering.** The dep on `4.1` is a **file lock, not a design one** — both own
`crate/src/wasm_api.rs` and the lint rule wants every sharing pair ordered.
Nothing about this row needs the gumball, so if the user wants it first, reverse
that edge rather than working around it. `SETUP-3` gained the matching edge for
the same reason.

**D12 room.** The class the boundary mints is the open question, not this row's
to settle beyond a default: `mint.rs` picks by tool and the `add_*` names carry
no class at all. Take `ElementClass::Wall`/`Slab` as `runner.rs` already does
for the equivalent shapes, and leave the class as a parameter so a caller that
knows better can say so — adding an argument is backwards-compatible, changing
what an unqualified `addBox` means is not.

**Done note (2026-08-09, `substorm`).** Shipped by routing `add_solid` through
`crate/src/command/tools/mint.rs#fn mint_extrusion` — the tools' own minting
path, so class (D50), level and D49 placement are answered once. `Held` is
deleted; `DocumentSolid` carries an `ElementId` and the adoption scan is the
one producer of entries. The boundary takes a `History::push` (the primitive
that API documents for panel-committed changes) instead of rebasing, so the
measured undo-destruction is gone; `newDocument` re-founds the ring after
seeding so a fresh document still opens with nothing to undo. `ElementOptions`
is `add_solid`'s parameter — the D12 room the brief asked for. `rebase_history`
survives with one caller, `clearObjects`, whose undo semantics stay `2.5`/
`Delete`'s to decide.

