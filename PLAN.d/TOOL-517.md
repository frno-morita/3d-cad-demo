### TOOL-517 -- TOOL-515's uniformity gate keeps only the varying half of the rule (naga 30 origin chains are lossy: buffer-only branches arrive as LocalVariable cycles, so the exemption cannot textually prove NO varying); WGSL short-circuit && or || lowers to NESTED ifs, so a condition whose second operand reads a varying with a derivative call in the body would pass the gate while Dawn/Tint reject the desugared form. TOOL-516's repair shape (unconditional sample + select) avoids this -- but verify at this row: mesh.wgsl carries no short-circuit compound condition over a varying guarding a derivative call; if the repair took that shape, extend uniform_control_flow_findings with a second-operand scan instead

Filed by glimmer.20260819-090715-66a on 2026-08-19 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-515's `uniform_control_flow_findings`
(`crate-wasm/tests/shaders.rs`) decides "non-uniform because of a fragment
input" by walking naga 30's origin chain and looking for a
`FunctionArgument`. Measured on the real tree (2026-08-19, this session's
probe 4/6): a branch over uniform-buffer reads arrives as condition `Load` →
`LocalVariable` → the same `LocalVariable` — a cycle, because naga 30 marks
pointer-locals conservatively non-uniform (`analyzer.rs` `E::LocalVariable(_)
=> non_uniform_result: Some(handle)`) and the WGSL `&&` desugar stores
through a synthetic local. The chain cannot textually prove a condition has
NO varying in it; it can only affirmatively FIND one. Separately, WGSL's
short-circuit `&&` / `||` lowers to NESTED `if`s: `a && in.x > 0.0` becomes
`if (a) { if (in.x > 0.0) { ... } }`, so a compound condition whose SECOND
operand reads a varying puts the body under genuinely non-uniform control
flow — which Dawn/Tint reject — while the desugared outer condition (the one
this gate reads) shows no varying. TOOL-516's chosen repair (unconditional
`sun_shadow` sample + `select` on the ndotl guard) produces neither shape,
which is why this row is a verification, not a build.

**What done looks like.** At TOOL-516's done: read the landed
`crate-wasm/src/shaders/mesh.wgsl` and confirm no short-circuit compound
condition (`&&`/`||`) with a varying in a non-first operand guards a
derivative-needing call (`textureSample*`, `fwidth`/`dpdx`/`dpdy`). If the
landed repair is clean (expected), close this row with that observation in
the session log. If it is not, this row's scope becomes extending
`uniform_control_flow_findings` with a second-operand scan (walk the
condition's own expression tree for `Load`s of `in.*` past the first operand)
plus fixtures, in the two files this row owns.

**What it must not do.** Reopen TOOL-515's exemption design: the lossy chain
is naga's, the varying-half gate landed green with the contour pass
accepting, and this row does not re-litigate it. It must not block TOOL-516
— the black viewport is user-visible, and this row is sequenced AFTER it
(dep TOOL-516) precisely so the repair is not held up. It does not touch the
check's real-shader fixtures (TOOL-515's tests stay authoritative for the
gate itself).

**The extension it leaves room for (D12).** Not applicable — a verification
row with a conditional follow-up, not a design. If the scan is ever needed,
the shape it takes (condition-tree walk for `in.*` loads) is named above;
building it before the need is measured is exactly what D12 forbids.
