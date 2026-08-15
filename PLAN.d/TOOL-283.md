### TOOL-283 -- Parametric Box Name= adoption + IFC layer policy plumbing: adopt the twin's Name= on the derived element (boxes.rs:193-200 drops it -- a typed Name= Parametric=Yes mints a nameless box and regen can never re-derive one); expose the IFC layer policy in the chrome options dialog (state.svelte.ts passes a constant, the TOOL-210 seam); wire a layers flag through crate-service convert and the check example (both pass LayerPolicy::default()); assert IFC layer parity in TOOL-228's consumer smoke fixture; consider a registry-wide sweep test pinning every ElementOptions::declare consumer (TOOL-227 updated four per-tool spec lists by hand)

Filed by borealis.20260815-205204-c8a on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Four seams TOOL-227 had to leave, each measured in this
session's diff:

1. **The parametric twin's `Name=` is dropped.** `commit_parametric` in
   `crate/src/command/tools/boxes.rs`: the authored twin mints with the
   forwarded `Name=` on the *twin* element, then `remove_element(twin)`
   deletes it — the derived element the user keeps is minted by
   `add_derived_element` with no name. A typed
   `Box ... Name=W1 Parametric=Yes` produces a **nameless** box, and
   `regen::rebuild` can never re-derive one (the recipe holds no name). The
   twin's `placement` is adopted the same way and survives; the name is the
   one field the adoption step forgets.
2. **The chrome passes the IFC layer policy as a constant.**
   `state.svelte.ts` (`aurora.exportIfc(LayerPolicy.PerLevel)`) — the exact
   configuration `F5b` put DXF in until TOOL-210's dialog replaced the
   constants. The core takes the policy as an argument precisely so a dialog
   replaces the constant and nothing across the boundary changes.
3. **crate-service and the check example pass `LayerPolicy::default()`** —
   `convert.rs`'s IFC arm and `crate/examples/check.rs`'s. A CLI/service
   caller that wants per-class grouping has no flag to ask for it.
4. **Four per-tool spec lists were updated by hand** when `Name=` joined
   `ElementOptions::declare` (boxes/extrude_crv/opening/wall tests). TOOL-227
   added a sweep over the five minting specs in `mint.rs`'s tests, but a
   registry-wide assertion (every `ElementOptions::declare` consumer declares
   exactly the shared three) belongs with the reachability gate's shape.

**What done looks like.** (a) The derived element adopts the twin's name in
`commit_parametric` (one `set_name` beside the existing
`set_placement`/`set_derived_solid` adoption), and a test mints
`Name=W1 Parametric=Yes` and finds `W1` on the *derived* element after a
rebuild; (b) the export dialog offers the IFC layer policy exactly the way
TOOL-210's DXF dialog offers DXF's, with the constant gone from the `write:`
closure; (c) crate-service and the check example take a layers flag (default
unchanged); (d) TOOL-228's smoke fixture asserts the committed document's
IFC layer assignments match its DXF layers.

**What it must not do.** Do NOT put the name in the regen recipe: the recipe
is geometry, and a name is document data — the adoption in (a) is the whole
fix, not a recipe field. Do NOT widen `ElementOptions::forward` to carry
`Level=`: TOOL-227's contract leaves the level to each tool on purpose
(`boxes.rs`'s comment at the twin mint names why: the twin's placement is
the derived element's to keep). No new export format, no second policy enum.

**The extension it leaves room for (D12).** The dialog work in (b) is the
seam every future IFC option (a PredefinedType vocabulary, an IFC2x3
fallback when a consumer is named — the ifc.rs:84-87 precedent) plugs into:
one options interface per format, constants migrating as dialogs arrive,
which is F5b's argument written down where the argument list was added.
