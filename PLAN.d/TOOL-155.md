### TOOL-155 -- Parametric Box: Box gains Parametric= (default No, the Authored path bit-identical) minting through Document::add_derived_element, and a derived element selected in the ObjectPanel shows its recipe parameters as editable numbers, one edit running replace_recipe as one undo record -- the keystroke half of Phase 7 PLAN.md leaves unfiled ... done 2026-08-15

Filed by polaris.20260813-234030-0aa on 2026-08-13 via `task.sh file` (TOOL-98),
from a user-ordered Innovation evaluation whose full report sits in this
session's transcript. The user accepted this proposal verbatim; the evaluation
ranked it first of four by leverage against cost.

**The evidence.** Phase 7's head shipped and is completely unreachable:
`7.0` (`Recipe` on `Provenance::Derived`, regen replaying `extrude` under the
same `ElementId`), `7.1` (`Document::add_derived_element`, document.rs:1133),
`7.3` (`Document::replace_recipe`, document.rs:1381 — total-refusal, restores
the old recipe byte-for-byte) are all done, and PLAN.md:2017-2021 states the
keystroke half "stays unfiled on purpose" for one reason only: it would own
`command/tools/mod.rs` and `wasm_api/commands.rs`, then held by `5.1`/`6.0a`/
`F7b`. All three are done — the blocking reason is spent, and a reader
trusting PLAN.md's account believes the row is still blocked (this filing is
the fix). Today the app's only answer to "the box is 200 mm too short" is
delete and re-draw; `2.8` already proved the panel's edit-in-place precedent
(element rename from the ObjectPanel). This is the Revit wedge with exact
geometry — edit the number, the solid rebuilds, the names hold — and the
moment `PersistentName` stops being overhead and becomes the product. A regen
is one extrude, measured at ~4 µs for a 4-corner prism in baseline.tsv.

**What done looks like.** (a) `Box` gains a `Parametric=` option (default
`No`; the Authored minting path is bit-identical to today — same arenas, same
undo shape); with `Yes` the tool mints through `Document::add_derived_element`
with the box's `Recipe` (profile + sweep + class) instead of the Authored
route. (b) Selecting a derived element shows its recipe's parameters (profile
dims, sweep) in the ObjectPanel as editable numbers; committing an edit runs
`Document::replace_recipe` as exactly one undo record, and the drawn solid
rebuilds under the same `ElementId`. (c) The wasm surface grows a
`recipeOf`/`setRecipeParam`-shaped pair in `wasm_api/objects.rs`; the panel
fields live in `ObjectPanel.svelte` beside `2.8`'s rename. Tests in the repo's
style: edit the sweep, the `ElementId` holds and the `FeatureId` names still
resolve through `NameIndex`; a refusal (degenerate profile, failed regen)
restores the old recipe byte-for-byte — `7.3`'s own guarantee, asserted from
the panel path; an authored element asked for its recipe reports `NotDerived`,
not a panic. `pnpm typecheck` passes (the row owns the svelte side — run
`pnpm install --offline --frozen-lockfile` and `pnpm build:wasm:dev` first,
per AGENTS.md).

**What it must not do.** The parameter-edit surface must be shaped
per-*parameter* — a form over the recipe's named fields — never a free-text
re-mint: every later recipe variant (`Recipe::revolution`, IDEA-219) edits the
same shape, and a free-text form is the rewrite D12 forbids. It must not
touch the multi-feature dependency graph (feature B consuming feature A's
face) — PLAN.md:1981-1983 defers that until the single-feature loop is
proven, and landing this row IS the proof, nothing more. It must not widen
`Recipe`'s codec arm (`7.2`'s reserved-field round-trip already covers it) or
reopen provenance policy (TOOL-136). And default-No is load-bearing: no
existing test, save file or user habit may observe a difference without
`Parametric=Yes`.

**The extension it leaves room for (D12).** Named on the roadmap: the
multi-feature dependency graph (PLAN.md:1981-1983, "where topological naming
actually bleeds"), which waits for exactly this single-feature loop to be
proven. The per-parameter edit surface is the room: a second recipe variant
adds a form, not a redesign — additive, as D12 requires. Build the loop for
one element; the graph arrives as its own phase.
