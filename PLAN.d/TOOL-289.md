### TOOL-289 -- Pure command-registry constructor with caller-owned refusal policy ... done 2026-08-16

Filed by the 2026-08-16 Innovation evaluation pass (kernel referee row 3;
P2/P6 both consume it).

**The evidence.** The registry is BUILT in exactly one place:
`crate-wasm/src/wasm_api/commands.rs#fn command_registry` (crate-wasm) — 19
`runner.register::<T>` call sites (Line, Polyline, Rectangle, Circle, BoxTool,
ExtrudeCrv, MoveTool, CopyTool, CPlaneTool, Offset, Drape, ContourLabelTool,
WallTool, Door, Window, LevelTool, Distance, Trim/Extend). The `Registry` type
itself is already pure (`crate/src/command/registry.rs`, 876 lines, no GPU/DOM);
`alias_plan` and `RESERVED_TOKENS` already live pure too. The one genuinely
boundary-owned piece is the POLICY: `log::error!`-and-skip on refused
registration/alias (commands.rs:754-756, 819-821, 843, 847) — a blank renderer
is worse than a missing command at the seat, but a headless runner must FAIL
LOUDLY on the same programming error. Measured blast radius: ~22 edited lines
across 3 files — cut the function to the kernel, keep the 19 lines verbatim,
re-point the import and the call in `crate-wasm/src/wasm_api/app.rs#fn create`.

**What done looks like.** A pure constructor in `aurora-kernel` returning
`(Registry, ToolRunner, Vec<RegistryError>)` (or the equivalent refusal list);
the boundary keeps log-and-skip; the type is reachable from `aurora-service`
with no wasm. All existing tests pass; the purity test (`crate/tests/purity.rs`)
stays green.

**What it must not do.** Do not redesign `Registry` — this is a MOVE with a
policy parameter, not a redesign. Do not let the two consumers diverge: one
registration table, two refusal policies. Do not build the headless runner
itself (that is TOOL-290/TOOL-295).

**The extension it leaves room for (D12).** TOOL-295 (aurora-service run) and
TOOL-297 (grammar schema) both consume the pure constructor; a future third
consumer (a test harness, a fuzzer) pays nothing.
