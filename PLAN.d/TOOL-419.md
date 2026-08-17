### TOOL-419 -- Explode v1 (creates command/tools/explode.rs): claim reserved x (D25/TOOL-212) -- Derived->Authored on selected elements via a Document::explode_element door, recipe-held footprint curve released (TOOL-266); fix tools/mod.rs stale 'unreachable today' doc

Filed by zenith.20260817-192517-ffe on 2026-08-17 (user-ordered: the Explode
roadmap arc, filed claimless after TOOL-322 landed). First of four:
TOOL-419 (this row) -> TOOL-420 (curves) -> TOOL-421 (kernel GATE) ->
TOOL-422 (solid->sheets).

**The evidence.** The command does not exist and its absence is a live dead
end. `crate/src/command/registry.rs#const RESERVED_TOKENS` holds exactly one
entry, `("x", "reserved for Explode (D25)")` — reserved since TOOL-212 and
never claimed. `crate/src/model/element.rs#pub fn explode` is the D25
provenance transition (Derived -> Authored, drops the `Recipe`, no inverse,
landed by 0.6b) and every call site in the tree is `#[cfg(test)]`. Meanwhile
TOOL-155's `Box Parametric=Yes` mints through `Document::add_derived_element`
(`crate/src/command/tools/boxes.rs`), so a user can reach three refusals that
all say "explode it first" — `crate/src/command/tools/mod.rs`,
`crate-wasm/src/wasm_api/gumball.rs`, `crate/src/model/element.rs` (the
`explode it first` strings) — with no command behind the words. The doc on the
`DerivedObject` refusal arm still claims the arm is
`crate/src/command/tools/mod.rs#Unreachable today` — falsified by TOOL-155 on
2026-08-15.

**What done looks like.** A new `crate/src/command/tools/explode.rs` performed
command (Delete's selection pattern: acts on the current selection, no
prompts), registered in `crate-wasm/src/wasm_api/commands.rs` under the name
`Explode` WITH alias `x`: the `RESERVED_TOKENS` entry is removed in the same
change — the reservation exists precisely to be claimed by this command. The
runner test asserting `crate/src/command/tools/runner.rs#registry.resolve("x")`
is `Unknown` flips to asserting it resolves to Explode, and the
reachability-gate pin in `crate/tests/registry_reachability.rs` follows.
The mutation goes through a new `Document::explode_element(id)` door in
`crate/src/model/document.rs`: reads the recipe's `ProfileSource` BEFORE
calling `Element::explode`, bumps `document_revision`, and returns what was
released, so the recipe-held footprint curve becomes user linework again —
TOOL-266's promised exit. The claimer verifies the curve un-holding falls out
of the recipe drop (draw.rs's scene_curves derives held-ness from recipes; if
a cache or stamp interferes, STOP and report — draw.rs is not this row's
file). Semantics: every Derived element in the selection explodes, one undo
record (`Effect::Model` once); a selection with nothing derived refuses
("nothing to explode", `Effect::Nothing`); Authored elements are skipped when
at least one Derived is present. The stale `Unreachable today` doc paragraph
is rewritten to name TOOL-155's parametric box as the reachable producer.

**What it must not do.** Do not decompose anything — Derived -> Authored
changes who owns the geometry, not the geometry (the solid, class, level,
placement, properties and voiding relation stay untouched, as
`Element::explode`'s doc states). Do not touch curves (TOOL-420), the kernel
(TOOL-421) or sheet output (TOOL-422). Do not edit `geometry/draw.rs` or
`element.rs` — not this row's files. Deps TOOL-415/TOOL-418 order the shared
`commands.rs` seam behind the in-flight viewport chain and TOOL-360 orders
`registry_reachability.rs`; the ordering is the lint's, not a design
statement. TOOL-297 was amended (deps += this row) so its registry-to-schema
export reads a registry in which `x` is a real command, not a reservation.

**The extension it leaves room for (D12).** TOOL-420 and TOOL-422 add arms to
this command's selection dispatch (curves, then solids) — the dispatch is
written per-kind so an arm is an addition, not a rewrite. The block/instance
flavour (AutoCAD INSERT, Rhino block) has NO arm here and no row: no aggregate
type exists to explode (ElementClass has no container, RelationKind has no
IfcRelAggregates, Placement is expressible-unread per IDEA-216); when blocks
arrive as their own phase, their explode is one more arm in this dispatch.
