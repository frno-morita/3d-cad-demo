### TOOL-282 -- Derive the alias gate's tool_specs() from implemented_tools instead of a hand-maintained vec (it silently went stale by 5 tools behind the boundary; the gate's registry was a subset and a pin failed red on the subset, not the promise) -- or assert the copy against implemented_tools so drift fails loud

Filed by sunray.20260815-211422-81b on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/tests/registry_reachability.rs`'s `tool_specs()`
(line ~2004) is a hand-maintained copy of the tools `command_registry`
registers, and the alias gate (`built_registry`, line ~2097) resolves every
`alias_plan` promise against exactly that copy. Measured 2026-08-15 in
sunray.20260815-211422-81b: TOOL-212 wrote the vec with 12 tools; TOOL-214
(WallTool), TOOL-215 (Door/Window), TOOL-216 (LevelTool) and TOOL-218
(Distance) each registered in the boundary with no ownership path to the test
file, so the copy sat 5 tools stale on a green board. The failure is silent —
nothing fails; the gate's registry is simply a subset, and every prefix
promise is checked against fewer commands (a *stronger* promise and a
*weaker* test: the stale copy reported `di` as resolving to nothing, but the
real hazard is the reverse — a prefix that is stolen in the full registry
still passing unique in the subset). TOOL-281's `("di", "Distance", Prefix)`
row failed red on the absence, which is how the drift was found; that session
restored the five `spec()` calls and left a comment over the vec naming the
append-here rule, but the copy will drift again the next time a tool lands
and its row does not own this file.

**What done looks like.** The hand-maintained vec is gone, one of two ways:
(a) `tool_specs()` derives from `implemented_tools()` + `tool_sources()` —
the scan already reads every tool's source and asserts each has a
`CommandSpec::new("...")` literal (registry_reachability.rs:1536-1564), so
the spec list can be *constructed* rather than copied; or (b) the vec stays
but an assertion cross-checks its length and names against
`implemented_tools()`'s set, so drift fails red the day it happens with a
message naming the missing tool. Either way: a tool removed from the vec (or
added to the boundary without a test-file edit) turns the suite red, and
`cargo test -p aurora-kernel --test registry_reachability` is green with no
hand-synced list left to maintain.

**What it must not do.** Do not parse `command_registry`'s `register::<X>`
lines a second time to build the list — the file already has the
`implemented_tools` scan and the TOOL-50 pairing asserting every implemented
tool is registered; a third scanner of the same text is the drift-prone shape
this row exists to retire. Do not touch the boundary
(`crate-wasm/src/wasm_api/commands.rs`) or `registry.rs`: the fix is inside
the test file. The `performed_specs` half (performed commands parsed from the
boundary text) is already derived and stays as it is.

**The extension it leaves room for (D12).** The read-only query family
(Area/Radius/Angle, named in TOOL-218's brief) and every future tool row each
land with no test-file edit under (a) — that is precisely the point. No
further extension is named; if (b) is chosen instead, the simpler design won
on the claimer's judgement, and the assertion message is the whole of the
maintenance surface.
