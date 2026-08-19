### TOOL-518 -- Black viewport AGAIN after TOOL-516: a SECOND uniform-control-flow violation inside sun_shadow — the out-of-frustum early return (mesh.wgsl:104) branches on light_ndc derived from world_position, a per-fragment-varying argument, so the textureSampleCompare PCF tap below it sat in non-uniform control flow and the browser rejected aurora-mesh-shader (user-reported 2026-08-19). TOOL-516 fixed only the CALL SITE; the callee had its own varying-derived branch. Repair: drop the early return, compute both branches unconditionally, select(1.0, shadowed, in_frustum). ALSO closes the gate blind spot that let it through: uniform_control_flow_findings visited each callee ONCE at its first (uniform) call site, so a branch inside a function on a varying-derived parameter was never re-evaluated — add a callee pass walking every reachable function body on its own

Filed by glimmer.20260819-090715-66a on 2026-08-19 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** After TOOL-516 landed, the browser STILL rejected
`aurora-mesh-shader` (user-reported 2026-08-19), at a NEW site:

```
:124:25 error: 'textureSampleCompare' must only be called from uniform control flow
:104:9  note: control flow depends on possibly non-uniform value  (the out-of-frustum if)
:92:15  note: parameter 'world_position' of 'sun_shadow' may be non-uniform
```

TOOL-516 made the `sun_shadow` CALL in `fs_main` unconditional, but the
function's own out-of-frustum early return (`if (…) { return 1.0; }` before
the PCF loop) branches on `light_ndc`, derived from `world_position` — a
per-fragment-varying argument. After the early return, only the invocations
that did NOT take the branch reach the `textureSampleCompare`, so the tap sits
in non-uniform control flow. The gate missed it for TWO stacked reasons: (1)
`uniform_control_flow_findings` visited each callee ONCE at its first call
site — in uniform flow — so a branch inside the callee was never re-evaluated;
(2) the walker only flagged samples *lexically nested* under a non-uniform
`if`, and an early-exit `return` contaminates the *rest of the block* without
nesting it.

**What done looks like.** `mesh.wgsl` validates in the browser and the seeded
two-storey house draws with sun shadows. The shader repair: drop the early
return, compute both branches unconditionally, `select(1.0, shadowed,
in_frustum)` (the same idiom as TOOL-516's caller guard). The gate repair:
(a) a callee pass in `uniform_control_flow_findings` walks every function
reachable from the fragment entry on its own, treating any non-uniform
condition inside a helper as varying-derived (a parameter may carry a
varying); (b) early-exit contamination — a non-uniform `if` whose block
`return`s pushes its disruptor over the rest of the block (`block_returns`);
`discard` does NOT contaminate (control reconverges — the clip-plane idiom).
Two fixtures pin the class: `a_sample_after_a_non_uniform_early_return_is_a_finding`
and `a_sample_after_a_non_uniform_discard_is_clean`. 22 shader tests pass.

**What it must not do.** Flag the discard/clip-plane shape (false positive —
control reconverges after discard). Weaken the gate or relax `ValidationFlags`
to pass. Own TOOL-519's systematic enumeration of the remaining
uniformity-class positions (short-circuit `&&`/`||`, `break if`, nested
combinations) — that is the follow-up, not this row.

**The extension it leaves room for (D12).** Not applicable — a correctness fix
to the shader and a blind-spot fix to the gate. TOOL-519 carries the design
question of modelling the *whole* uniformity class (and whether a
host-runnable Tint/Dawn oracle can replace the hand model); this row leaves
the two-pass walker and the `block_returns` helper as the seam that work
extends.
