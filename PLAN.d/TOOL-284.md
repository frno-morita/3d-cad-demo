### TOOL-284 -- Trim/Extend pointer arm (TOOL-277 follow-up): record the curve pick (set_contour_pick) while Trim/Extend's point prompts are active -- the same one-match arm TOOL-262 shipped for ContourLabel. TOOL-277's row does not own pointer.rs, so its click acquisition lands without the pick and every clicked trim reads as a typed point. One match arm, four lines, beside Some("ContourLabel") at pointer.rs:289-292 … done 2026-08-16

Filed by daybreak.20260816-061020-c4c on 2026-08-16 via `task.sh file` (TOOL-98).

**The evidence.** `crate-wasm/src/wasm_api/pointer.rs`'s `click` records the
curve pick only for the command names its match lists — `ContourLabel`
(TOOL-262's arm, pointer.rs:289-292) and `Door`/`Window` (TOOL-215's).
TOOL-277's `Trim`/`Extend` acquire both curves by click through the same
`set_contour_pick` seam (`App::answer` hands the recorded pick to
`Tool::set_pick`), but the row's files are `crate/src/command/tools`,
`commands.rs` and `Toolbar.svelte` — pointer.rs is not among them, and the
claim rule is to file, not to edit. Without the arm, a click answers the
point prompt with no pick recorded, the tool reads it as a typed point, and
`commit` refuses `NoCurvePicked` ("the curve is named by clicking it").

**What done looks like.** One more match arm beside `Some("ContourLabel")`:
`Some("Trim") | Some("Extend")` records `set_contour_pick(hit.curve(),
hit.point())` when `self.curve_at(x_px, y_px)` hits — identical shape to
the ContourLabel arm (the pick's *meaning* — subject for the first prompt,
boundary for the second — is the tool's own phase, not pointer.rs's to
know). A clicked trim then cuts: the TOOL-277 tests already pin the tool
side; this row is the four lines that feed it, verified by hand in the
browser (click a wall axis near an end to keep, click the crossing axis,
the T cleans).

**What it must not do.** No second pick slot and no widening of
`set_contour_pick`'s signature: the seam is one slot with a one-turn
lifetime by design (`CONTOUR_PICK` is written on the click, taken by
`App::answer`), and which prompt the pick belongs to is tracked in the
tool, not in pointer.rs. No renaming of the slot either — `set_contour_pick`
is the name TOOL-262 shipped and TOOL-277 already calls through
`App::answer`'s existing wiring.

**The extension it leaves room for (D12).** None named: the arm is four
lines of an existing match, and the next click-acquired curve command adds
its own arm the same way. If a third such command arrives, the match may
want a table — that judgement belongs to the row that adds it, not to this
one.
