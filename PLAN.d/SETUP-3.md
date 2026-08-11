### SETUP-3 — split the crate: a kernel whose manifest cannot reach the GPU (2026-08-06, user-directed; done 2026-08-11)

**Filed at the user's direction after a `4.0` follow-up discussion**, not promoted
from an idea, so nothing in `ideas.tsv` corresponds to it. It is the third
`SETUP-*` row for the reason the first two exist: a whole-tree structural change
that every other row must not be mid-flight during, and the only row permitted to
re-open `crate/src/lib.rs`, which `SETUP-1` closed. **Single agent, idle board,
like `GATE`.**

**The goal.** A Cargo workspace with two members: a pure `aurora-kernel` whose
`Cargo.toml` does not name `wgpu`, `wasm-bindgen`, `web-sys` or `js-sys` **at
all**, and a thin `aurora-wasm` holding `renderer.rs`, `scene.rs`, `wasm_api.rs`
and the WGSL, depending on the kernel. That makes invariant 1 a **compile error**
rather than a convention, and it makes "the API" a named artifact instead of a
habit.

**The honest scope of the win, because it was overstated once already in
discussion.** Invariant 1 is *already* compiler-enforced in the direction that
matters most: the GPU stack is target-gated in `crate/Cargo.toml`, so on the host
it is not in the dependency graph at all (`cargo tree --edges normal` → zero
matches) and a pure module cannot `use wgpu` and still compile. What the split
adds is narrower and specific:

1. It closes the `cfg`-gated hole **structurally**, which is the half `0.7b` could
   not do. The hole was never hypothetical — `crate/src/camera.rs#pub enum
   Projection` reached `wasm_bindgen` under `cfg_attr(target_arch)`, invisible to
   every leg of `done` — but that instance is gone (D29) and
   `crate/tests/purity.rs` now watches for the next one by reading source text.
   A manifest that cannot name `wasm-bindgen` makes the class *unwritable* rather
   than *detected*, which is a different and stronger claim; see `TOOL-12`.
2. It makes the kernel independently consumable — a CLI, a headless geometry
   service, a native viewer — without dragging the bindings.
3. It gives the JS surface one crate to own, which is what makes
   `src/lib/aurora/bridge.ts` being the sole import site (measured: exactly one
   file imports `pkg/`) a *structural* fact rather than a coincidence.

**The `camera.rs` decision this row must make and record.** The repo already has
the right pattern and uses it once: `crate/src/command/session.rs` and `crate/src/command/session.rs#struct CommandOption` state that
`PromptState`'s `wasm_bindgen` mirror lives in `wasm_api.rs` as a field-by-field
copy, precisely so the pure module stays pure. `camera.rs` does the opposite.
Either (a) move the two enums' JS-visible mirrors into the wasm crate, following
`session.rs`, and keep the kernel enums plain — note `bridge.ts` re-exports
`Projection` and `StandardView`, so the mirror must land in the same commit or
the front end breaks; or (b) amend invariant 1 in `AGENTS.md` to permit
`cfg_attr`-gated `wasm_bindgen` on plain data enums, and say so. **(a) is the
default**, because it is the pattern already in the tree; (b) requires a decision
entry. What is not acceptable is leaving the invariant and the code disagreeing
with nothing detecting it, which is the state this row inherits.

**Why the file list is this wide, and why the row sits in wave 8.** Splitting the
crate rewires every path that names the manifest: `package.json`'s
`wasm-pack build crate`, `ci.yml`'s `--manifest-path crate/Cargo.toml` in two
jobs, and `scripts/task.sh#cmd_done()`, where `manifest="$ROOT/crate/Cargo.toml"` is the
value all four verification legs use. It also moves the three gated files that
`2.1`, `2.3`, `4.1` and `0.7a` own, and the tests `0.7a`, `0.8a` and `TOOL-6`
own. Every one of those is a real file lock, which is why the deps are
`4.1,0.7a,0.8a,TOOL-11,TOOL-13,TOOL-6,TOOL-12` and `task.sh lint` reports the
graph clean with them (`TOOL-13` added 2026-08-06 when it was promoted — it owns
`scripts/task.sh` too, and the two are otherwise unordered). **Do not reduce the deps to make it claimable sooner** — the cost of
this row is dominated by whether those files are quiet, not by the move itself.

**The cheaper alternative the claimer must consciously reject.** `TOOL-12` alone
catches the entire violation class today, in one new file, with no dependencies
and no build rewiring. If the only motivation left when this row comes up is
"invariant 1 should be enforced", `TOOL-12` has already done that and this row
should be released rather than done. Claim it for reasons 2 and 3 above — a
second consumer of the kernel, or a genuinely versioned API surface — and say
which in the session log.

**One correction to the paragraph above, from `TOOL-12` itself, 2026-08-07.**
`TOOL-12` catches the violation *class*; it was explicitly forbidden from fixing
the *instance*, and it did not. `camera.rs`'s two `cfg_attr` lines are now frozen
in `crate/tests/purity.rs#const KNOWN`, and **this is the only row that owns
`crate/src/camera.rs`** — `0.7` is done. So releasing this row on the reasoning
above leaves the instance with no owner at all: the invariant and the code still
disagree, permanently, with a green suite and a standing exception explaining
why. That is a *quieter* version of the state this row was filed to end, not an
exit from it. Releasing is therefore legitimate only once **the `camera.rs`
decision above — (a) the `session.rs`-style mirror, or (b) an `AGENTS.md`
amendment — has been made and executed by some row**, whether that is this one or
a smaller one carved out of it. If you release, say in the session log which row
you are leaving `KNOWN`'s entry to. Nothing else in the repo will ask.

**Done 2026-08-11 by `protonarc.20260811-181312-e79`. What shipped, and how the
two questions above were answered** (the whole design is **D81**):

* **The `camera.rs` question was already settled and executed** — `0.7b` chose
  (a) under **D29** on 2026-08-07 and `crate/tests/purity.rs#const KNOWN` has
  been empty since, so `crate/src/camera.rs` needed no edit here. The paragraph
  above was written when the instance was still live; it is history now, not an
  open obligation.
* **Claimed for reasons 2 and 3, as the brief requires**, and the "cheaper
  alternative" is consciously rejected: `TOOL-12`'s detector catches the class
  and it stays — what it cannot do is make the class unwritable, or give a
  second consumer of the kernel a package to name. `aurora-kernel` is a package
  a CLI or a headless geometry service can depend on today without dragging
  wgpu; `aurora-wasm` is the one artifact the JS surface owns, which is what
  makes `src/lib/aurora/bridge.ts` being the sole import site structural.
* **The layout.** `crate/` keeps the kernel and every pure path — the split
  moved the *boundary* (`crate-wasm/`), because anchored citations must resolve
  everywhere and 262 named those files against thousands naming the pure ones.
* **What a reader of this brief should not re-derive:** the extension trait
  (`crate-wasm/src/scene.rs#pub trait SceneExt`) exists because an inherent impl
  on the kernel's `ObjectStore<GpuMesh>` is E0116 across a package boundary, and
  the gate now runs `--workspace` on every cargo leg with `cargo fmt --all`.

