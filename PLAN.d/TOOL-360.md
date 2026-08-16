### TOOL-360 -- declare_consumer_files per-literal attribution: anchor each ElementOptions::declare to its CommandSpec::new literal in the same impl block (spec_in_impl's pattern) -- today's file-scoped sweep passes green when a two-literal file declares only one, so a minting tool in a mixed file can skip Class/Level/Name undeclared (IDEA-276)

Filed by aurora.20260816-183751-a33 on 2026-08-16 via `task.sh file` (TOOL-98),
promoting IDEA-276 in the 2026-08-16 ideas pass.

**The evidence.** `crate/tests/registry_reachability.rs#fn
declare_consumer_files` (TOOL-285's sweep) is file-scoped: it records
"this file holds an `ElementOptions::declare(`" and "this file holds a
`CommandSpec::new(\"...\")` literal" as two sets of FILES. A two-literal
file that wraps only one of its literals in `declare` passes green — the
file is in both sets either way. Both two-literal files today
(`transform.rs`: Move + Copy; `opening.rs`: Door + Window) wrap both or
neither, which is why nothing is red; the day a minting tool is added to a
mixed file and its author declares one literal, that tool ships with
Class/Level/Name undeclared on a green board. The block-anchored machinery
already exists one function up: `spec_in_impl` (TOOL-282) anchors each
spec literal at its own `impl Tool for X` block.

**What done looks like.** The sweep attributes each `declare(` call to the
spec literal(s) in the same impl block (reusing the block scan), and fails
red naming the tool whose literal is not declared. Both drift directions
proven red in a test fixture: a declared-only file passes, a
one-of-two-literals file fails naming the undeclared literal. Existing
sweep tests stay green.

**What it must not do.** Do not change what `ElementOptions::declare`
means at runtime, and do not widen the sweep beyond the alias gate's
needs (the shared three are Class/Level/Name; options are not tokens).
`crate/tests/registry_reachability.rs` is TOOL-228's file family — one
test file, edited by many rows; keep the edit local to the sweep and its
fixtures.

**The extension it leaves room for (D12).** Per-literal attribution is
also where a future "declared options must be a subset of the spec's
options" check would attach; build the attribution, not the hypothetical
check.
