### TOOL-23 — invariant 2's boundary half is not a test (filed by `0.7c`, 2026-08-07)

**Evidence, and it is a duration rather than an opinion.**
`add_extrusion` — then an export of `crate-wasm/src/wasm_api/objects.rs`, deleted by
`2.13` (2026-08-11) with the panel cards that called it, so it is quoted here
rather than cited — took `&[f32]` from `0.7` (2026-08-05)
until `0.7c` widened it (2026-08-07). For those two days every automated gate was
green — all four legs of `scripts/task.sh#cmd_done`, and every CI job — while
`PLAN.md`'s own D30 row called it "the repo's one live breach of a
non-negotiable invariant". It was found by a human reading the file, and it was
fixed only because a D18 queue report put `IDEA-43` in front of the user. Nothing
in the repo reads an exported signature, so the same breach can be reintroduced
tomorrow with the identical green board.

This is `TOOL-12`'s shape exactly, and `TOOL-12`'s own row states the pattern:
"violates it today and all four done legs pass". Invariant 1 got a detector.
Invariant 2 has one for its *kernel* half — f64 types simply do not compile
against f32 ones — and **none** for its boundary half, which is the half where a
narrowing is silent, legal Rust, and invisible in TypeScript because a JS
`number` prints as `number` either way.

**What done looks like.** A test fails when any `#[wasm_bindgen]`-exported
signature in `crate/src/wasm_api.rs` names `f32`, in a parameter, a return type,
or a slice of one. It passes today: measured 2026-08-07 after `0.7c`, the
generated surface is `number` for every scalar plus one `Float64Array`, so —
unlike `TOOL-12`, which landed a detector over a red tree — this needs **no**
`crate/tests/purity.rs#const KNOWN` entry, and its `KNOWN` should stay at length
zero.

**What it must not do.**

- **Do not scan the file for `f32` wholesale.** `crate/src/geometry/draw.rs#const DEFAULT_COLOR`
  is `[f32; 4]` and the per-object `color` field is f32 because that is what
  `ObjectData` uploads. Both are the **GPU** side of invariant 2 and are
  correct; a blanket scan fires on both and would be deleted by the first agent
  it annoyed. The unit is the exported signature.
- **Decide and record where it lives, do not do either silently.**
  `crate/tests/purity.rs` is the established home for "an invariant nothing else
  can see, checked against the source text", and it already owns the
  comment-stripping (`crate/tests/purity.rs#fn strip_comments`) and the
  `KNOWN`-with-an-owner mechanism. But its header scopes it to invariant 1 in its
  first line, so a second checker inside it needs that header rewritten rather
  than quietly contradicted.
- **Do not create a new file under `crate/tests/`.** That directory is declared
  by `SETUP-3`, and this row deliberately co-declares one existing file instead
  (D31). Widening it is a task-graph change, not a judgement call mid-session.
- **A failing fixture per direction is required.** A bare `f32` parameter and a
  `&[f32]` parameter, both synthetic. `TOOL-2` shipped a gate that could not
  fail and `TOOL-18` found a second one; a check written against a tree that is
  already green is the exact case where that happens again.

**Ordering, and what it is not.** It depends on `0.7c` (before which it would
land red) and on `TOOL-12` (whose file it extends), and `SETUP-3` gained it as a
dep so the co-declaration is ordered, which is what `./scripts/task.sh lint`
requires. **`2.1` was deliberately *not* made to depend on it.** `2.1` rewrites
this exact export surface and is the reason the row is worth doing soon, but it
is also the critical path, and a dep edge added "to be safe" would serialise the
board for a guard that works equally well landing after. If both are available,
prefer this one first — that is a recommendation, not a constraint.

**D12 — the extension is the second boundary file.** `SETUP-3` splits the crate
into `aurora-kernel` and `aurora-wasm`, so `renderer.rs` and `scene.rs` move and
a second module may gain exported signatures. The check should therefore take the
boundary file list from one named constant, the way
`crate/tests/purity.rs#const BOUNDARY_MODULES` already does, rather than hardcode
`wasm_api.rs` at each use.

**Settled 2026-08-07: it extends `crate/tests/purity.rs`.** The reason is not
convenience — invariant 1 is what makes invariant 2's scan *complete*, because
reading `BOUNDARY_MODULES` alone is sound only while no other module may name
`wasm_bindgen` at all. The argument, the D12 answer for `SETUP-3` and what the
scanner deliberately cannot see are in that file's module header and in this
file's Session log; they are not restated here.

