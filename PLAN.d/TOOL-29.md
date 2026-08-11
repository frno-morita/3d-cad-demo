### TOOL-29 — a test inside a gated module runs nowhere, so D40 forbids it living there (D40, promoted from `IDEA-114`, 2026-08-08) — done 2026-08-08

**Where this row came from, because the route is the unusual part.** `IDEA-114`
was marked `decide` on 2026-08-07 — every remedy it could see was above an
agent's authority — the user answered it, and the answer is **D40**. The pass
that transcribed that answer had already spent its one promotion on `TOOL-28`, so
under D13's cap it left the row `decide` with a written instruction to promote it
on the next pass, first and with clean context. This is that promotion. **Read
D39 and D40 before the code**: D39 is the measurement, D40 is the rule, and this
row is neither — it is the *guard* for D40.

**Evidence.** D39 records what plain `cargo check` does with a `#[cfg(test)]`
module: nothing. It does not compile it at all, so a test inside a
`wasm32`-gated module is not "type-checked but unexecuted", it is **absent** —
measured by injecting a deliberate type error into `scene.rs`'s test module and
watching both `done` legs and `pnpm test:core` stay green. Seven tests were in
that state; `2.1b` moved them out by hand into
`crate/src/geometry/objects.rs`. Nothing prevents the eighth. The tree is
**clean as of 2026-08-08** — `crate-wasm/src/renderer.rs`, `crate-wasm/src/scene.rs` and
`crate/src/wasm_api.rs` carry no `#[cfg(test)]` — so this is a regression guard
and not a repair, which is exactly the state `TOOL-23` shipped in and the reason
the synthetic fixtures below are not optional.

**What done looks like** — two legs in `crate/tests/purity.rs`, plus fixtures:

1. **No file named in `crate/tests/purity.rs#BOUNDARY_MODULES` contains a
   `#[cfg(test)]` module.** Strip comments first, with the
   `crate/tests/purity.rs#fn strip_comments` that is already there: the module
   header of `crate-wasm/src/scene.rs#cargo check` discusses the attribute in prose,
   so a naive scan fires on a doc comment on day one.
2. **`BOUNDARY_MODULES` is the set of modules `crate/src/lib.rs` actually
   gates**, read from that file as text. This is what makes leg 1 complete
   rather than merely true today: the gate is written on the `mod` line in
   `lib.rs` — `crate-wasm/src/lib.rs#mod scene` — and *not* inside the gated file, so
   a fourth gated module added later is invisible to leg 1 on its own. It is the
   same shape as the completeness argument the file's header already makes for
   invariant 2, where one constant is read by two checks in opposite directions.
3. **A synthetic failing fixture per leg**, in the shape of
   `crate/tests/purity.rs#fn emptying_the_allow_list_finds_the_gpu_modules`: a
   gated module carrying a test module, and a gated `mod` line missing from the
   constant. A guard that has never once failed is how `TOOL-2` first shipped
   broken.

**What it must not do.**

- **No new file under `crate/tests`** — that is `SETUP-3`'s directory and a
  task-graph change under D31. `TOOL-23`'s section records why the second checker
  went into this file; a third does not re-litigate it.
- **No wasm test runner and no crate split.** D40 refused both, options (b) and
  (c), on D39's measured grounds: zero tests in this repo need a GPU, and the
  split is a packaging answer to an addressing problem. D22 would make the
  dev-dependency a decision in its own right.
- **Read `crate/src/lib.rs`, never edit it** (coordination rule 1).
- **Do not touch `TOOL-12`'s invariant-1 half or `TOOL-23`'s export scan**, and
  do not add a `KNOWN` entry — the tree is clean, so an exception list here would
  be recording a violation nobody has committed.
- **`AGENTS.md` is not this row's file.** D40's other obligation — putting the
  rule in the invariant list where an agent actually reads it, rather than in the
  decision table — is folded into `TOOL-22`'s brief, which owns that file and is
  ordered behind `TOOL-28`.

**Ordering.** `2.1a` and `SETUP-3` both declare this file, so both gained a
dependency on this row rather than this row waiting on them: `2.1a` is blocked on
`0.8b` and moves `TOOL-23`'s join-detection marker when it lands, and neither
should be editing `purity.rs` at the same moment as this.

**Room left (D12).** `SETUP-3` replaces `BOUNDARY_MODULES` with "the wasm crate"
once the kernel is its own package — the constant's own doc says so. Leg 2 must
therefore read `lib.rs` *through* that same constant rather than building a
second list beside it, so the replacement stays one edit and the two checks can
never disagree about where the boundary is.

**Shipped 2026-08-08 (`keogram.20260808-140134-b51`), with two choices the brief
left open.** Both legs landed as written — `crate/tests/purity.rs#fn no_gated_module_holds_a_test`
and `crate/tests/purity.rs#fn boundary_modules_are_exactly_the_modules_lib_rs_gates`,
the second reading `lib.rs` through `BOUNDARY_MODULES` as the D12 note requires.
(1) **`#[test]` is a finding beside `#[cfg(test)]`**: a bare `#[test] fn` in a
gated module is the same defect with the wrapper removed, so checking only the
`#[cfg(test)]` spelling would have left the shorter way of writing it undetected,
and neither attribute has a legitimate use there. (2) **`not(...)` is read by
scope, not by adjacency** (`crate/tests/purity.rs#fn negated_at`): the first
attempt tested the bytes before the token, which is right for `not(test)` and
wrong for `#[cfg(not(target_arch = "wasm32"))] mod host_only;`, where the `not(`
is four tokens away and the module is host code. Both gates were then **measured
red** by mutation before shipping — leg 1 named all three real boundary modules,
leg 2 named the module dropped from the constant. Known gap, stated in the file's
header: an attribute is recognised where it *begins a line*, so a hand-formatted
mid-line `#[test]` evades it; `cargo fmt --check` is a `done` leg and the module
case is caught by its `#[cfg(test)]` regardless.

**Correction to the bullet above: D40 has no outstanding half.** This row's
"`AGENTS.md` is not this row's file" bullet routes the rule's other obligation to
`TOOL-22` — but D41 **dropped** `TOOL-22` from the board and implemented it
directly, so `AGENTS.md`'s invariant 1 already carries the converse ("a
wasm-gated module holds only code that genuinely names the GPU/DOM stack, and
never a `#[cfg(test)]` module"). With this row done, both of D40's obligations —
a home an agent reads, and a guard — are discharged. `TOOL-28`'s title still
names `TOOL-22` as `AGENTS.md`'s owner; the instruction it carries ("not yours")
is still right, the row behind it is gone.

