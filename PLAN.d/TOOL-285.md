### TOOL-285 -- Registry-wide ElementOptions::declare sweep: mint.rs's every_minting_command_declares_all_three_options hand-lists five specs (TOOL-227 updated four per-tool spec lists by hand when Name= joined); the reachability-gate shape exists (directory read over command/tools + impl Tool scan in crate/tests/registry_reachability.rs) but the registry lives in crate-wasm's cfg-gated commands.rs, so a source-text sweep of ElementOptions::declare consumers pinned against each spec's option list belongs beside TOOL-50's half of that file -- no list to go stale

Filed by skyglow.20260816-070459-bff on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** mint.rs's `every_minting_command_declares_all_three_options`
(TOOL-227; deleted by this row — its sweep now lives in
`crate/tests/registry_reachability.rs#every_element_options_declare_consumer_is_discovered_by_the_scan`)
sweeps five hand-listed `spec()`s for the shared three options.
TOOL-283 considered widening it registry-wide and measured why it cannot,
from inside the row: the only exhaustive list of tools is `command_registry`
in `crate-wasm/src/wasm_api/commands.rs#command_registry`, which is
`#[cfg(target_arch = "wasm32")]`-gated — no host test can enumerate it (D40:
a `#[cfg(test)]` module there compiles on no runner). The four
`ElementOptions::declare` consumers (`boxes.rs`, `extrude_crv.rs`,
`opening.rs`, `wall.rs`, in each one's `spec()`) are discoverable only by
reading source text. `crate/tests/registry_reachability.rs` already owns exactly that
shape: TOOL-50's half reads the `command/tools/` directory and pairs every
`impl Tool for X` with a `register::<X>` in the registry's source — a scan
with no hand-maintained list, which is the only version of the check worth
having (its header: a list "would have to be updated by the same agent who
forgot the registration"). TOOL-283's own session is the drift this guards
against: its `.aurora` row initially missed `FileMenu.svelte` for the
dialog half of (b), caught only by reading TOOL-210's git history — the
same failure mode a hand-maintained spec list has.

**What done looks like.** A new leg in `crate/tests/registry_reachability.rs`
(or a sibling gate file it names) that (a) discovers every
`ElementOptions::declare(` call site in `crate/src/command/tools/` by source
scan, (b) resolves each to its tool's declared options, and (c) asserts each
declares `Class`, `Level` and `Name` — with the five-entry list in
`mint.rs`'s test deleted as redundant. A sixth `declare` consumer added
without the sweep passes with no edit to the gate.

**What it must not do.** Do NOT enumerate `command_registry` from a host
test — it is wasm-gated and that is deliberate (D40). Do NOT move
`ElementOptions` or the registry to make enumeration possible; the
source-text scan is the established answer (`TOOL-18`'s shaders gate is the
precedent both halves cite). Do NOT duplicate the five-spec list anywhere
new — the point of the row is that no list exists. And the sweep asserts
the *shared three* only: per-tool options (`Parametric`, `Width`, `Height`)
stay each tool's own test.

**The extension it leaves room for (D12).** None claimed beyond what the
gate's shape already buys: a future shared option (a fourth
`ElementOptions::declare` member) is one line in the sweep's expected set,
and a future non-tool `declare` consumer is discovered by the same scan.
The simpler design — widening mint.rs's hand list — was weighed in
TOOL-283's session and loses on the brief's own evidence (TOOL-227 already
updated four per-tool spec lists by hand once).
