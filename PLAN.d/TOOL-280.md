### TOOL-280 -- Opening tool mints the filling element: Door/Window run mints the void AND the door/window filling it (TOOL-216's fill_opening path), so a drawn door exports IfcDoor+IFCRELFILLSELEMENT, not only the hole. Evidence: opening.rs:126 still mints Opening alone; mint.rs fill_opening is proven but has no non-test caller. Sizing question at claim: one run minting two elements is one undo record, but the second mint's NoHost refusal must leave the hosted opening standing (fill_opening's own note states the shape) ... done 2026-08-16

Filed by firn.20260815-171651-4e4 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-216 shipped the whole filling half of the door/window
contract — `ElementClass::Door`/`Window`, `RelationKind::Fills`,
`Document::fill`, the IFC `IFCRELFILLSELEMENT` arm, and the mint's
`fill_opening`/`choose_opening` path — but its only non-test caller is the
`Class=Door`/`Class=Window` override on a generic extrusion. The tool the user
actually runs, `crate/src/command/tools/opening.rs` (`Door`/`Window`, TOOL-215),
still mints **only the void**: its own doc-header says so at line 126 ("No new
`ElementClass` variants... this row mints openings"), and its commit ends at
one `mint_extrusion` call with the class forced to `Opening`. So a drawn door
exports the hole (`IfcOpeningElement` + `IFCRELVOIDSELEMENT`) and no `IfcDoor`
— the exact gap TOOL-216's brief was filed against, one tool-wiring short of
closed. `mint.rs`'s `fill_opening` is proven (three mint tests in TOOL-216)
but has no non-test caller.

**What done looks like.** A `Door` (likewise `Window`) run mints two elements
in one commit: the `Opening` (class forced, as today) and a `Door`-class
element driven through the *same* `mint_extrusion` footprint/sweep a second
time, which `fill_opening` seats into the fresh opening — void solid shared,
level shared, `Fills` edge linked, host cut exactly once. One run is one undo
record (both mints inside the one `Effect::Model`). Export of a drawn door
shows `IFCDOOR` + `IFCRELFILLSELEMENT` beside the opening's `IFCRELVOIDSELEMENT`
(pinned by an ifc.rs test driving the *tool*, not the raw mint). The
`OpeningKind` already knows which class the second mint takes (`Door` →
`ElementClass::Door`, `Window` → `ElementClass::Window`); the class keyword
for the second mint is the kind's, never `Class=`'s — a typed `Class=` still
governs the *opening's* override as today, or is refused on the second mint;
pick one at claim and say which.

**What it must not do.** Never mint the filling element by a path other than
`mint_extrusion` (the one minting path — `fill_opening` lives behind it, and
a side door is what the path exists to prevent). Never cut the host twice:
the second mint's prism overlaps the *opening*, and `fill_opening` swaps its
block for the void's solid precisely so nothing re-subtracts (its doc-header
states the ordering). The second mint's `NoHost`/`ManyHosts` refusal must
leave the **hosted opening standing** — the hole is real whether or not what
closes it could be named, `fill_opening`'s own note states the shape — so a
refused fill is one opening minted, not a failed run with nothing. Do not
re-derive the door's geometry: the filling carries the void's solid as the
authored placeholder (TOOL-216's D12), and a leaf/frame/swing is Phase 7's.

**The extension it leaves room for (D12).** Phase 7's parametric door: the
kind's two schedule defaults become the recipe's parameters, the filling
element becomes `Derived` with its own leaf/swing recipe replacing the void-
solid placeholder, and the along-distance/host reference the tool already
acquires are the recipe's inputs. Naming it keeps the placeholder swap
additive; nothing here builds it.
