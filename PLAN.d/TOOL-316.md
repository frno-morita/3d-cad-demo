### TOOL-316 -- Watch wgpu v31 for the wasm64 web backend (PR 9836); on release re-probe the wasm32+memory64 and wasm64 builds (nightly + build-std, wasm-pack 0.15.0) and post the evidence table to TOOL-315's record ... done 2026-08-16 (first checkpoint: v31 NOT released; re-probe deferred -- see the watch log at the foot)

Filed by the 2026-08-16 Innovation evaluation panel (interop seat's row 1/4).
Deps TOOL-300: both own PLAN.md (the lint overlap leg ordered it); 300's sweep
is also the natural moment to notice a v31 in Cargo.lock's diff. This is a
WATCH row: most of its life is a periodic check, and it completes by posting
evidence, not by shipping a build.

**The evidence.** wgpu PR #9836 "Add wasm64 backend support for the web"
merged 2026-07-15; wgpu v30.0.0 (our pin, Cargo.lock) released 2026-07-01 --
the backend is in trunk's Unreleased section, expected v31. The PR also
raises the minimum wasm-bindgen family to the wasm64-capable releases and
bumps glow 0.18. The rest of the stack is ALREADY ready (interop seat,
verified 2026-08-16): wasm-bindgen 0.2.126 pinned >= 0.2.120's wasm64
support (PR #5004, automatic detection via walrus m.memory64, BigInt/Number
coercions in the JS glue, wasm32 codegen path byte-identical); wasm-pack
0.15.0 deliberately drives tier-3 wasm via nightly + [unstable] build-std in
.cargo/config.toml (PR #1586), passing --enable-memory64 to wasm-opt
(binaryen v129 >= v118). Aurora's local toolchain today is stable-only, no
nightly, wasm64-unknown-unknown target not installed.

**What done looks like.** Two states, either closes the row: (a) wgpu v31
is released AND the re-probe has run: a PLAN.d evidence table (appended to
TOOL-315's record) naming, for BOTH wasm32+memory64 (flag on the existing
target) and wasm64-unknown-unknown (nightly + build-std + panic_abort):
compile status of aurora-wasm, wasm-bindgen glue status, wasm-pack pipeline
status, blockers with upstream links, and the runtime memory64() detection
shape (pkg/ + pkg64/ + pickArtifact() in bridge.ts before init()). (b) wgpu
changes course (backend dropped/delayed indefinitely) -- record that and
close. The row's check-in cadence: any session that touches Cargo.lock for a
wgpu bump reads this row first.

**What it must not do.** Do not adopt wgpu v31 as a dependency bump -- the
bump is its own row when v31 exists and this evidence justifies it; this row
OBSERVES. Do not add nightly to rust-toolchain.toml on the main line, do not
add the wasm-feature-detect npm dep (D22: user decision, named in TOOL-315's
record), do not land a pkg64/ artifact. The probe runs in a scratch tree or
a throwaway branch and reports; the integration line stays stable-only.
Do not widen the `#[cfg(target_arch = "wasm32")]` gates
(crate-wasm/src/lib.rs:31-39) -- that is the conditional follow-up TOOL-315's
claimer files if the decision ever lands dual; `cfg(target_family = "wasm")`
is the recorded form for it.

**The extension it leaves room for (D12).** The evidence table is built to be
re-run: each wgpu release refreshes one row of it until TOOL-315's
preconditions are all met, at which point the dual-build column flips without
a new decision. If TOOL-315's record concludes the trigger never fires, this
row closes as satisfied-by-record.

**Watch log (newest first; the cadence made concrete).** Each entry is one
check; a claimed run of this row either runs the re-probe (v31 exists) or
appends one line and completes. Any session touching Cargo.lock for a wgpu
bump reads the newest line first -- it names where to look and what "shipped"
means, so the check costs one curl, never a re-derivation.

- 2026-08-16 (`noctilucent.20260816-190416-176`): **v31 NOT released.**
  crates.io index (the authoritative check:
  `curl -s https://index.crates.io/wg/pu/wgpu` -- API v1's max_version field
  returns null in this environment) lists 65 versions, newest `30.0.0`
  (2026-07-01, our pin) plus 29.0.1..4 patch backports; no 31.x anywhere,
  and `wgpu-types` agrees at 30.0.0, so no release-candidate split hides in
  the family. PR #9836's entry sits intact in trunk CHANGELOG.md's
  `## Unreleased` ("Support the wasm64-unknown-unknown target for the web
  backend... requires a nightly toolchain with -Z build-std=std,panic_abort").
  No course change recorded (done state (b) untouched). Local state
  unchanged from the brief: stable-only toolchain, no
  wasm64-unknown-unknown target installed; Cargo.lock pins wgpu 30.0.0,
  wasm-bindgen 0.2.126 (>= 0.2.120, wasm64-ready), glow 0.17 (0.18 arrives
  WITH v31, not before). **Next checkpoint:** any wgpu minor/major bump in
  Cargo.lock, or the first `31.x` line in that index -- then the re-probe
  (nightly + build-std, wasm-pack 0.15.0, both targets per the table above)
  runs in a scratch tree.
