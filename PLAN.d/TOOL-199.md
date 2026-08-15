### TOOL-199 -- Contour command reports the walked level family, not only the chain count: a level nudged above the range top yields no contour and no message today, so 'Contour 5' over terrain topping at exactly 100.00 m silently drops the 100 m line. The kernel returns (or the tool derives) the levels walked so the report can say '12 contours at 11 levels (100 m above the terrain)'. Additive API widening, D12-safe. 2026-08-14 math committee (comp-geom seat) … done 2026-08-15

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.

## As shipped (veil.20260815-145958-3f8)

`contour_heightfield` now returns a `ContourOutcome { chains, levels }`:
`levels` is the whole walked family — every `base + k·interval` marched,
ascending, un-nudged, **including the levels that crossed nothing** — which
is the only place a level nudged above the range top is visible. Each
`ContourChain` also **carries** its level (`pub level: f64`, stamped at mint
from the family, not read off a corner — the corners sit at the nudge, so a
corner read would print it); `ContourChain::level()` now returns the stamp,
and `ContourOutcome::into_chains()` flattens for a caller that wants the
level set alone (the `perf-contourscale` probe takes it). The command's
report (`contour_report` in `crate-wasm/src/wasm_api/commands.rs`) counts
crossed levels against the family and **names the missed members in the
display unit** — the 100 m line of the brief now reads e.g.
`20 contours at a 5 m interval at 20 of the 21 level(s) walked; above or
below the terrain: 100 m`. Pinned by
`a_level_at_the_range_top_is_walked_and_reported` in `contour.rs`'s tests
(the brief's own fixture reduced: a 0..=100 ramp at 5 m) and by the family
assertions in the ramp/hill/flat tests; the `TOOL-197` stride contract test
compares full outcomes, so the levels are inside the stride-blindness
contract too.
