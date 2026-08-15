//! Invariants 1 and 2, invariant 1's converse, and the cost invariant 1
//! charges, as tests (`TOOL-12`, `TOOL-23`, `TOOL-29`, `1.3`).
//!
//! Three of `AGENTS.md`'s non-negotiable rules are invisible to every other gate
//! in this repo, and they are invisible for the same reason: what each one
//! forbids is ordinary Rust that compiles clean on both targets. This file
//! checks all three by reading the **source text**, because the source text is
//! the only place any of the violations can be seen at all. The fourth check is
//! there because invariant 1 *creates* a hazard as well as forbidding one — see
//! "D29's bill" below.
//!
//! | Rule | What is checked here | Detector |
//! | --- | --- | --- |
//! | 1, purity split | no module outside `BOUNDARY_MODULES` names `wgpu` / `wasm-bindgen` / `web-sys` | `no_pure_module_names_the_gpu_or_dom_stack` |
//! | 2, f64 kernel / f32 GPU | no `#[wasm_bindgen]`-exported signature names `f32` | `no_exported_signature_narrows_a_scalar_to_f32` |
//! | 1's converse (D40) | no test lives inside a `wasm32`-gated module | `no_gated_module_holds_a_test` |
//! | 1's converse (D40) | `BOUNDARY_MODULES` is the set `lib.rs` actually gates | `boundary_modules_are_exactly_the_modules_lib_rs_gates` |
//! | 1's cost (D29) | every mirror in `wasm_api/mirrors.rs` has its pure type's members, in order | `every_mirror_matches_the_pure_type_it_mirrors` |
//! | 1's cost (D29, `2.1a`) | every hand-written TS interface field is a key the boundary writes, and back | `every_hand_written_interface_matches_the_object_the_boundary_builds` |
//!
//! None is a check anyone forgot to run — **every available check is
//! structurally blind to them**:
//!
//! - On the host the GPU stack is not in the dependency graph at all (the
//!   `[target.'cfg(target_arch = "wasm32")'.dependencies]` block in
//!   `crate/Cargo.toml`), so `cargo test` compiles a
//!   `#[cfg_attr(target_arch = "wasm32", ...)]` attribute *out* and cannot see
//!   what it names.
//! - `cargo check --target wasm32-unknown-unknown` compiles it and it is
//!   perfectly legal there, so the wasm leg passes too.
//! - `clippy` and `fmt` have no opinion about which module imports what, and
//!   none at all about whether a parameter should have been wider.
//! - `pnpm typecheck` cannot help with invariant 2 either: a JavaScript `number`
//!   *is* an f64, so `wasm-bindgen` generates `number` for an `f32` parameter
//!   and for an `f64` one alike. The narrowing is invisible in TypeScript by
//!   construction.
//! - And for D40, the wasm leg is blind in the other direction: `cargo check`
//!   does not compile `#[cfg(test)]` **at all** (D39, measured), so a test
//!   module inside a gated file is not merely unexecuted, it is absent — a
//!   deliberate type error inside one left every leg green.
//! - For D29 the wasm leg sees *one* of the four drifts and calls the other
//!   three legal code: the `From` impls are exhaustive matches and exhaustive
//!   struct literals, so an **added** member fails to build — but a rename, a
//!   reorder or a retyped field compiles on both sides and silently changes what
//!   the boundary means.
//! - And where the boundary crosses a **plain JavaScript object** rather than a
//!   Rust type (`2.1a`), there is no `From` impl to be exhaustive: the shape is
//!   a hand-written TypeScript interface on one side and `Reflect::set` calls
//!   on the other, and `Reflect::set` takes any string. Every leg is green on a
//!   field the chrome reads as `undefined`.
//!
//! So all four legs of `scripts/task.sh done` pass on a file that contradicts
//! any of the three. That is the same shape as the `TOOL-6` shader typo: a green
//! gate over a broken rule.
//!
//! # Invariant 1: what is checked
//!
//! Every `*.rs` file under `crate/src`, minus `BOUNDARY_MODULES`, must not name
//! any of `FORBIDDEN` outside a comment — in **any** form: `use`, path-qualified
//! call, derive, or `cfg_attr` attribute. Comments are stripped first because
//! four modules legitimately *discuss* the boundary in prose (`geometry/mod.rs`,
//! `kernel/mod.rs`, `camera.rs` and `command/session.rs` all do), and a rule
//! that forbade describing the invariant would be self-defeating. String
//! literals are deliberately **not** stripped, so a `#[cfg(feature =
//! "wasm-bindgen")]` is still a finding.
//!
//! # `KNOWN` is empty, and that is the interesting part
//!
//! `TOOL-12` landed this detector over a tree that was already red: `camera.rs`
//! annotated `Projection` and `StandardView` with a `cfg_attr`-gated
//! `wasm_bindgen`, and fixing it changed an exported API, which `TOOL-12` was
//! not authorised to decide. `PLAN.md` offered two ways to ship a detector in
//! that state and this file took the second: **the violation was frozen in
//! `KNOWN`, asserted exactly, rather than the test being `#[ignore]`d.**
//!
//! That choice is why the entry is gone rather than still here. An `#[ignore]`d
//! test is not run by `cargo test`, so `done` and CI would have stayed green on
//! a file contradicting the invariant — the exact property `TOOL-12` existed to
//! end, preserved in a new file that looked like it fixed it. A frozen entry
//! instead kept the detector **live**, made the count movable only on purpose,
//! and — because the assertion runs in both directions — turned removing the
//! `cfg_attr` into a failure whose message said to delete the entry. `0.7b` did
//! exactly that under **D29**: the enums keep plain Rust definitions in
//! `camera.rs` and gained `wasm_bindgen` mirrors at the boundary, converting
//! with `From` both ways.
//!
//! So the list is retained at length zero rather than deleted with its
//! machinery. An empty `KNOWN` states that the invariant currently holds with no
//! exceptions, which is a stronger claim than a file that never had a way to
//! record one — and the next agent who must leave a violation in place has the
//! mechanism, and the rule that an entry names an owner, already written.
//!
//! `TOOL-23` needed none: it landed over a clean tree, and its check has no
//! exception list at all. If one is ever needed it should be a second `KNOWN`,
//! written to the rules above, and not a widening of the rule to accommodate it.
//!
//! # Invariant 2: what is checked, and what is deliberately not
//!
//! The unit is the **exported signature**: a `#[wasm_bindgen]` free function, a
//! `pub` method of a `#[wasm_bindgen] impl`, or a `pub` field of a
//! `#[wasm_bindgen] struct` (which generates a getter and a setter, so it is a
//! signature too). If one names `f32` — as a parameter, a return type, an
//! element of a slice, or on a continuation line of a signature that wrapped —
//! the test fails.
//!
//! **It is not a scan of the file for `f32`, and that is the whole design.**
//! `wasm_api/draw.rs` — a file this check does read, being in
//! `BOUNDARY_MODULES` — holds `RUBBER_BAND_COLOR: [f32; 4]`, three more colour
//! constants like it, and `fn axis_color(axis: Axis) -> [f32; 4]`, all f32
//! because a colour is uploaded to the GPU in `ObjectData`. Those are the
//! *correct* side of invariant 2 — f32 belongs at the GPU — and a blanket scan
//! that fired on them would be a gate that cries wolf about the thing the
//! invariant explicitly permits, which is how a gate gets deleted by the first
//! agent it annoys. Scoping to exported signatures excludes them **by
//! construction** rather than by exception: a private `const` and a private
//! `fn` are not exported signatures, so they are never candidates.
//!
//! (The worked example this paragraph used to give — `DEFAULT_COLOR` and a
//! per-object `color` field — moved to `crate/src/geometry/draw.rs` and
//! `crate/src/uniforms.rs` under `TOOL-56`, into a package this scan does not
//! read at all. The check never depended on it; the *argument* did, and an
//! argument over a file with no f32 in it cannot be checked by the next reader
//! who wants to change the scope. Cite something the scan reads.)
//!
//! The evidence this exists at all is a duration, not an opinion.
//! `add_extrusion` took `&[f32]` from `0.7` (2026-08-05) until `0.7c` widened it
//! (2026-08-07). For those two days every automated gate was green while
//! `PLAN.md` called it the repo's one live breach of a non-negotiable invariant.
//! It was found by a human reading the file. That exact signature is a fixture
//! below, so the claim "this would have caught it" is measured rather than
//! asserted. The export itself is gone — `2.13` deleted the three creation
//! calls with the panel cards that drove them — so the *real-tree* half of that
//! proof now narrows `zoom`'s `amount` instead; the fixture keeps the original
//! signature verbatim.
//!
//! What the check cannot see, stated so nobody assumes otherwise: an `f32`
//! reached through a type alias, or an export generated by a macro. Both would
//! need a resolver rather than a reader. A type alias to `f32` in an exported
//! signature is the realistic one; there is none today.
//!
//! # D40: a test in a gated module is not slow to run, it does not exist
//!
//! Invariant 1 says a pure module may not name the GPU stack. D40 is its
//! converse — a gated module holds only code that genuinely names that stack,
//! and never a test — and it exists because of a measurement, not a preference.
//! D39 injected `fn deliberate_type_error() -> u32 { "not a u32" }` into
//! `scene.rs`'s test module and watched `cargo test`, `cargo check
//! --target wasm32-unknown-unknown` and every `done` leg stay green. Seven
//! tests were in that state; `2.1b` moved them to
//! `crate/src/geometry/objects.rs` by hand. Nothing prevented the eighth.
//!
//! Two checks, because the first is only true and the second is what makes it
//! **complete**:
//!
//! 1. `no_gated_module_holds_a_test` — no file in `BOUNDARY_MODULES` carries a
//!    `#[cfg(test)]` item or a `#[test]` function.
//! 2. `boundary_modules_are_exactly_the_modules_lib_rs_gates` — the constant is
//!    the set of modules `lib.rs` gates, read from `lib.rs` as text. The gate is
//!    written on the `mod` line in `lib.rs` and *not* inside the gated file, so
//!    a fourth gated module added tomorrow is invisible to check 1 on its own.
//!    That is the same completeness argument invariant 2 makes below, in the
//!    same single constant.
//!
//! **`#[test]` is checked as well as `#[cfg(test)]`, and that is not scope
//! creep.** A bare `#[test] fn` in a gated module is the identical defect with
//! the wrapper removed — it compiles nowhere and runs nowhere — so checking only
//! the `#[cfg(test)]` spelling would leave the shorter way of writing the same
//! mistake undetected. Neither attribute has a legitimate use in a gated
//! module, so this fires only on genuinely dead test code.
//!
//! What it does not do: it does not read `#[cfg(not(test))]` as a test (that
//! item compiles in ordinary builds), and it does not read a `feature = "test"`
//! gate as one — literals are blanked for this check, so a feature that happens
//! to be named `test` is not the `test` cfg. Both have fixtures below.
//!
//! One limit, stated so nobody assumes otherwise: an attribute is recognised
//! where it **begins a line**, so a `#[test]` written mid-line inside a
//! function body is not seen. `cargo fmt --check` is a `done` leg and puts
//! attributes on their own line, and the module case is caught by its
//! `#[cfg(test)]` regardless — so the gap needs a hand-formatted file to reach
//! and closing it would mean lexing item positions rather than reading lines.
//!
//! # D29's bill: a mirror is a second copy of a type, and copies drift
//!
//! The three checks above police what invariant 1 forbids. This one polices
//! what it *costs*. A pure type that must cross to JavaScript cannot carry
//! `wasm_bindgen`, so **D29** keeps the plain definition in the kernel and puts
//! an annotated mirror in `wasm_api/mirrors.rs` with `From` written by hand in both
//! directions. That is a deliberate duplication, and D29 wrote its price down
//! rather than hoping: *"nothing checks that a pure type and its mirror have not
//! drifted"*, with the check deferred until there were two instances to justify
//! it (`PLAN.md`, `0.7b`). `1.3` mirrored `PromptState`, `Mode` and `Key`, `3.4`
//! added `SnapKind`, and `F5b` mirrored the two DXF option enums, so there are
//! now eight.
//!
//! That count is worth stating because it went wrong in both of the ways it
//! can. `1.3` mirrored three types and listed two, so `Key` was named in this
//! paragraph and missing from `MIRRORS` — the prose and the constant disagreeing
//! about what is mirrored is exactly what the constant's doc comment says must
//! not happen. And `F5b` does not own this file, so its two mirrors could not be
//! registered by the session that wrote them at all. `TOOL-62` added all three
//! rows. **The constant is the authority, not this paragraph**: it is what runs,
//! and a mirror that is not a row in it is not checked by anything.
//!
//! **The compiler sees exactly one of the four ways a mirror drifts.** The
//! `From` impls are exhaustive — matches with no wildcard arm, struct literals
//! with no `..` rest — so *adding* a variant or a field to the kernel type is a
//! build failure at the boundary. That is why they are written that way and
//! must stay that way. The other three are silent on both targets:
//!
//! | Drift | Compiler | Here |
//! | --- | --- | --- |
//! | a member added to the pure type | build error | reported |
//! | a member **renamed** on one side | silent | reported |
//! | two members **reordered** on one side | silent | reported |
//! | a field **retyped** on one side | silent, whenever the new type still converts | reported |
//!
//! The reorder is the one worth naming, because nothing about it looks like a
//! mistake: `wasm-bindgen` exports a C-like enum as its **discriminants**, so
//! `Toolbar.svelte` sends `Projection.Orthographic` as the number `1`. Swapping
//! two variants in the kernel enum changes what every existing JavaScript call
//! means, with no error anywhere and no line of TypeScript touched.
//!
//! What is compared is the **member list**: names, order, and — for a struct —
//! field types, after the mirror's own renames are undone. What is deliberately
//! not compared is anything else about the two declarations, because a mirror is
//! *allowed* to differ elsewhere and does: it carries `#[wasm_bindgen]`, its
//! derives are its own, and its name may change (`Mode` is a poor export in a
//! flat JavaScript namespace, so it crosses as `PromptMode`). Every such rename
//! is a line in `MIRRORS` or `MIRROR_TYPE_RENAMES` — something someone wrote
//! down, not a difference the checker learned to overlook.
//!
//! # Why one file, and why invariant 1 is what makes invariant 2 complete
//!
//! `TOOL-23` had to choose between a second file under `crate/tests/` and a
//! second checker here, and record the choice rather than take it silently. It
//! took the second, for three reasons in ascending order of weight:
//!
//! 1. `crate/tests/` is declared by `SETUP-3`, so a new file there is a
//!    task-graph change and not a mid-session judgement call (D31).
//! 2. The two checks share the tree walk, the comment stripper and the
//!    identifier-boundary matching. A second file would fork `strip_comments`,
//!    and a comment lexer maintained twice drifts.
//! 3. **The scan is complete only because invariant 1 holds.** Invariant 2's
//!    check reads `BOUNDARY_MODULES` and nothing else, and that is sound
//!    precisely because the test above it proves no other module in `crate/src`
//!    may so much as *name* `wasm_bindgen` — so no other module can carry an
//!    export for this one to miss. The two checks are one argument, and putting
//!    them in one file is what keeps the second half from being read as an
//!    arbitrary allow-list.
//!
//! `TOOL-29` added the third and fourth checks under the same three reasons and
//! did not re-litigate them: `crate/tests/` is `SETUP-3`'s to add files to, the
//! comment stripper is shared, and D40's checks read `BOUNDARY_MODULES` too —
//! which is the point, since a boundary that disagreed with itself between two
//! files is the failure all of this is guarding against. `1.3` added the fifth
//! for the same three, and for a fourth of its own: the mirror check reads
//! the boundary on one side and a pure module on the other, so it is an
//! argument *about* the boundary in both directions and belongs where the
//! boundary is defined. It is why `1.3`'s `files:` column was widened to include
//! this file (user-directed, 2026-08-08) — a new file under `crate/tests/` would
//! have been the D31 violation reason 1 names.
//!
//! That third point is also the D12 answer for `SETUP-3`, which splits the crate
//! and may add a second module with exported signatures: both checks take their
//! file list from the single `BOUNDARY_MODULES` constant, so adding the new
//! boundary module there extends the export scan in the same edit — and the
//! completeness argument survives, because it depends on the constant being the
//! same one for both.
//!
//! No new dependencies: reading `src/**/*.rs` with `std::fs` and matching
//! strings is the whole job. `syn` would be a parser standing in for a grep —
//! and the export scanner below is deliberately a line scanner with brace
//! tracking, not a parser, for the same reason.

use std::path::{Path, PathBuf};

/// Resolved at RUNTIME, never baked at compile time (D75). The workspaces
/// share one build cache, and cargo reuses a content-identical test binary
/// across worktrees -- so a compile-time `env!("CARGO_MANIFEST_DIR")` carries
/// whichever tree happened to build first, a path that may since have been
/// removed (measured: the first two real workspaces left this binary pointing
/// into a deleted `../aurora-work/1.7`). Cargo sets the same variable in the
/// test process's ENVIRONMENT, per invocation, so the running tree answers;
/// the compile-time value is only the fallback for a binary run bare.
fn manifest_dir() -> String {
    std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_string())
}

/// The kernel package's source tree — the tree invariant 1 is *about*. The
/// environment variable rather than a relative path, so the test does not
/// depend on the working directory either.
fn src_dir() -> String {
    format!("{}/src", manifest_dir())
}

/// The boundary package's source tree (`SETUP-3`): `renderer.rs`, `scene.rs`,
/// `wasm_api/` and the WGSL are `aurora-wasm` now, a sibling member of the
/// workspace rather than a `cfg`-gated corner of this one.
///
/// **This file stays in the kernel's tests and reaches across**, rather than
/// splitting in two. Every check here compares the two sides of one boundary —
/// a pure type against its mirror, a gated module against the constant that
/// lists it — so a copy in each package would be two half-checks that cannot
/// see what they are comparing against. Reaching across a package boundary to
/// *read source text* costs nothing: nothing here links `aurora-wasm`, which is
/// exactly why the host build of that package can stay empty.
fn boundary_dir() -> String {
    format!("{}/../crate-wasm/src", manifest_dir())
}

/// The two manifests the split turned into the enforcement (`SETUP-3`).
fn kernel_manifest() -> String {
    format!("{}/Cargo.toml", manifest_dir())
}

fn boundary_manifest() -> String {
    format!("{}/../crate-wasm/Cargo.toml", manifest_dir())
}

/// The modules invariant 1 names as the GPU/DOM boundary, relative to
/// [`boundary_dir`]. These are the files that may name the GPU stack, and all
/// three modules are `#[cfg(target_arch = "wasm32")]` in that package's
/// `lib.rs`.
///
/// **Read by every check in this file, in opposite directions**, which is why
/// there is one constant and not three. Invariant 2 scans *only* these files,
/// for exported signatures; D40 scans *only* these files, for tests; and the
/// D29 mirror check reads them as one text. So a module added here gains the
/// export and test scans in one edit, and the checks can never disagree about
/// where the boundary is.
///
/// It is not maintained by hand either:
/// `boundary_modules_are_exactly_the_modules_lib_rs_gates` asserts this list is
/// the set of modules `crate-wasm/src/lib.rs` gates to `wasm32`, so a module
/// gated there and forgotten here is a failure rather than a silent gap.
///
/// **`SETUP-3` did what the note here said it would**, and the shape of the
/// change is worth keeping: the list is no longer an *allow-list*. Invariant 1's
/// scan runs over the kernel package with **nothing** allowed, because the
/// boundary is not in that package any more — a manifest that cannot name
/// `wasm-bindgen` is what exempts these files now. What a manifest cannot do is
/// stop a `cfg_attr` on a re-exported type, an `f32` in an exported signature,
/// or a test written where nothing compiles it, so the constant kept the other
/// three jobs and the checks that read it are unchanged.
///
/// **A gated module may be a directory, and then every file under it is
/// listed** (`TOOL-64`). `lib.rs` gates the module, not the file, so the ten
/// files under `wasm_api/` are one boundary in exactly the sense every check
/// here means: each may name the GPU stack, each is scanned for an exported
/// `f32`, and none may hold a test. Listing only `wasm_api/mod.rs` would exempt
/// nothing and scan nothing in the other nine — the silent hole the test below
/// exists to make loud, which is why that test expands a gated directory to its
/// files and compares the whole set against this constant.
const BOUNDARY_MODULES: [&str; 16] = [
    "renderer.rs",
    "scene.rs",
    "wasm_api/app.rs",
    "wasm_api/commands.rs",
    "wasm_api/cplane.rs",
    "wasm_api/document.rs",
    "wasm_api/draw.rs",
    "wasm_api/export.rs",
    "wasm_api/gumball.rs",
    "wasm_api/mirrors.rs",
    "wasm_api/mod.rs",
    "wasm_api/objects.rs",
    "wasm_api/perf.rs",
    "wasm_api/pointer.rs",
    "wasm_api/section_view.rs",
    "wasm_api/view.rs",
];

/// The directory the JS boundary lives in, with its trailing separator — the
/// prefix [`wasm_api_source`] selects on.
const WASM_API_DIR: &str = "wasm_api/";

/// The names a pure module may not use. Both spellings of each crate are
/// listed: Rust code says `wasm_bindgen`, but a manifest key, a feature gate or
/// a `#[cfg(feature = "...")]` string says `wasm-bindgen`, and the hyphenated
/// form inside a string literal is exactly the case that survives comment
/// stripping.
const FORBIDDEN: [&str; 5] = ["wgpu", "wasm_bindgen", "wasm-bindgen", "web_sys", "web-sys"];

/// A violation that exists today, is not this row's to fix, and is asserted
/// **exactly** so that the total can only change on purpose.
struct KnownViolation {
    /// Path relative to `SRC_DIR`, with `/` separators.
    file: &'static str,
    /// The offending source line, trimmed. A literal rather than a line number
    /// (D24): `camera.rs` will shift lines and this must not go stale when it
    /// does.
    line: &'static str,
    /// How many times that line appears. Not "at least": a fifth copy is a new
    /// violation even though it is a familiar one.
    count: usize,
    /// Why it is here and who owns removing it.
    why: &'static str,
}

/// Every violation known to exist. **Empty since `0.7b` (D29, 2026-08-07)**,
/// which cleared the one entry this list shipped with — `camera.rs`'s two
/// `cfg_attr`-gated `wasm_bindgen` attributes — by mirroring `Projection` and
/// `StandardView` in `wasm_api/mirrors.rs`.
///
/// **Adding a row here is a decision, not a workaround.** The point of the
/// list is that it is short and that every entry names an owner; a new entry
/// means someone chose to leave the invariant broken, and the review is the
/// `PLAN.md` note that has to accompany it. An empty list is the state to
/// return to, not a state to grow away from.
const KNOWN: [KnownViolation; 0] = [];

/// One line of one file that names something in `FORBIDDEN`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    /// Path relative to `SRC_DIR`, with `/` separators.
    file: String,
    /// 1-based, for a human reading the failure. Never used to *match* a known
    /// violation — see `KnownViolation::line`.
    line_number: usize,
    /// The source line, trimmed.
    text: String,
    /// Which names matched, in `FORBIDDEN` order.
    names: Vec<&'static str>,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{} names {} -- {}",
            self.file,
            self.line_number,
            self.names.join(", "),
            self.text
        )
    }
}

// ---------------------------------------------------------------------------
// Source scanning
// ---------------------------------------------------------------------------

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn find_from(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= haystack.len() || needle.len() > haystack.len() - from {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Which `FORBIDDEN` names a line contains, as whole identifiers.
///
/// The boundary is checked on the **left only**. `use_wgpu` is a field name and
/// not a dependency, so requiring a non-identifier byte before the match
/// suppresses it; but `wgpu_types` and `wasm_bindgen_futures` are real crates,
/// so requiring one *after* the match would let the two most likely siblings of
/// each forbidden name through. Missing those is the expensive error, and a
/// gate that reports a suspicious identifier is cheap to read.
fn names_in(line: &str) -> Vec<&'static str> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    for needle in FORBIDDEN {
        let mut at = 0;
        while let Some(pos) = find_from(bytes, needle.as_bytes(), at) {
            if pos == 0 || !is_ident_byte(bytes[pos - 1]) {
                found.push(needle);
                break;
            }
            at = pos + 1;
        }
    }
    found
}

/// What [`strip`] does with the *contents* of a string or character literal.
///
/// The two checks want opposite things, and both are deliberate:
///
/// * `Keep` — invariant 1's scan. A `#[cfg(feature = "wasm-bindgen")]` is a
///   dependency written inside a literal, so blanking literals would hide the
///   one form of the violation that survives comment stripping.
/// * `Blank` — invariant 2's scan, which counts braces to know where an `impl`
///   block ends. A `format!("dropping {}")` or a `'{'` would desynchronise that
///   count, and every item after it would be attributed to the wrong block.
///   Nothing about an exported signature can hide in a literal, so there is
///   nothing to lose.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Literals {
    Keep,
    Blank,
}

/// Replace every comment with spaces, preserving byte length and line breaks so
/// reported line numbers still point at the real line.
fn strip_comments(source: &str) -> String {
    strip(source, Literals::Keep)
}

/// [`strip_comments`], and literal contents blanked as well.
fn strip_comments_and_literals(source: &str) -> String {
    strip(source, Literals::Blank)
}

/// Replace every comment with spaces, preserving byte length and line breaks so
/// reported line numbers still point at the real line.
///
/// This is a comment lexer, not a Rust parser: it tracks string, raw string and
/// character literals only so far as is needed to know that a `//` inside
/// `"http://x"` does not start a comment. Whether their contents survive is the
/// caller's choice — see [`Literals`].
///
/// Where a construct is ambiguous the code resolves it toward **scanning more
/// text, not less** (a `'` that might be a lifetime is treated as a lifetime, so
/// what follows stays visible). That biases the gate toward a false positive,
/// which someone reads, over a false negative, which nobody sees.
fn strip(source: &str, literals: Literals) -> String {
    let src = source.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(src.len());
    let mut i = 0;

    // Blank out `src[i..end]`, keeping newlines so line numbering survives.
    fn blank(out: &mut Vec<u8>, src: &[u8], range: std::ops::Range<usize>) {
        for &b in &src[range] {
            out.push(if b == b'\n' { b'\n' } else { b' ' });
        }
    }

    // A literal: copied verbatim or blanked, per the caller's choice. Blanking
    // still preserves length and newlines, so a multi-line raw string does not
    // shift the line numbers of everything after it.
    fn emit(out: &mut Vec<u8>, src: &[u8], range: std::ops::Range<usize>, literals: Literals) {
        match literals {
            Literals::Keep => out.extend_from_slice(&src[range]),
            Literals::Blank => blank(out, src, range),
        }
    }

    while i < src.len() {
        // Line comment, including `///` and `//!`.
        if src[i] == b'/' && src.get(i + 1) == Some(&b'/') {
            let end = find_from(src, b"\n", i).unwrap_or(src.len());
            blank(&mut out, src, i..end);
            i = end;
            continue;
        }

        // Block comment. Rust nests them, so count depth rather than stopping
        // at the first `*/`.
        if src[i] == b'/' && src.get(i + 1) == Some(&b'*') {
            let start = i;
            let mut depth = 0usize;
            while i < src.len() {
                if src[i] == b'/' && src.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                } else if src[i] == b'*' && src.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            blank(&mut out, src, start..i);
            continue;
        }

        // Raw string: `r"..."`, `r#"..."#`, `br##"..."##`. Copied verbatim.
        if src[i] == b'r' || (src[i] == b'b' && src.get(i + 1) == Some(&b'r')) {
            let r = if src[i] == b'b' { i + 1 } else { i };
            let mut h = r + 1;
            while src.get(h) == Some(&b'#') {
                h += 1;
            }
            let hashes = h - (r + 1);
            let opens_raw = src.get(h) == Some(&b'"') && (i == 0 || !is_ident_byte(src[i - 1]));
            if opens_raw {
                let mut close = String::from("\"");
                close.push_str(&"#".repeat(hashes));
                let end =
                    find_from(src, close.as_bytes(), h + 1).map_or(src.len(), |p| p + close.len());
                emit(&mut out, src, i..end, literals);
                i = end;
                continue;
            }
        }

        // Ordinary string. `\"` does not end it.
        if src[i] == b'"' {
            let start = i;
            i += 1;
            while i < src.len() {
                match src[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            i = i.min(src.len());
            emit(&mut out, src, start..i, literals);
            continue;
        }

        // Character literal, distinguished from a lifetime. `'\n'` and `'a'`
        // are literals; `'a` in `Foo<'a>` is not. Anything unrecognised falls
        // through as a lifetime tick, which only ever exposes more text.
        if src[i] == b'\'' {
            let escaped = src.get(i + 1) == Some(&b'\\');
            let one_char = src.get(i + 2) == Some(&b'\'') && !escaped;
            if escaped {
                let start = i;
                i += 2; // the backslash and whatever it escapes
                while i < src.len() && src[i] != b'\'' {
                    i += 1;
                }
                i = (i + 1).min(src.len());
                emit(&mut out, src, start..i, literals);
                continue;
            }
            if one_char {
                emit(&mut out, src, i..i + 3, literals);
                i += 3;
                continue;
            }
        }

        out.push(src[i]);
        i += 1;
    }

    String::from_utf8(out).expect("blanking ASCII comment bytes preserves UTF-8")
}

/// Every `*.rs` file under `root`, as paths relative to it with `/`
/// separators, sorted so failures report in a stable order.
///
/// The tree is walked rather than listed, so a module added tomorrow is covered
/// without anyone remembering to add it here.
///
/// The root is a parameter since `SETUP-3`: there are two source trees now, and
/// the scanner is pointed at the kernel's by the gate and at the boundary's by
/// the test that proves the scanner is not vacuous.
fn rust_sources(root: &str) -> Vec<String> {
    let root = PathBuf::from(root);
    let mut stack = vec![root.clone()];
    let mut files = Vec::new();

    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries {
            let path = entry.expect("cannot read a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(relative(&root, &path));
            }
        }
    }

    files.sort();
    files
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .expect("every scanned path is under SRC_DIR")
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Scan a source tree, skipping `allowed`. Taking the allow-list as a parameter
/// is what lets `emptying_the_allow_list_finds_the_gpu_modules` prove the
/// scanner can see anything at all — it now points the same scanner at the
/// boundary package, where the GPU stack is written.
fn scan(root: &str, allowed: &[&str]) -> Vec<Finding> {
    let root = PathBuf::from(root);
    let mut findings = Vec::new();

    for file in rust_sources(root.to_str().expect("a UTF-8 source root")) {
        if allowed.contains(&file.as_str()) {
            continue;
        }
        let path = root.join(&file);
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));

        for (index, line) in strip_comments(&source).lines().enumerate() {
            let names = names_in(line);
            if !names.is_empty() {
                findings.push(Finding {
                    file: file.clone(),
                    line_number: index + 1,
                    // The stripped line, not the original: a comment on the same
                    // line as the code would otherwise reappear in the message
                    // and in `KNOWN`.
                    text: line.trim().to_string(),
                    names,
                });
            }
        }
    }

    findings.sort();
    findings
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn no_pure_module_names_the_gpu_or_dom_stack() {
    // **Nothing is allowed**, and that is `SETUP-3`'s whole result stated in one
    // argument: the files this list used to exempt are a different package now,
    // and this one's manifest has no way to reach what they name.
    let findings = scan(&src_dir(), &[]);

    // Every known violation must still be present, exactly as often as
    // recorded. Fewer means someone fixed it and this list is now lying about
    // the tree; more means the violation spread.
    let mut accounted = 0usize;
    for known in &KNOWN {
        let seen = findings
            .iter()
            .filter(|f| f.file == known.file && f.text == known.line)
            .count();
        accounted += seen;

        assert!(
            seen > 0,
            "`{}` no longer contains `{}`.\n\n\
             If that is because the violation was fixed: delete this entry from \
             `KNOWN` in crate/tests/purity.rs and the gate goes green with one \
             fewer exception. If the line merely moved or was reworded, update \
             the entry -- do not widen it.\n\n\
             Why it was recorded: {}",
            known.file,
            known.line,
            known.why
        );
        assert_eq!(
            seen, known.count,
            "`{}` contains `{}` {seen} times, but `KNOWN` records {}.\n\n\
             A new copy of a known violation is still a new violation. Do not \
             raise the count to make this pass unless the increase was a \
             deliberate, recorded decision.\n\n\
             Why it was recorded: {}",
            known.file, known.line, known.count, known.why
        );
    }

    let new: Vec<&Finding> = findings
        .iter()
        .filter(|f| !KNOWN.iter().any(|k| k.file == f.file && k.line == f.text))
        .collect();

    assert!(
        new.is_empty(),
        "invariant 1 violated -- {} line(s) of the kernel package name the GPU \
         or DOM stack:\n\n{}\n\n\
         NOTHING in crate/src may name {:?}: since `SETUP-3` the boundary is a \
         separate package (`aurora-wasm`, in crate-wasm/), and this package's \
         manifest does not have the dependency. So a line like these does not \
         compile -- unless it is inside a comment, a string or a `cfg_attr` \
         whose target is never built, which is exactly what this scan reads and \
         no compiler does.\n\n\
         The fix is to move the type across the boundary -- \
         `command/session.rs` and its mirror in `wasm_api/mirrors.rs` are the \
         worked \
         example -- not to add an entry to `KNOWN`.",
        new.len(),
        new.iter()
            .map(|f| format!("  {f}"))
            .collect::<Vec<_>>()
            .join("\n"),
        FORBIDDEN,
    );

    // Anti-vacuity for `KNOWN` itself: the loop above proves each entry is
    // present, this proves nothing else was quietly swallowed by matching two
    // entries at once.
    let expected: usize = KNOWN.iter().map(|k| k.count).sum();
    assert_eq!(
        accounted, expected,
        "the `KNOWN` list matched {accounted} findings but claims {expected}"
    );
}

// ---------------------------------------------------------------------------
// Tests of the gate itself
//
// A source-text check that silently matches nothing passes forever. `TOOL-2`
// shipped exactly that way once, so the scanner is measured here rather than
// trusted.
// ---------------------------------------------------------------------------

/// Everything outside a `#` comment, line by line, for a TOML manifest.
///
/// Deliberately not a TOML parser (no new dependency, D22, and none is
/// warranted): the only construct that could fool this is a `#` inside a quoted
/// string, and a *false* finding there is a manifest naming the crate in a
/// string, which is a finding anyway. The direction that matters cannot be
/// fooled: nothing outside a comment is dropped.
fn strip_toml_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| match line.find('#') {
            Some(at) => &line[..at],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_kernel_manifest_cannot_name_the_gpu_or_dom_stack() {
    // `SETUP-3`'s structural claim, as the one-line check it reduces to. Before
    // the split this could not be written: `crate/Cargo.toml` named wgpu and
    // wasm-bindgen in a `[target.'cfg(target_arch = "wasm32")'.dependencies]`
    // block, so the GPU stack was a `cfg` away from every pure module and only
    // the source scan above stood between the invariant and a `cfg_attr` (which
    // is exactly the violation it caught, D29).
    //
    // The manifest is now the enforcement and this test is its witness: it is
    // not what makes the invariant hold -- the compiler does that, since a name
    // that is not a dependency does not resolve -- it is what makes a silent
    // *re-addition* loud. Someone adding `wasm-bindgen = "0.2"` here to make one
    // annotation compile would otherwise take the whole boundary back with it,
    // and no other gate in the repo would say a word.
    let manifest = std::fs::read_to_string(kernel_manifest())
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", kernel_manifest()));
    let mut named = Vec::new();
    for (index, line) in strip_toml_comments(&manifest).lines().enumerate() {
        for name in names_in(line) {
            named.push(format!("  {}:{} {}", "crate/Cargo.toml", index + 1, name));
        }
    }

    assert!(
        named.is_empty(),
        "the kernel's manifest names the GPU or DOM stack:\n\n{}\n\n\
         `aurora-kernel` is the pure package (AGENTS.md invariant 1). A \
         dependency here is not a smaller version of the violation the source \
         scan looks for -- it is what makes that violation compilable again, in \
         every module at once. The boundary is `aurora-wasm`, in crate-wasm/, \
         and the type that needs the annotation belongs there with a mirror \
         here (D29).",
        named.join("\n")
    );

    // Anti-vacuity, and the only honest way to have it: the SAME reader over
    // the boundary's manifest must find the names, or this test proves nothing
    // about manifests -- only that `names_in` was handed something it could not
    // read.
    let boundary = std::fs::read_to_string(boundary_manifest())
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", boundary_manifest()));
    let found: Vec<&str> = strip_toml_comments(&boundary)
        .lines()
        .flat_map(names_in)
        .collect();
    for expected in ["wgpu", "wasm-bindgen", "web-sys"] {
        assert!(
            found.contains(&expected),
            "the boundary manifest does not name `{expected}` outside a \
             comment, so the reader above is not reading a manifest it can \
             see anything in: {found:?}"
        );
    }
}

#[test]
fn emptying_the_allow_list_finds_the_gpu_modules() {
    // The check `PLAN.md` asked for by name: with nothing allowed, the modules
    // that hold the GPU stack must light up. If this passes with an empty
    // allow-list producing no findings, the gate above is vacuous and proves
    // nothing.
    //
    // It is pointed at the BOUNDARY package since `SETUP-3`, because that is
    // where those modules now live -- and the gate above runs with an empty
    // allow-list too, so this is no longer a different *call*, only a different
    // tree. That makes it a sharper test than it was: the scanner is shown
    // finding real `wgpu` and `wasm_bindgen` lines in real files on the same
    // run in which it reports none in the kernel.
    let findings = scan(&boundary_dir(), &[]);
    let lit: Vec<&str> = BOUNDARY_MODULES
        .iter()
        .copied()
        .filter(|module| findings.iter().any(|f| f.file == *module))
        .collect();

    // **Not every boundary file, and that is not a weakening** (`TOOL-64`). A
    // module inside the boundary may reach the stack only *through* a sibling:
    // `wasm_api/draw.rs` writes to `scene`, which is where `wgpu` is named, and
    // names nothing forbidden itself. It is still gated, still barred from
    // holding a test, and still scanned for an exported `f32` -- it is simply
    // not evidence about this scanner. What is evidence is the two modules the
    // stack is written in, plus the JS boundary, which cannot exist without
    // naming `wasm_bindgen` somewhere.
    for module in ["renderer.rs", "scene.rs"] {
        assert!(
            lit.contains(&module),
            "with an empty allow-list, `{module}` produced no findings -- the \
             scanner is not reading the GPU stack it exists to detect, so the \
             real gate is vacuous"
        );
    }
    assert!(
        lit.iter().any(|module| module.starts_with(WASM_API_DIR)),
        "with an empty allow-list, no module under `{WASM_API_DIR}` produced a \
         finding -- the JS boundary names `wasm_bindgen` by construction, so \
         the scanner is not reading it and the real gate is vacuous"
    );
}

#[test]
fn the_scan_reads_the_whole_tree() {
    let files = rust_sources(&src_dir());

    assert!(
        files.len() > 20,
        "found only {} .rs files under {} -- the walk is not descending \
         into subdirectories",
        files.len(),
        src_dir()
    );
    for expected in ["lib.rs", "camera.rs", "kernel/tol.rs", "kernel/topo/mod.rs"] {
        assert!(
            files.iter().any(|f| f == expected),
            "`{expected}` is not in the scanned set: {files:?}"
        );
    }

    // The other tree, walked by the same function: the boundary package is not
    // a file list here, and a walk that returned nothing there would make
    // `emptying_the_allow_list_finds_the_gpu_modules` pass by reading nothing.
    let boundary = rust_sources(&boundary_dir());
    for expected in ["lib.rs", "renderer.rs", "scene.rs", "wasm_api/mod.rs"] {
        assert!(
            boundary.iter().any(|f| f == expected),
            "`{expected}` is not in the scanned set of the boundary package: \
             {boundary:?}"
        );
    }
}

#[test]
fn comments_are_stripped_and_code_is_not() {
    // The four modules that discuss the boundary in prose must not be findings;
    // these are the exact shapes they use.
    let prose = "\
//! Nothing here may depend on `wgpu`, `wasm-bindgen` or `web-sys`.
/// The `wasm_bindgen` mirror in `wasm_api/mirrors.rs` is a field-by-field copy.
// plain comment naming web_sys
/* block comment naming wgpu */
/* nested /* wgpu */ still a comment */
";
    for line in strip_comments(prose).lines() {
        assert!(
            names_in(line).is_empty(),
            "comment text leaked through the stripper: {line:?}"
        );
    }

    // Line numbering must survive stripping, or every finding points at the
    // wrong line.
    assert_eq!(strip_comments(prose).lines().count(), 5);

    // Code in every form the invariant names.
    for code in [
        "use wgpu::Device;",
        "#[cfg_attr(target_arch = \"wasm32\", wasm_bindgen::prelude::wasm_bindgen)]",
        "#[derive(wasm_bindgen::prelude::wasm_bindgen)]",
        "    let w = web_sys::window();",
        "#[cfg(feature = \"wasm-bindgen\")]",
        "use wasm_bindgen_futures::spawn_local;",
    ] {
        let stripped = strip_comments(code);
        assert!(
            !names_in(&stripped).is_empty(),
            "not detected as a violation: {code:?}"
        );
    }
}

#[test]
fn a_name_is_matched_as_an_identifier_not_a_substring() {
    // Left boundary: a forbidden name buried in a longer identifier is not a
    // dependency.
    assert!(names_in("let use_wgpu = false;").is_empty());
    assert!(names_in("struct NoWebSys;").is_empty());

    // ...but the crates that extend a forbidden name are.
    assert_eq!(names_in("use wgpu_types::Features;"), vec!["wgpu"]);

    // `wasm32` is a target name, not a crate, and appears all over `lib.rs`.
    assert!(names_in("#[cfg(target_arch = \"wasm32\")]").is_empty());

    // Both spellings, and a line naming two distinct crates.
    assert_eq!(
        names_in("wasm_bindgen and web-sys"),
        vec!["wasm_bindgen", "web-sys"]
    );
}

#[test]
fn literals_do_not_start_comments_and_are_still_scanned() {
    // A `//` inside a string must not blank the rest of the line, or a
    // violation after one becomes invisible.
    let line = r#"let url = "https://example.com"; use wgpu::Device;"#;
    assert_eq!(names_in(&strip_comments(line)), vec!["wgpu"]);

    // Same for an escaped quote, a raw string, and a character literal holding
    // a quote or a backslash -- each of which would desynchronise a stripper
    // that only counted `"`.
    for line in [
        r#"let s = "he said \"//\""; use wgpu::Device;"#,
        r##"let s = r#"a "//" b"#; use wgpu::Device;"##,
        r#"let q = '"'; use wgpu::Device;"#,
        r#"let b = '\\'; use wgpu::Device;"#,
    ] {
        assert_eq!(
            names_in(&strip_comments(line)),
            vec!["wgpu"],
            "stripper lost the code after a literal: {line:?}"
        );
    }

    // A lifetime is not a character literal; treating it as one would swallow
    // the code that follows.
    let lifetime = "fn f<'a>(x: &'a str) { use wgpu::Device; }";
    assert_eq!(names_in(&strip_comments(lifetime)), vec!["wgpu"]);

    // String contents are kept deliberately: a feature gate is a dependency.
    assert_eq!(
        names_in(&strip_comments(r#"#[cfg(feature = "web-sys")]"#)),
        vec!["web-sys"]
    );
}

#[test]
fn blanking_literals_keeps_the_line_count_and_hides_stray_braces() {
    // The property invariant 2's brace tracking depends on: a literal may
    // contain an unbalanced brace, and it must not be counted.
    let source = "let s = \"{{{\";\nlet c = '}';\n";
    let blanked = strip_comments_and_literals(source);

    assert_eq!(blanked.matches('{').count(), 0);
    assert_eq!(blanked.matches('}').count(), 0);
    assert_eq!(blanked.lines().count(), source.lines().count());
    assert_eq!(blanked.len(), source.len(), "blanking must preserve length");

    // A multi-line raw string is blanked without collapsing its newlines, or
    // every reported line number after one is wrong.
    let raw = "let s = r#\"a\nb\nc\"#;\nlet d = 1;\n";
    assert_eq!(
        strip_comments_and_literals(raw).lines().count(),
        raw.lines().count()
    );

    // ...and `Keep` still keeps them, which is what invariant 1 relies on.
    assert!(strip_comments(source).contains("{{{"));
}

// ---------------------------------------------------------------------------
// Invariant 2's boundary half: no exported signature narrows to f32 (`TOOL-23`)
//
// See the module header for why this lives in `purity.rs`, why the unit is the
// exported signature rather than the token `f32`, and why reading
// `BOUNDARY_MODULES` alone is complete.
// ---------------------------------------------------------------------------

/// One `#[wasm_bindgen]`-exported signature found in a boundary module.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Export {
    /// 1-based line where the signature begins — the `fn` or field line, not
    /// the attribute above it.
    line_number: usize,
    /// A label a human can find in the file: `fn create`, `Aurora::export_dxf`,
    /// `Handle.scale`.
    item: String,
    /// The signature, whitespace collapsed onto one line and the body dropped.
    ///
    /// One line **because signatures wrap.** `export_dxf` spans five lines in
    /// the boundary, so a per-line check would miss an `f32` on any of the
    /// four after the first — `TOOL-19`'s class of blind spot, avoided here by
    /// making the signature rather than the line the unit. There is a fixture
    /// for it below.
    text: String,
}

impl std::fmt::Display for Export {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "line {}: {} -- {}",
            self.line_number, self.item, self.text
        )
    }
}

/// The two kinds of `#[wasm_bindgen]` block whose *contents* are exported.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    /// `#[wasm_bindgen] impl Foo` — every `pub fn` inside is exported.
    Impl,
    /// `#[wasm_bindgen] pub struct Foo` — every `pub` field becomes a getter
    /// and a setter, which are signatures like any other.
    Struct,
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `text` names `f32` as a whole token.
///
/// **Both boundaries are closed here, unlike [`names_in`], and the difference is
/// deliberate.** `names_in` leaves the right boundary open because `wgpu_types`
/// and `wasm_bindgen_futures` are real crates and missing them is the expensive
/// error. `f32` is not a crate but a primitive *type name*: it is one exact
/// token, and `f32x4` or `f32_le` would be different types entirely. Leaving the
/// right boundary open there would buy nothing and cost a false positive, which
/// on this check is the failure mode that gets a gate deleted.
fn names_f32(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(pos) = find_from(bytes, b"f32", at) {
        let before = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let after = bytes.get(pos + 3).is_none_or(|b| !is_ident_byte(*b));
        if before && after {
            return true;
        }
        at = pos + 1;
    }
    false
}

/// `{` minus `}` on one already-cleaned line.
fn brace_delta(line: &str) -> i32 {
    line.chars()
        .map(|c| match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        })
        .sum()
}

/// The name of a `pub fn`, or `None` for anything `wasm-bindgen` would not
/// export.
///
/// `pub(crate)` and `pub(super)` are **not** exports: `wasm-bindgen` exports
/// only fully public items, so firing on a restricted one would be a false
/// positive about code that never crosses to JavaScript.
fn exported_fn_name(line: &str) -> Option<&str> {
    let mut rest = line.strip_prefix("pub ")?.trim_start();
    while let Some(next) = ["async ", "unsafe ", "const "]
        .iter()
        .find_map(|kw| rest.strip_prefix(*kw))
    {
        rest = next.trim_start();
    }
    let name = rest.strip_prefix("fn ")?.trim_start();
    let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
    (end > 0).then(|| &name[..end])
}

/// The type an `impl` block is for: `Aurora` from `impl Aurora {`, from
/// `impl<'a> Aurora<'a> {`, and from `impl Trait for Aurora {`.
fn impl_type(line: &str) -> Option<String> {
    let rest = line.strip_prefix("impl")?;
    if rest.starts_with(is_ident_char) {
        return None; // `implements_something()`, not an item.
    }
    let head = rest.split('{').next().unwrap_or(rest).trim();
    let last = head.split_whitespace().next_back()?;
    let name = last.split('<').next().unwrap_or(last);
    (!name.is_empty()).then(|| name.to_owned())
}

/// The name of a `pub struct`.
fn pub_struct_name(line: &str) -> Option<String> {
    let name = line.strip_prefix("pub struct ")?.trim_start();
    let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
    (end > 0).then(|| name[..end].to_owned())
}

/// A `pub name: Type` field, as `(name, type)`.
fn pub_field(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("pub ")?.trim_start();
    // A nested item is not a field.
    for keyword in [
        "fn ", "async ", "unsafe ", "const ", "struct ", "enum ", "type ", "mod ", "use ",
        "static ", "trait ", "impl ",
    ] {
        if rest.starts_with(keyword) {
            return None;
        }
    }
    let (name, ty) = rest.split_once(':')?;
    let name = name.trim();
    if name.is_empty() || !name.chars().all(is_ident_char) {
        return None;
    }
    let ty = ty.trim().trim_end_matches(',').trim();
    (!ty.is_empty()).then(|| (name.to_owned(), ty.to_owned()))
}

/// The signature starting at `lines[start]`, joined across the lines it wraps
/// onto and stopping at the body `{` or at `;`.
///
/// Parenthesis depth is tracked so the `{` of a body is told apart from
/// anything inside the parameter list. The 64-line cap is a guard against a
/// malformed file turning this into a whole-file read, not a real limit: the
/// longest signature in the tree is five lines.
fn signature_from(lines: &[&str], start: usize) -> String {
    let mut text = String::new();
    let mut paren = 0i32;

    'lines: for line in lines.iter().skip(start).take(64) {
        for ch in line.chars() {
            match ch {
                '(' => paren += 1,
                ')' => paren -= 1,
                '{' | ';' if paren == 0 => break 'lines,
                _ => {}
            }
            text.push(ch);
        }
        text.push(' ');
    }

    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every `#[wasm_bindgen]`-exported signature in one source file.
///
/// A pure function of the source text — the shape `TOOL-18` settled on — so the
/// failing fixtures below are synthetic sources rather than edits to the tree.
/// A gate that has never once failed is how `TOOL-2` first shipped broken.
///
/// It is a line scanner with brace tracking, not a parser. Comments are stripped
/// and literals blanked first, so a `#[wasm_bindgen]` written inside a doc
/// comment does not invent an export and a `'{'` does not close an `impl` block
/// early.
fn exported_signatures(source: &str) -> Vec<Export> {
    let cleaned = strip_comments_and_literals(source);
    let lines: Vec<&str> = cleaned.lines().collect();

    let mut exports = Vec::new();
    let mut depth = 0i32;
    // Set by a `#[wasm_bindgen...]` attribute and consumed by the next item.
    let mut marked = false;
    // The exported block we are inside: its owner, its kind, and the brace depth
    // its members sit at.
    let mut block: Option<(String, Block, i32)> = None;

    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        let entry_depth = depth;
        let delta = brace_delta(raw);

        if line.is_empty() {
            depth += delta;
            continue;
        }

        // Attributes stack, so a `#[derive(...)]` between the marker and the
        // item must not clear the mark.
        if line.starts_with("#[") {
            marked |= line.contains("wasm_bindgen");
            depth += delta;
            continue;
        }

        if let Some((owner, Block::Struct, body)) = &block {
            if entry_depth == *body {
                if let Some((name, ty)) = pub_field(line) {
                    exports.push(Export {
                        line_number: index + 1,
                        item: format!("{owner}.{name}"),
                        text: format!("pub {name}: {ty}"),
                    });
                }
            }
        }

        // A method of an exported `impl` needs no marker of its own; a free
        // function needs one. Requiring the exact depth keeps a `fn` nested
        // inside a method body out.
        let owner = match &block {
            Some((owner, Block::Impl, body)) if entry_depth == *body => Some(owner.clone()),
            _ => None,
        };
        if let Some(name) = exported_fn_name(line) {
            if marked || owner.is_some() {
                exports.push(Export {
                    line_number: index + 1,
                    item: match &owner {
                        Some(owner) => format!("{owner}::{name}"),
                        None => format!("fn {name}"),
                    },
                    text: signature_from(&lines, index),
                });
            }
        }

        if marked && block.is_none() {
            if let Some(owner) = impl_type(line) {
                block = Some((owner, Block::Impl, entry_depth + 1));
            } else if let Some(owner) = pub_struct_name(line) {
                block = Some((owner, Block::Struct, entry_depth + 1));
            }
        }

        marked = false;
        depth += delta;

        if let Some((_, _, body)) = &block {
            if depth < *body {
                block = None;
            }
        }
    }

    exports
}

/// The whole JS boundary as one text: every module under `wasm_api/`,
/// concatenated in `BOUNDARY_MODULES` order (`TOOL-64`).
///
/// **One text rather than one file**, because every check that reads it is
/// about the boundary as a whole: the export surface, the D29 mirrors, the
/// hand-written TypeScript interfaces and the plain objects that fill them are
/// each written in one module today and could move to another tomorrow without
/// changing what the chrome sees. A per-file reader would have to be re-pointed
/// by every such move, and a re-pointing anyone forgets is a check that reads
/// the wrong file and passes.
///
/// Concatenation is sound because every reader below is a line scanner with
/// brace tracking over *stripped* text: each file is brace-balanced on its own,
/// so joining them cannot desynchronise a block, and a `//!` header in the
/// middle is a comment like any other.
fn wasm_api_source() -> String {
    let sources: Vec<String> = BOUNDARY_MODULES
        .iter()
        .filter(|module| module.starts_with(WASM_API_DIR))
        .map(|module| boundary_source(module))
        .collect();

    // Anti-vacuity: an empty join is an empty source, and every check that
    // reads this would then pass by finding nothing.
    assert!(
        !sources.is_empty(),
        "`BOUNDARY_MODULES` names no file under `{WASM_API_DIR}` -- the JS \
         boundary moved and every check that reads it is now vacuous"
    );
    sources.join("\n")
}

/// Read one boundary module's source.
fn boundary_source(module: &str) -> String {
    let path = PathBuf::from(boundary_dir()).join(module);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {} -- `BOUNDARY_MODULES` names a file that is not \
             there. If a module moved, update the constant; both invariants \
             read it.\n{e}",
            path.display()
        )
    })
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn no_exported_signature_narrows_a_scalar_to_f32() {
    let mut findings = Vec::new();
    let mut scanned = 0usize;

    for module in BOUNDARY_MODULES {
        for export in exported_signatures(&boundary_source(module)) {
            scanned += 1;
            if names_f32(&export.text) {
                findings.push(format!("  {module} {export}"));
            }
        }
    }

    // Anti-vacuity. A source-text check that matches nothing passes forever,
    // and the export surface is exactly the thing `2.1` is about to rewrite.
    assert!(
        scanned > 0,
        "no exported signature was found in any of {} -- the scanner is not \
         reading the boundary it exists to check, so this gate is vacuous",
        BOUNDARY_MODULES.join(", ")
    );

    assert!(
        findings.is_empty(),
        "invariant 2 violated -- {} exported signature(s) name `f32`:\n\n{}\n\n\
         A JavaScript `number` is an f64, so an `f32` parameter narrows every \
         coordinate on the way *in* -- before the model-origin offset \
         (invariant 3) that is the whole reason f32 is safe at the GPU -- and \
         buys nothing: TypeScript sees `number` either way. Widen it to f64 \
         (`&[f64]` and `Float64Array` for a list), as `D30` did for \
         `addExtrusion`.\n\n\
         f32 at the GPU is correct and is not what this checks: \
         `wasm_api/draw.rs`'s `RUBBER_BAND_COLOR` and its private \
         `axis_color` are read by this scan, are f32, and never fire here -- \
         a private const and a private fn are not exported signatures.",
        findings.len(),
        findings.join("\n"),
    );
}

// ---------------------------------------------------------------------------
// Tests of the export scanner
// ---------------------------------------------------------------------------

#[test]
fn the_scanner_finds_the_real_export_surface() {
    let exports = exported_signatures(&wasm_api_source());
    let items: Vec<&str> = exports.iter().map(|e| e.item.as_str()).collect();

    // A floor, not an equality: this surface is meant to grow, and `2.1` is
    // about to rewrite it. Pinning a count would make an unrelated task red.
    // (Contrast `KNOWN`, where the exact count *is* the property.)
    assert!(
        exports.len() >= 12,
        "found only {} exported signatures under crate/src/wasm_api: {items:?}",
        exports.len()
    );

    for expected in [
        "fn create",              // a free function, marked directly
        "Aurora::start",          // a method of a `#[wasm_bindgen] impl`
        "Aurora::zoom",           // scalar f64 parameters, the invariant's subject
        "Aurora::set_projection", // carries its own `js_name` attribute
    ] {
        assert!(
            items.contains(&expected),
            "`{expected}` is not in the scanned export surface: {items:?}"
        );
    }

    // Private items inside an exported `impl` are not exported, and neither is
    // a method of an unmarked one. If these appeared, the scan would be
    // over-approximating and would eventually fire on correct GPU-side code.
    for private in [
        "Aurora::add_solid",
        "App::document_bounds",
        "App::sync_scene",
    ] {
        assert!(
            !items.contains(&private),
            "`{private}` is private but was scanned as an export: {items:?}"
        );
    }

    // A wrapped signature is captured whole, or an `f32` on a continuation line
    // is invisible (`TOOL-19`'s failure, in a different file).
    //
    // The return type is the *tail* marker and nothing more: it is here so a
    // scanner that stopped at the first newline fails, not because the invariant
    // cares what `exportDxf` returns. The marker sat on `addBox` until `2.13`
    // (2026-08-11) deleted that export with the panel cards that called it —
    // the third move, after `-> Option<usize>` (`2.1`) and `-> Option<f64>`
    // (`2.1a`). `exportDxf` is the longest signature the boundary now has. If
    // it changes again, move the marker to whatever else wraps; the thing under
    // test is the join, and the second parameter is what pins the middle.
    let wrapped = exports
        .iter()
        .find(|e| e.item == "Aurora::export_dxf")
        .expect("exportDxf is exported");
    assert!(
        wrapped.text.contains("coordinates: PlanCoordinates")
            && wrapped.text.contains("-> Result<Vec<u8>, JsValue>"),
        "the five-line `export_dxf` signature was not joined: {}",
        wrapped.text
    );

    // The other two boundary modules hold no exports at all. This is why
    // scanning all of `BOUNDARY_MODULES` is free rather than noisy: they are
    // full of legitimate GPU-side f32 and produce nothing.
    for module in ["renderer.rs", "scene.rs"] {
        let exports = exported_signatures(&boundary_source(module));
        assert!(
            exports.is_empty(),
            "{module} unexpectedly holds exported signatures: {exports:?}. That \
             is not a failure of the invariant -- it means this test's premise \
             changed, so check the new exports by hand and update it."
        );
    }
}

#[test]
fn the_gate_would_have_caught_the_breach_it_exists_for() {
    // The strongest fixture available: the *real* file, with the real historical
    // breach put back. A synthetic source proves the scanner can parse what this
    // test wrote; only this proves it can parse the real boundary.
    //
    // `addExtrusion` took `&[f32]` from `0.7` (2026-08-05) to `0.7c`
    // (2026-08-07) with every gate green. If this file had existed then, the
    // assertion below is what would have failed.
    //
    // **The narrowing is injected somewhere else now**, because `2.13`
    // (2026-08-11) deleted `addExtrusion` itself along with the panel cards
    // that called it — the boundary no longer takes a slice of coordinates at
    // all. `zoom`'s `amount` is the same shape of target and the same class of
    // damage: one scalar the caller measures in model units, narrowed on the
    // way *in*. This test's own instruction from the day it was written stands
    // — re-point it, do not delete it.
    let source = wasm_api_source();
    assert_eq!(
        source.matches("amount: f64").count(),
        1,
        "expected exactly one `amount: f64` under crate/src/wasm_api (zoom's) \
         to reintroduce the breach into. The export surface changed shape -- \
         re-point this test at any single f64 parameter of an EXPORTED \
         signature, or at a slice if one comes back; do not delete it."
    );

    let breached = source.replace("amount: f64", "amount: f32");
    let findings: Vec<Export> = exported_signatures(&breached)
        .into_iter()
        .filter(|export| names_f32(&export.text))
        .collect();

    assert_eq!(
        findings.len(),
        1,
        "reintroducing an `f32` parameter into the real boundary produced {} \
         finding(s), not 1 -- the scanner cannot see the breach it was written \
         for: {findings:?}",
        findings.len()
    );
    assert_eq!(findings[0].item, "Aurora::zoom");

    // ...and the unmodified file is clean, so the difference is the `f32` and
    // not something the substitution broke.
    assert!(exported_signatures(&source)
        .iter()
        .all(|export| !names_f32(&export.text)));
}

#[test]
fn an_f32_in_an_exported_signature_is_a_finding() {
    // One fixture per direction an f32 can enter the boundary. Each is a whole
    // synthetic source, so the scanner is exercised end to end.
    let cases: [(&str, &str); 6] = [
        (
            "a bare f32 parameter",
            "#[wasm_bindgen]\n\
             impl Aurora {\n    \
                 pub fn set_scale(&self, scale: f32) {}\n\
             }\n",
        ),
        (
            // Verbatim the signature that stood from 0.7 to 0.7c.
            "an &[f32] slice parameter",
            "#[wasm_bindgen]\n\
             impl Aurora {\n    \
                 #[wasm_bindgen(js_name = addExtrusion)]\n    \
                 pub fn add_extrusion(&self, footprint: &[f32], base_z: f64) -> Option<usize> {}\n\
             }\n",
        ),
        (
            "an f32 return type",
            "#[wasm_bindgen]\npub fn aspect() -> f32 {}\n",
        ),
        (
            "an f32 inside a generic",
            "#[wasm_bindgen]\npub fn footprint() -> Vec<f32> {}\n",
        ),
        (
            "a pub field of an exported struct",
            "#[wasm_bindgen]\npub struct Handle {\n    pub scale: f32,\n}\n",
        ),
        (
            // The wrapped case: every line but the first is what a per-line
            // check would have to notice, and would not.
            "an f32 on a continuation line of a wrapped signature",
            "#[wasm_bindgen]\n\
             impl Aurora {\n    \
                 pub fn add_box(\n        \
                     &self,\n        \
                     x: f64,\n        \
                     scale: f32,\n    \
                 ) -> Option<usize> {}\n\
             }\n",
        ),
    ];

    for (what, source) in cases {
        let exports = exported_signatures(source);
        assert_eq!(
            exports.len(),
            1,
            "{what}: expected exactly one export, got {exports:?}"
        );
        assert!(
            names_f32(&exports[0].text),
            "{what}: not detected -- `{}`",
            exports[0].text
        );
    }
}

#[test]
fn gpu_side_f32_is_not_a_finding() {
    // Every shape of legitimate f32 in the boundary today, plus the two that
    // would be over-approximation: a private method of an exported `impl`, and
    // a method of an `impl` with no marker.
    let source = "\
#[wasm_bindgen]\n\
impl Aurora {\n    \
    pub fn zoom(&self, amount: f64) {}\n    \
    fn add_solid(&self, color: [f32; 4]) -> Option<usize> {}\n    \
    pub(crate) fn debug_scale(&self, scale: f32) {}\n\
}\n\
\n\
const DEFAULT_COLOR: [f32; 4] = [0.72, 0.73, 0.76, 1.0];\n\
\n\
struct DocumentSolid {\n    \
    color: [f32; 4],\n\
}\n\
\n\
impl App {\n    \
    pub fn aspect(&self) -> f32 {}\n\
}\n";

    let exports = exported_signatures(source);
    let items: Vec<&str> = exports.iter().map(|e| e.item.as_str()).collect();

    assert_eq!(
        items,
        vec!["Aurora::zoom"],
        "over-approximated: {exports:?}"
    );
    assert!(!names_f32(&exports[0].text));
}

#[test]
fn a_comment_cannot_invent_an_export_and_a_literal_cannot_end_a_block() {
    // A doc comment showing the very violation this file exists to catch must
    // not itself be a finding -- the boundary's header discusses `f32` at
    // length, and this file's does too.
    let commented = "\
// #[wasm_bindgen]\n\
// pub fn ghost(x: f32) {}\n\
/// `#[wasm_bindgen] pub fn ghost(x: f32)` is what D30 removed.\n\
/* #[wasm_bindgen]\n   pub fn also_ghost(x: f32) {} */\n";
    assert!(
        exported_signatures(commented).is_empty(),
        "a commented-out export was scanned as real"
    );

    // An unbalanced brace inside a literal must not close the `impl` early --
    // if it did, every method after it would be dropped and the gate would go
    // quietly vacuous rather than red.
    let braced = "\
#[wasm_bindgen]\n\
impl Aurora {\n    \
    pub fn log(&self) {\n        \
        let _ = \"} not a close\";\n        \
        let _ = '{';\n    \
    }\n    \
    pub fn scale(&self, s: f32) {}\n\
}\n";
    let exports = exported_signatures(braced);
    let items: Vec<&str> = exports.iter().map(|e| e.item.as_str()).collect();
    assert_eq!(items, vec!["Aurora::log", "Aurora::scale"]);
    assert!(names_f32(&exports[1].text));
}

#[test]
fn f32_is_matched_as_a_whole_token() {
    for hit in [
        "pub fn f(x: f32)",
        "pub fn f() -> f32",
        "pub fn f(x: &[f32])",
        "pub fn f(x: [f32; 4])",
        "pub fn f(x: Option<f32>)",
        "pub scale: f32",
    ] {
        assert!(names_f32(hit), "not matched: {hit}");
    }

    for miss in [
        "pub fn f(x: f64)",
        "pub fn f(x: Float32Array)", // no `f32` substring at all
        "pub fn f(x: f32x4)",        // a SIMD vector is not an f32
        "pub fn f(x: my_f32)",       // nor is an identifier ending in one
        "pub fn addExtrusionF32()",  // and case matters
    ] {
        assert!(!names_f32(miss), "false positive: {miss}");
    }
}

// ---------------------------------------------------------------------------
// Invariant 1's converse: no test lives in a gated module (D40, `TOOL-29`)
//
// See the module header for the measurement this rests on, why `#[test]` is
// checked beside `#[cfg(test)]`, and why the second check is what makes the
// first complete.
// ---------------------------------------------------------------------------

/// One test-only item found in a module where nothing compiles it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TestItem {
    /// 1-based line of the **attribute**, which is what a reader must delete.
    line_number: usize,
    /// The attribute, joined across the lines it wrapped onto.
    attr: String,
    /// The item it applies to, truncated at the body or `;`: `mod tests`,
    /// `fn round_trips`, `use crate::kernel::Tolerance`.
    item: String,
}

impl std::fmt::Display for TestItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "line {}: {} on `{}`",
            self.line_number, self.attr, self.item
        )
    }
}

/// The attribute beginning at `lines[start]`, joined across the lines it wraps
/// onto and whitespace-collapsed, plus the index of the line after it.
///
/// Bracket depth is tracked rather than assuming one line, because a wrapped
/// `#[cfg(all(\n    test,\n    ...\n))]` is invisible to a per-line scan —
/// `TOOL-19`'s blind spot, which is why there is a fixture for exactly that
/// shape below. The 64-line cap guards a malformed file, not a real limit.
fn attribute_from(lines: &[&str], start: usize) -> (String, usize) {
    let mut text = String::new();
    let mut depth = 0i32;
    let mut end = start;

    for (index, line) in lines.iter().enumerate().skip(start).take(64) {
        text.push_str(line);
        text.push(' ');
        end = index + 1;
        depth += brace_delta_of(line, '[', ']');
        if depth <= 0 {
            break;
        }
    }

    (text.split_whitespace().collect::<Vec<_>>().join(" "), end)
}

/// `open` minus `close` on one already-cleaned line. [`brace_delta`] is the
/// `{`/`}` case; attributes need `[`/`]`.
fn brace_delta_of(line: &str, open: char, close: char) -> i32 {
    line.chars()
        .map(|c| match c {
            c if c == open => 1,
            c if c == close => -1,
            _ => 0,
        })
        .sum()
}

/// Whether a line is the start of an attribute. `#![...]` is included so the
/// scan steps over it; whether it *counts* is the caller's business.
fn starts_attribute(line: &str) -> bool {
    line.starts_with("#[") || line.starts_with("#![")
}

/// The path of an attribute: `cfg` from `#[cfg(test)]`, `test` from `#[test]`,
/// `wasm_bindgen` from `#[wasm_bindgen(js_name = addBox)]`.
fn attribute_path(attr: &str) -> &str {
    let rest = attr.trim_start_matches('#').trim_start_matches('!');
    let rest = rest.strip_prefix('[').unwrap_or(rest).trim_start();
    let end = rest
        .find(|c: char| !is_ident_char(c) && c != ':')
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Whether a `cfg`-style attribute names `token` as a whole word in a
/// **positive** position.
///
/// The `not(...)` case is the reason this is not a substring search.
/// `#[cfg(not(test))]` marks an item that compiles in every ordinary build, and
/// `#[cfg(not(target_arch = "wasm32"))] mod host_only;` is a *host* module —
/// reporting either would be a false positive about correct code, which is how
/// a gate gets deleted by the first agent it annoys.
fn cfg_names(attr: &str, token: &str) -> bool {
    let bytes = attr.as_bytes();
    let mut at = 0;
    while let Some(pos) = find_from(bytes, token.as_bytes(), at) {
        let before = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let after = bytes
            .get(pos + token.len())
            .is_none_or(|b| !is_ident_byte(*b));
        if before && after && !negated_at(bytes, pos) {
            return true;
        }
        at = pos + 1;
    }
    false
}

/// Whether the token at `pos` sits inside an odd number of `not(...)` scopes.
///
/// Scopes, not the preceding characters: `not(` negates a whole predicate and
/// need not sit next to the token it flips. `#[cfg(not(target_arch =
/// "wasm32"))]` is the case that makes this necessary — the `not(` is four
/// tokens to the left of `wasm32` — and `#[cfg(all(not(test), unix))]` is the
/// same shape one level down.
fn negated_at(bytes: &[u8], pos: usize) -> bool {
    // One entry per open paren: whether the identifier before it was `not`.
    let mut scopes: Vec<bool> = Vec::new();
    for (at, byte) in bytes.iter().enumerate().take(pos) {
        match byte {
            b'(' => scopes.push(ident_before(bytes, at) == b"not"),
            b')' => {
                scopes.pop();
            }
            _ => {}
        }
    }
    scopes.iter().filter(|negating| **negating).count() % 2 == 1
}

/// The identifier ending immediately before `at`, as bytes.
fn ident_before(bytes: &[u8], at: usize) -> &[u8] {
    let mut start = at;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    &bytes[start..at]
}

/// Whether an attribute makes the item below it test-only.
fn marks_a_test(attr: &str) -> bool {
    let path = attribute_path(attr);
    if path == "test" || path.ends_with("::test") {
        return true;
    }
    matches!(path, "cfg" | "cfg_attr") && cfg_names(attr, "test")
}

/// The item an attribute stack applies to, truncated at its body or `;`, or a
/// placeholder when the file ends first.
fn item_after(lines: &[&str], from: usize) -> String {
    for line in lines.iter().skip(from).take(64) {
        let line = line.trim();
        if line.is_empty() || starts_attribute(line) {
            continue;
        }
        let head = line
            .split(['{', ';'])
            .next()
            .unwrap_or(line)
            .trim()
            .to_owned();
        return if head.is_empty() {
            line.to_owned()
        } else {
            head
        };
    }
    "<no item>".to_owned()
}

/// Every test-only item in one source file.
///
/// A pure function of the source text, like [`exported_signatures`], so the
/// failing fixtures below are synthetic sources rather than edits to the tree.
///
/// Comments are stripped **and literals blanked** first. Stripping comments is
/// not optional: `crate/src/scene.rs`'s own module header discusses
/// `#[cfg(test)]` in prose — it is the file that records D39's measurement — so
/// a naive scan is red on day one against a clean tree. Blanking literals is
/// the opposite choice from invariant 1's scan, and deliberate: a dependency
/// written in a `#[cfg(feature = "...")]` string *is* a dependency, but a cfg
/// name written in a string is not a cfg.
fn test_items(source: &str) -> Vec<TestItem> {
    let cleaned = strip_comments_and_literals(source);
    let lines: Vec<&str> = cleaned.lines().collect();

    let mut items = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !starts_attribute(lines[index].trim()) {
            index += 1;
            continue;
        }
        let (attr, after) = attribute_from(&lines, index);
        if marks_a_test(&attr) {
            items.push(TestItem {
                line_number: index + 1,
                attr,
                item: item_after(&lines, after),
            });
        }
        index = after.max(index + 1);
    }
    items
}

/// The modules `lib.rs` gates to `wasm32`, by module name, in declaration
/// order.
///
/// Comments are stripped but literals are **kept**, unlike [`test_items`]: the
/// gate this reads *is* a literal — `target_arch = "wasm32"` — so blanking it
/// would make every module look ungated and the check would pass by finding
/// nothing. The anti-vacuity assertion in the test below is what catches that
/// class of mistake.
///
/// A `mod` nested inside an inline module body is out of scope: `lib.rs` has
/// none, and one would be a file under a gated directory, which invariant 1's
/// scan already reports because it is not in `BOUNDARY_MODULES`.
fn gated_modules(lib_source: &str) -> Vec<String> {
    let cleaned = strip_comments(lib_source);
    let lines: Vec<&str> = cleaned.lines().collect();

    let mut modules = Vec::new();
    let mut gated = false;
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index].trim();

        if line.is_empty() {
            index += 1;
            continue;
        }

        if starts_attribute(line) {
            let (attr, after) = attribute_from(&lines, index);
            // Attributes stack, so `#[cfg(...)] #[allow(...)] mod x;` still
            // gates `x`. An inner `#![...]` applies to the file, not to the
            // next item, so it must not gate anything.
            if !attr.starts_with("#!") {
                gated |= attribute_path(&attr) == "cfg" && cfg_names(&attr, "wasm32");
            }
            index = after.max(index + 1);
            continue;
        }

        if gated {
            if let Some(name) = mod_declaration(line) {
                modules.push(name);
            }
        }
        gated = false;
        index += 1;
    }

    modules
}

/// The name declared by a `mod x;` / `pub mod x {` line, at any visibility.
fn mod_declaration(line: &str) -> Option<String> {
    let mut rest = line.trim();
    if let Some(after) = rest.strip_prefix("pub") {
        let after = after.trim_start();
        rest = match after.strip_prefix('(') {
            // `pub(crate)`, `pub(super)`, `pub(in path)`.
            Some(restricted) => restricted.split_once(')')?.1.trim_start(),
            None => after,
        };
    }
    let name = rest.strip_prefix("mod ")?.trim_start();
    let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
    (end > 0).then(|| name[..end].to_owned())
}

/// The files a module name resolves to, relative to [`boundary_dir`], in the
/// same spelling `BOUNDARY_MODULES` uses.
///
/// **A directory resolves to every `*.rs` under it, not to its `mod.rs`**
/// (`TOOL-64`). `lib.rs` gates the module; what the gate covers is the whole
/// subtree, and every file in it may name the GPU stack and must be scanned for
/// an export and for a test. Returning only `mod.rs` would let a sibling module
/// be gated by `lib.rs`, exempt from nothing, and scanned by nothing.
fn module_files(name: &str) -> Vec<String> {
    let root = PathBuf::from(boundary_dir());
    let flat = format!("{name}.rs");
    if root.join(&flat).is_file() {
        return vec![flat];
    }

    let mut stack = vec![root.join(name)];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| {
            panic!(
                "cannot read {} -- `lib.rs` gates `mod {name}`, so it is either \
                 a file or a directory here.\n{e}",
                dir.display()
            )
        });
        for entry in entries {
            let path = entry.expect("cannot read a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(relative(&root, &path));
            }
        }
    }
    files.sort();
    files
}

/// Read `crate-wasm/src/lib.rs` — the file that gates the boundary modules, and
/// the one `BOUNDARY_MODULES` is compared against.
fn boundary_lib_rs_source() -> String {
    let path = PathBuf::from(boundary_dir()).join("lib.rs");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Read `crate/src/lib.rs`. **Read, never edit** — module registration happened
/// once, in `SETUP-1`, and the file is closed (`SETUP-3` re-opened it exactly
/// once, to delete the declarations it moved out).
fn lib_rs_source() -> String {
    let path = PathBuf::from(src_dir()).join("lib.rs");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn no_gated_module_holds_a_test() {
    let mut findings = Vec::new();
    for module in BOUNDARY_MODULES {
        for item in test_items(&boundary_source(module)) {
            findings.push(format!("  {module} {item}"));
        }
    }

    assert!(
        findings.is_empty(),
        "D40 violated -- {} test-only item(s) live in a `wasm32`-gated module:\n\n{}\n\n\
         A test written there runs nowhere and is checked nowhere. `cargo test` \
         does not build the module at all (it is `#[cfg(target_arch = \
         \"wasm32\")]` in lib.rs), and `cargo check --target \
         wasm32-unknown-unknown` does not compile `#[cfg(test)]` at all -- D39 \
         measured that by putting a deliberate type error in one and watching \
         every leg stay green. So these are not slow tests or unexecuted tests: \
         they do not exist, and they may already name items that do not \
         either.\n\n\
         The fix is addressing, not tooling: move the logic that needs testing \
         into a pure module and test it there. `2.1b` is the worked example -- \
         it moved the object id space and the draw walk out of `scene.rs` into \
         `crate/src/geometry/objects.rs`, where the seven trapped tests now \
         run. A wasm test runner was refused by D40, and would be a new \
         dependency under D22 besides.",
        findings.len(),
        findings.join("\n"),
    );
}

#[test]
fn boundary_modules_are_exactly_the_modules_lib_rs_gates() {
    // The kernel gates NOTHING to wasm32 since `SETUP-3`, and that is checked
    // here rather than assumed: a gated module in this package would be a
    // second boundary, in a package whose manifest cannot supply what a
    // boundary needs, listed by no constant and scanned by no check here.
    let kernel_gated = gated_modules(&lib_rs_source());
    assert!(
        kernel_gated.is_empty(),
        "crate/src/lib.rs gates {kernel_gated:?} to wasm32. The kernel package \
         has no GPU or DOM dependency to gate on -- the boundary is \
         `aurora-wasm`, in crate-wasm/. Move the module there rather than \
         gating it here."
    );

    let gated = gated_modules(&boundary_lib_rs_source());

    // Anti-vacuity, and the first thing to check if this test ever goes
    // strange: an empty list would make the comparison below a comparison of
    // nothing, and `crate-wasm/src/lib.rs` has gated modules today.
    assert!(
        !gated.is_empty(),
        "no `#[cfg(target_arch = \"wasm32\")] mod ...` was found in \
         crate-wasm/src/lib.rs -- the reader is broken, not the tree"
    );

    let mut found: Vec<String> = gated.iter().flat_map(|m| module_files(m)).collect();
    found.sort();
    let mut expected: Vec<String> = BOUNDARY_MODULES.iter().map(|m| (*m).to_owned()).collect();
    expected.sort();

    assert_eq!(
        found, expected,
        "`BOUNDARY_MODULES` is {expected:?} but lib.rs gates {found:?}.\n\n\
         Every check in this file reads that constant -- invariant 1 exempts \
         those files, invariant 2 scans them for exported signatures, and D40 \
         scans them for tests -- so a gated module missing from it is exempt \
         from nothing and scanned by nothing, which is a silent hole rather \
         than a failure.\n\n\
         If a module was just gated in crate-wasm/src/lib.rs, add its file to \
         `BOUNDARY_MODULES`. If one is a directory, **every** `*.rs` under it \
         belongs in the list -- `TOOL-64` split `wasm_api.rs` into ten such \
         files, and a new one added there is this failure until it is listed, \
         which is the point: a boundary file nothing lists is scanned by \
         nothing.\n\n\
         Do not edit lib.rs to make this pass: both are registration points and \
         nothing else, and the constant is the side that follows."
    );
}

// ---------------------------------------------------------------------------
// Tests of the D40 detectors
//
// The tree is clean, so both gates above pass by finding nothing -- which is
// exactly how a source-text check passes forever without working. Each gate
// therefore has a synthetic failing fixture, and the first has one built from
// the real file.
// ---------------------------------------------------------------------------

#[test]
fn a_test_in_a_gated_module_is_a_finding() {
    // One fixture per way a test reaches a gated module.
    let cases: [(&str, &str, usize); 6] = [
        (
            "the shape 2.1b had to move by hand",
            "#[cfg(test)]\nmod tests {\n    fn helper() {}\n}\n",
            1,
        ),
        (
            // The wrapper removed: the identical defect, one line shorter.
            "a bare #[test] fn with no cfg at all",
            "#[test]\nfn round_trips() {}\n",
            1,
        ),
        (
            "a cfg(test) item that is not a module",
            "#[cfg(test)]\nuse crate::kernel::Tolerance;\n",
            1,
        ),
        (
            "a compound cfg naming test",
            "#[cfg(all(test, target_arch = \"wasm32\"))]\nmod tests {}\n",
            1,
        ),
        (
            // TOOL-19's blind spot: a per-line scan sees neither half.
            "a cfg that wrapped across lines",
            "#[cfg(all(\n    test,\n    target_arch = \"wasm32\"\n))]\nmod tests {}\n",
            1,
        ),
        (
            "a module and the tests inside it",
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {}\n\n    #[test]\n    fn b() {}\n}\n",
            3,
        ),
    ];

    for (what, source, expected) in cases {
        let items = test_items(source);
        assert_eq!(
            items.len(),
            expected,
            "{what}: expected {expected} finding(s), got {items:?}"
        );
    }

    // The attribute's own line and the item it applies to are both reported,
    // because a bare count tells the reader nothing about what to delete.
    let stacked = test_items("#[cfg(test)]\n#[allow(dead_code)]\nmod tests {}\n");
    assert_eq!(stacked.len(), 1);
    assert_eq!(stacked[0].line_number, 1);
    assert_eq!(stacked[0].item, "mod tests");
}

#[test]
fn the_gate_would_have_caught_the_module_2_1b_moved() {
    // The strongest fixture available, and the same shape as
    // `the_gate_would_have_caught_the_breach_it_exists_for`: the *real*
    // `scene.rs`, with a test module put back on the end of it. A synthetic
    // source only proves the scanner can read what this test wrote; this proves
    // it can read the file the gate actually scans.
    let source = boundary_source("scene.rs");
    assert!(
        test_items(&source).is_empty(),
        "scene.rs is not clean, so the difference measured below is not the \
         appended module"
    );

    let breached = format!(
        "{source}\n#[cfg(test)]\nmod tests {{\n    #[test]\n    fn object_ids_are_generational() {{}}\n}}\n"
    );
    let items = test_items(&breached);
    assert_eq!(
        items.len(),
        2,
        "reintroducing a test module into the real scene.rs produced \
         {items:?}, not the `#[cfg(test)]` and the `#[test]`"
    );
    assert_eq!(items[0].item, "mod tests");
    assert_eq!(items[1].item, "fn object_ids_are_generational()");
}

#[test]
fn prose_and_negative_cfgs_are_not_findings() {
    // The measured case, not a hypothetical one: `scene.rs` records D39 in its
    // own header and therefore contains this text. A scan that skipped comment
    // stripping would be red against a clean tree on the day it shipped.
    let scene = boundary_source("scene.rs");
    assert!(
        scene.contains("#[cfg(test)]"),
        "scene.rs no longer discusses `#[cfg(test)]` in prose -- this fixture \
         asserted that comment stripping is load-bearing, so re-point it at \
         whatever module now does, or at a comment fixture, but do not delete it"
    );
    assert!(test_items(&scene).is_empty());

    for clean in [
        "//! Anything tested from here is tested nowhere: `#[cfg(test)]`.\n",
        "/// A `#[cfg(test)]` module here would run nowhere.\n",
        "/* #[cfg(test)]\n   mod tests {} */\n",
        // Compiled in every ordinary build; not a test.
        "#[cfg(not(test))]\nfn real() {}\n",
        "#[cfg(all(not(test), unix))]\nfn real() {}\n",
        // A feature that happens to be named `test` is not the `test` cfg --
        // this is what blanking literals buys.
        "#[cfg(feature = \"test\")]\nfn gated_on_a_feature() {}\n",
        // Neither is an identifier that merely contains it.
        "#[cfg(feature = \"testing\")]\nfn f() {}\n",
        "#[derive(Debug)]\nstruct Latest;\n",
        "#[wasm_bindgen(js_name = addBox)]\npub fn add_box() {}\n",
    ] {
        assert!(test_items(clean).is_empty(), "false positive on: {clean:?}");
    }
}

#[test]
fn a_fourth_gated_module_is_visible_to_the_boundary_check() {
    // Leg 2's failing fixture: the case the check exists for is a module gated
    // in lib.rs and forgotten here, which leg 1 cannot see on its own because
    // the gate is written in lib.rs and not in the gated file.
    let lib = "\
pub mod camera;\n\
\n\
#[cfg(target_arch = \"wasm32\")]\n\
mod renderer;\n\
#[cfg(target_arch = \"wasm32\")]\n\
mod scene;\n\
#[cfg(target_arch = \"wasm32\")]\n\
mod overlay;\n\
\n\
#[cfg(target_arch = \"wasm32\")]\n\
pub use wasm_api::*;\n";

    assert_eq!(
        gated_modules(lib),
        vec!["renderer", "scene", "overlay"],
        "a gated module was missed, or an ungated one was counted"
    );

    // ...and that list would not match a two-entry constant, which is the
    // failure `boundary_modules_are_exactly_the_modules_lib_rs_gates` reports.
    assert_ne!(gated_modules(lib).len(), 2);
}

#[test]
fn only_a_positively_gated_mod_declaration_counts() {
    // A pure module is not gated, and neither is a host-only one.
    assert!(gated_modules("pub mod camera;\n").is_empty());
    assert!(
        gated_modules("#[cfg(not(target_arch = \"wasm32\"))]\nmod host_only;\n").is_empty(),
        "a `not(wasm32)` module is host code, not boundary code"
    );

    // A gated `use` is not a module: lib.rs has exactly this line, and counting
    // it would put a non-existent `wasm_api::*` file in the expected set.
    assert!(gated_modules("#[cfg(target_arch = \"wasm32\")]\npub use wasm_api::*;\n").is_empty());

    // An inner attribute applies to the file, not to the item below it.
    assert!(
        gated_modules("#![cfg(target_arch = \"wasm32\")]\nmod scene;\n").is_empty(),
        "an inner `#![cfg]` was read as gating the next item"
    );

    // Every visibility, and a stacked attribute between the gate and the item.
    for (source, expected) in [
        ("#[cfg(target_arch = \"wasm32\")]\nmod a;\n", "a"),
        ("#[cfg(target_arch = \"wasm32\")]\npub mod b;\n", "b"),
        ("#[cfg(target_arch = \"wasm32\")]\npub(crate) mod c;\n", "c"),
        (
            "#[cfg(target_arch = \"wasm32\")]\n#[allow(dead_code)]\nmod d;\n",
            "d",
        ),
        (
            "#[cfg(all(target_arch = \"wasm32\", feature = \"gpu\"))]\nmod e;\n",
            "e",
        ),
    ] {
        assert_eq!(
            gated_modules(source),
            vec![expected.to_owned()],
            "{source:?}"
        );
    }

    // The gate does not carry past the item it applies to.
    assert_eq!(
        gated_modules("#[cfg(target_arch = \"wasm32\")]\nmod a;\nmod b;\n"),
        vec!["a".to_owned()],
        "the gate leaked onto the next declaration"
    );
}

#[test]
fn the_boundary_constant_resolves_to_real_files() {
    // `module_files` picks `x.rs` or every `*.rs` under `x/`, and the whole
    // comparison is wrong if it guesses. Every name lib.rs gates must resolve
    // to at least one file, and every file it names must be there.
    for name in gated_modules(&boundary_lib_rs_source()) {
        let files = module_files(&name);
        assert!(
            !files.is_empty(),
            "`mod {name}` in lib.rs resolves to no source file at all"
        );
        for file in files {
            let path = PathBuf::from(boundary_dir()).join(&file);
            assert!(
                path.is_file(),
                "`mod {name}` in lib.rs resolves to {}, which does not exist",
                path.display()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// D29's cost as a test: no mirror may drift from the pure type it mirrors
// (`1.3`)
//
// See "D29's bill" in the module header for what this is for, which three of
// the four drifts the compiler cannot see, and why a reorder is the dangerous
// one. What follows is the mechanism.
// ---------------------------------------------------------------------------

/// One pure type and the mirror that must not drift from it.
///
/// The mirror lives in `wasm_api/mirrors.rs` today. This row does not name its
/// file, and deliberately: the whole boundary is read as one text
/// ([`wasm_api_source`]), so a mirror that moves between boundary modules --
/// which `TOOL-56` and `SETUP-3` will both do -- costs no edit here.
///
/// **Both declarations are written out as literal text** rather than derived,
/// for D24's reason: a line number goes stale on the next edit, and a literal
/// that stops appearing in the file is a failure with a message rather than a
/// check that quietly reads the wrong thing. The anti-vacuity assertion in the
/// test below is what turns a stale entry into that failure.
struct MirrorPair {
    /// The pure type's file, relative to `SRC_DIR`, with `/` separators.
    file: &'static str,
    /// The pure declaration, exactly as it appears: `pub enum Mode`.
    pure: &'static str,
    /// The mirror's declaration, as it appears at the boundary.
    mirror: &'static str,
}

/// Every mirror D29 has produced. **Adding one is adding a row here**, in the
/// same edit that writes the `From` impls — the two exist for one reason.
///
/// `wasm_api/mirrors.rs`'s own module header carries the list in prose ("Mirrors
/// of pure types that cross to JS"); this is the executable copy, and the test
/// below fails rather than skips if either declaration stops existing, so the
/// two cannot silently disagree about what is mirrored.
///
/// Three annotated types at the boundary are deliberately **not** here, and
/// none of the three is an omission — each says so in its own doc comment, and
/// the reason differs:
///
/// * `ObjectHandle` (`2.1a`) is an imported TypeScript interface over a plain JS
///   object rather than a Rust type, so there is no second declaration to drift
///   from. Its shape is pinned where it is written, in `wasm_api/objects.rs`'s
///   `typescript_custom_section`, and checked by
///   `every_hand_written_interface_matches_the_object_the_boundary_builds`.
/// * `GumballHandle` (`4.1`) is a **composition** over two pure enums, not a
///   copy of one: there is no single pure declaration whose member list it
///   should equal, so a row here would compare the wrong halves.
/// * `Adopt` (`F3b`) is boundary-only — it has no pure declaration at all.
///
/// The distinction that decides it is whether some pure type's member list *is*
/// this type's member list. If it is, it is a row; anything else is a note in
/// the type's own doc comment saying which of these three cases it is.
const MIRRORS: [MirrorPair; 8] = [
    MirrorPair {
        file: "camera.rs",
        pure: "pub enum Projection",
        mirror: "pub enum Projection",
    },
    MirrorPair {
        file: "camera.rs",
        pure: "pub enum StandardView",
        mirror: "pub enum StandardView",
    },
    MirrorPair {
        file: "command/session.rs",
        pure: "pub enum Key",
        mirror: "pub enum PromptKey",
    },
    MirrorPair {
        file: "command/session.rs",
        pure: "pub enum Mode",
        mirror: "pub enum PromptMode",
    },
    MirrorPair {
        file: "command/session.rs",
        pure: "pub struct PromptState",
        mirror: "pub struct PromptState",
    },
    MirrorPair {
        file: "persist/export/dxf.rs",
        pure: "pub enum LayerPolicy",
        mirror: "pub enum LayerPolicy",
    },
    MirrorPair {
        file: "persist/export/dxf.rs",
        pure: "pub enum PlanCoordinates",
        mirror: "pub enum PlanCoordinates",
    },
    MirrorPair {
        file: "snap.rs",
        pure: "pub enum SnapKind",
        mirror: "pub enum SnapKind",
    },
];

/// Types a mirror renames, as `(mirror spelling, pure spelling)`.
///
/// Applied to the **mirror's** field types before comparison, so a struct whose
/// field is `Mode` in the kernel and `PromptMode` at the boundary compares
/// equal. One entry, and it should stay short: every row here is a name the two
/// sides do not share, which a reader of either file has to hold in their head.
const MIRROR_TYPE_RENAMES: [(&str, &str); 1] = [("PromptMode", "Mode")];

/// One member of a mirrored declaration: an enum variant or a struct field.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    /// The variant or field name.
    name: String,
    /// A field's type, or a variant's payload or discriminant. Empty for the
    /// plain C-like variants every mirror uses today — kept rather than dropped
    /// so that giving one a payload on a single side is a difference and not a
    /// blind spot.
    ty: String,
}

impl std::fmt::Display for Member {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.ty.is_empty() {
            true => f.write_str(&self.name),
            false => write!(f, "{}: {}", self.name, self.ty),
        }
    }
}

/// Strip a leading visibility from a struct field. Mirrors
/// [`mod_declaration`]'s handling, including the restricted forms.
fn strip_visibility(line: &str) -> &str {
    let rest = line.trim_start();
    let Some(after) = rest.strip_prefix("pub") else {
        return rest;
    };
    let after = after.trim_start();
    match after.strip_prefix('(') {
        Some(restricted) => match restricted.split_once(')') {
            Some((_, tail)) => tail.trim_start(),
            None => after,
        },
        None => after,
    }
}

/// One member line, or `None` for a line that declares none (a closing brace,
/// a blank line, the tail of something that wrapped).
///
/// `is_struct` decides where the type comes from, rather than looking for a `:`:
/// an enum variant *may* contain one, in a struct-like payload, and reading that
/// as a field would compare the wrong halves.
fn member_from(line: &str, is_struct: bool) -> Option<Member> {
    let rest = match is_struct {
        true => strip_visibility(line),
        false => line.trim_start(),
    };
    let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    let name = rest[..end].to_owned();
    let tail = rest[end..].trim_start();
    let tail = match is_struct {
        // No colon means this is not a field: a wrapped line, or an item
        // declared inside the body. Either way there is nothing to compare.
        true => tail.strip_prefix(':')?,
        false => tail,
    };
    let ty = tail
        .trim()
        .trim_end_matches(',')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some(Member { name, ty })
}

/// Whether a line declares `decl`, as a whole declaration rather than a prefix.
///
/// The boundary matters: `pub enum Mode` must not match `pub enum ModeSet`, and
/// `pub struct Prompt` must not match `pub struct PromptState`. A brace or a
/// generic parameter after the name is fine.
fn declares(line: &str, decl: &str) -> bool {
    let rest = line.trim_start().strip_prefix(decl);
    rest.is_some_and(|tail| !tail.starts_with(is_ident_char))
}

/// The members of the declaration `decl` in `source`, in declaration order, or
/// an empty list when the declaration is not there.
///
/// A pure function of the source text, like [`exported_signatures`] and
/// [`test_items`], so the failing fixtures below are synthetic sources rather
/// than edits to the tree.
///
/// Comments are stripped and literals blanked, for the same two reasons
/// [`test_items`] gives: `command/session.rs` discusses its own mirror in prose
/// three times, and a `'{'` in a literal would desynchronise the brace count
/// that finds the end of the body.
///
/// One limit, stated so nobody assumes otherwise: a member is read from **one**
/// line, so a field whose type wrapped is skipped rather than misread. Every
/// mirrored member in the tree is one line and `cargo fmt --check` is a `done`
/// leg; a wrapped member would show up as the count mismatch this returns, not
/// as a false pass, because the *other* side would still have it.
fn members_of(source: &str, decl: &str) -> Vec<Member> {
    let cleaned = strip_comments_and_literals(source);
    let lines: Vec<&str> = cleaned.lines().collect();
    let Some(start) = lines.iter().position(|line| declares(line, decl)) else {
        return Vec::new();
    };
    let is_struct = decl.split_whitespace().any(|word| word == "struct");

    let mut members = Vec::new();
    let mut depth = 0i32;
    let mut index = start;
    while index < lines.len() {
        let line = lines[index].trim();

        // Attributes are the mirror's own business -- `#[default]` on the pure
        // side, `#[wasm_bindgen]` on the other -- and are stepped over whole,
        // because one may wrap.
        if depth == 1 && starts_attribute(line) {
            let (_, after) = attribute_from(&lines, index);
            index = after.max(index + 1);
            continue;
        }
        if depth == 1 {
            if let Some(member) = member_from(line, is_struct) {
                members.push(member);
            }
        }

        depth += brace_delta(lines[index]);
        if depth <= 0 && index > start {
            break;
        }
        index += 1;
    }

    members
}

/// Rewrite a type through [`MIRROR_TYPE_RENAMES`], as whole identifiers, so
/// `Option<PromptMode>` becomes `Option<Mode>` and a type merely *containing*
/// the name does not.
fn undo_renames(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut ident = String::new();

    let flush = |ident: &mut String, out: &mut String| {
        if ident.is_empty() {
            return;
        }
        let pure = MIRROR_TYPE_RENAMES
            .iter()
            .find(|(mirror, _)| *mirror == ident.as_str())
            .map(|(_, pure)| *pure);
        out.push_str(pure.unwrap_or(ident.as_str()));
        ident.clear();
    };

    for c in ty.chars() {
        if is_ident_char(c) {
            ident.push(c);
        } else {
            flush(&mut ident, &mut out);
            out.push(c);
        }
    }
    flush(&mut ident, &mut out);
    out
}

/// Read one mirrored pure module's source.
fn mirror_source(file: &str) -> String {
    let path = PathBuf::from(src_dir()).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {} -- `MIRRORS` names a file that is not there. If a \
             pure type moved, update the row; the mirror at the boundary has to \
             move with it either way.\n{e}",
            path.display()
        )
    })
}

/// The members of a pair's two sides, with the mirror's renames undone.
fn mirror_members(pair: &MirrorPair, mirror_file: &str) -> (Vec<Member>, Vec<Member>) {
    let pure = members_of(&mirror_source(pair.file), pair.pure);
    let mirror = members_of(mirror_file, pair.mirror)
        .into_iter()
        .map(|member| Member {
            name: member.name,
            ty: undo_renames(&member.ty),
        })
        .collect();
    (pure, mirror)
}

/// Members as one line, for a failure message.
fn joined(members: &[Member]) -> String {
    members
        .iter()
        .map(Member::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn every_mirror_matches_the_pure_type_it_mirrors() {
    let wasm_api = wasm_api_source();
    let mut findings = Vec::new();

    for pair in &MIRRORS {
        let (pure, mirror) = mirror_members(pair, &wasm_api);

        // Anti-vacuity, per pair and in both directions. Two empty lists are
        // equal, so a `MIRRORS` row whose declaration text has gone stale would
        // otherwise pass by reading nothing -- which is exactly how a
        // source-text check goes on passing after it stops working.
        assert!(
            !pure.is_empty(),
            "`{}` declares no members in {}, so this row reads nothing and \
             proves nothing. Either the declaration was renamed -- update the \
             row -- or the type is gone, in which case its mirror in \
             the boundary should be too.",
            pair.pure,
            pair.file
        );
        assert!(
            !mirror.is_empty(),
            "`{}` declares no members under crate/src/wasm_api, so this row \
             reads nothing \
             and proves nothing. Update the row if the mirror was renamed; \
             delete it, and the mirror, if `{}` no longer crosses to JS.",
            pair.mirror,
            pair.pure
        );

        if pure != mirror {
            findings.push(format!(
                "  {} ({}) vs {} (crate/src/wasm_api)\n    pure:   {}\n    mirror: {}",
                pair.pure,
                pair.file,
                pair.mirror,
                joined(&pure),
                joined(&mirror),
            ));
        }
    }

    assert!(
        findings.is_empty(),
        "D29 drift -- {} mirror(s) no longer match the pure type they \
         mirror:\n\n{}\n\n\
         A mirror exists because invariant 1 forbids the pure module from \
         carrying `wasm_bindgen`, and it is a hand-written copy: the compiler \
         catches a member *added* to the kernel type, because the `From` impls \
         are exhaustive, and nothing catches a rename, a reorder or a retyped \
         field. A reorder is the expensive one -- `wasm-bindgen` exports a \
         C-like enum as its discriminants, so swapping two variants changes \
         what every existing JavaScript call means with no error anywhere.\n\n\
         Fix the mirror, not this test. If the difference is intended -- a \
         deliberate rename at the boundary -- declare it: a renamed *type* is a \
         `MIRRORS` row, a renamed *field type* is a `MIRROR_TYPE_RENAMES` \
         entry. A renamed or reordered *member* is not declarable and is not \
         meant to be: the member list is the ABI.",
        findings.len(),
        findings.join("\n\n"),
    );
}

// ---------------------------------------------------------------------------
// Tests of the mirror reader
//
// The tree is clean, so the gate above passes by finding nothing. Each of the
// three drifts the compiler cannot see therefore has a synthetic failing
// fixture, and the reorder has one built from the real files -- a guard that has
// never once failed is how `TOOL-2` first shipped broken.
// ---------------------------------------------------------------------------

/// A pure declaration and a mirror of it that agree, as source text. The
/// fixtures below perturb one side and assert the reader reports it.
const PURE_FIXTURE: &str = "\
#[derive(Clone, Debug, Default, PartialEq, Eq)]\n\
pub struct PromptState {\n    \
    pub mode: Mode,\n    \
    pub command: Option<String>,\n    \
    pub keywords: Vec<String>,\n\
}\n";

const MIRROR_FIXTURE: &str = "\
#[wasm_bindgen(getter_with_clone)]\n\
#[derive(Clone, Debug, Default, PartialEq, Eq)]\n\
pub struct PromptState {\n    \
    pub mode: PromptMode,\n    \
    pub command: Option<String>,\n    \
    pub keywords: Vec<String>,\n\
}\n";

fn read(source: &str, decl: &str) -> Vec<Member> {
    members_of(source, decl)
        .into_iter()
        .map(|member| Member {
            name: member.name,
            ty: undo_renames(&member.ty),
        })
        .collect()
}

#[test]
fn a_matching_mirror_is_not_a_finding() {
    let pure = read(PURE_FIXTURE, "pub struct PromptState");
    let mirror = read(MIRROR_FIXTURE, "pub struct PromptState");

    assert_eq!(
        joined(&pure),
        "mode: Mode, command: Option<String>, keywords: Vec<String>",
        "the reader does not read a struct body the way this file assumes"
    );
    // The rename is undone rather than tolerated: the mirror's `PromptMode`
    // compares as `Mode`, and nothing else about the two declarations -- the
    // `#[wasm_bindgen]`, the extra derive -- is compared at all.
    assert_eq!(pure, mirror);
}

#[test]
fn a_renamed_a_reordered_and_a_retyped_member_are_all_findings() {
    let pure = read(PURE_FIXTURE, "pub struct PromptState");

    let cases: [(&str, &str); 4] = [
        (
            "a field renamed on the mirror side",
            "pub struct PromptState {\n    pub prompt_mode: PromptMode,\n    pub command: Option<String>,\n    pub keywords: Vec<String>,\n}\n",
        ),
        (
            // The silent one: same names, same types, different ABI.
            "two fields reordered",
            "pub struct PromptState {\n    pub command: Option<String>,\n    pub mode: PromptMode,\n    pub keywords: Vec<String>,\n}\n",
        ),
        (
            "a field retyped",
            "pub struct PromptState {\n    pub mode: PromptMode,\n    pub command: String,\n    pub keywords: Vec<String>,\n}\n",
        ),
        (
            "a field dropped",
            "pub struct PromptState {\n    pub mode: PromptMode,\n    pub command: Option<String>,\n}\n",
        ),
    ];

    for (what, drifted) in cases {
        assert_ne!(
            pure,
            read(drifted, "pub struct PromptState"),
            "{what} was not reported"
        );
    }

    // ...and the check is not merely "anything different fails": adding the
    // `#[wasm_bindgen]` attribute and a derive, which every real mirror does,
    // is not a difference.
    assert_eq!(pure, read(MIRROR_FIXTURE, "pub struct PromptState"));
}

#[test]
fn an_added_or_reordered_variant_is_a_finding() {
    let pure = "pub enum Projection {\n    Perspective,\n    Orthographic,\n}\n";

    for (what, drifted) in [
        (
            "a variant added to one side only",
            "pub enum Projection {\n    Perspective,\n    Orthographic,\n    TwoPoint,\n}\n",
        ),
        (
            // What `Toolbar.svelte` sends as the number 1 changes meaning.
            "two variants swapped",
            "pub enum Projection {\n    Orthographic,\n    Perspective,\n}\n",
        ),
        (
            "a variant renamed",
            "pub enum Projection {\n    Perspective,\n    Ortho,\n}\n",
        ),
        (
            "a variant given a payload",
            "pub enum Projection {\n    Perspective,\n    Orthographic(f64),\n}\n",
        ),
        (
            "a variant given an explicit discriminant",
            "pub enum Projection {\n    Perspective = 3,\n    Orthographic,\n}\n",
        ),
    ] {
        assert_ne!(
            read(pure, "pub enum Projection"),
            read(drifted, "pub enum Projection"),
            "{what} was not reported"
        );
    }

    // An attribute on a variant is the pure `Mode`'s shape (`#[default]`) and
    // must not read as a member of its own.
    assert_eq!(
        read(pure, "pub enum Projection"),
        read(
            "pub enum Projection {\n    #[default]\n    Perspective,\n    Orthographic,\n}\n",
            "pub enum Projection"
        )
    );
}

#[test]
fn the_gate_would_catch_a_reorder_of_the_real_enum() {
    // The strongest fixture available, and the shape
    // `the_gate_would_have_caught_the_breach_it_exists_for` established: the
    // *real* files, with one of them perturbed. A synthetic source only proves
    // the reader can read what this test wrote.
    let wasm_api = wasm_api_source();
    let pair = MirrorPair {
        file: "camera.rs",
        pure: "pub enum Projection",
        mirror: "pub enum Projection",
    };
    let (pure, mirror) = mirror_members(&pair, &wasm_api);
    assert_eq!(pure, mirror, "the real pair does not match; fix that first");

    // Swap the mirror's two variants, exactly as a careless edit would, and
    // nothing else. Both still compile, both still convert, and JavaScript's
    // `Projection.Orthographic` silently becomes perspective.
    const DECLARED: &str = "pub enum Projection {\n    Perspective,\n    Orthographic,\n}";
    // The anchor is checked by `contains` rather than by comparing the two
    // sources: an `assert_ne!` over them prints the whole concatenated
    // boundary twice, which is a red nobody can read.
    assert!(
        wasm_api.contains(DECLARED),
        "the mirror is no longer written the way this fixture perturbs \
         ({DECLARED:?}) -- re-point it at the real declaration rather than \
         deleting it"
    );
    let swapped = wasm_api.replace(
        DECLARED,
        "pub enum Projection {\n    Orthographic,\n    Perspective,\n}",
    );
    let (_, reordered) = mirror_members(&pair, &swapped);
    assert_ne!(pure, reordered, "a reordered real mirror was not reported");
}

#[test]
fn a_declaration_is_matched_whole_and_a_missing_one_reads_nothing() {
    // `Prompt` and `PromptState` are both real declarations in
    // `command/session.rs`, and a prefix match would read the wrong body.
    let session = mirror_source("command/session.rs");
    let prompt = members_of(&session, "pub struct Prompt");
    let state = members_of(&session, "pub struct PromptState");
    assert!(!prompt.is_empty() && !state.is_empty());
    assert_ne!(
        prompt, state,
        "`pub struct Prompt` read `PromptState`'s body, so the boundary check \
         in `declares` is not working"
    );

    // A declaration that is not there reads nothing, which is what the gate's
    // anti-vacuity assertions turn into a failure rather than a silent pass.
    assert!(members_of(&session, "pub struct NotThere").is_empty());

    // Prose about a declaration is not the declaration: `mirrors.rs`'s header
    // discusses its mirrors, so comment stripping is load-bearing here too.
    assert!(members_of(
        "//! pub enum Projection {\n//!     Perspective,\n//! }\n",
        "pub enum Projection"
    )
    .is_empty());
}

// ---------------------------------------------------------------------------
// D29's bill again, in the one place `MIRRORS` cannot reach: a plain object and
// the TypeScript that describes it (`F2`)
//
// `2.1a` chose a **plain JavaScript object** over a `wasm_bindgen` class for
// `ObjectHandle`, so that a value parked in a reactive list owes no `free()`.
// The cost it recorded is that `wasm-bindgen` then generates no type for it:
// the interface is hand-written in a `typescript_custom_section` and the object
// is hand-built with `Reflect::set`, and **the two are copies of one shape with
// no compiler between them**. `F2` added a second such pair (`ObjectSummary`),
// which is the point at which a checker is worth more than a comment — the same
// threshold D29 set for `MIRRORS`.
//
// What drifts, and why nothing else sees it:
//
// * A field **renamed in the interface** compiles: TypeScript believes the
//   declaration, the chrome reads `summary.label`, and the object carries
//   `name`. The value is `undefined` at run time, which in Svelte renders as
//   an empty row rather than as an error.
// * A field **renamed in the builder** is the same failure from the other end,
//   and `cargo check` is happy: `Reflect::set` takes any string.
// * A field **added to the builder** and not declared is invisible to every
//   consumer, which is a field that does not exist as far as the chrome is
//   concerned.
//
// The check is containment in both directions between the interface fields and
// the keys the boundary writes. It is deliberately *not* per interface: which
// builder fills which interface is a fact about function bodies, and reading
// that would mean parsing Rust rather than scanning it. Two sets, both
// directions, is enough to catch every rename — a renamed field leaves the old
// name declared-but-unwritten *and* the new one written-but-undeclared.
// ---------------------------------------------------------------------------

/// The functions that write a key onto a plain object bound for JavaScript.
///
/// **A new writer helper is a new entry here.** Nothing enforces that directly,
/// and nothing needs to: a field written through a helper this list does not
/// know is a field the gate below reports as declared-but-never-written, and the
/// failure message says where to look.
const PLAIN_OBJECT_WRITERS: [&str; 2] = ["set_u32", "set_value"];

/// One hand-written TypeScript interface from a `typescript_custom_section`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TsInterface {
    /// The interface's name, for the failure message.
    name: String,
    /// Its field names, in declaration order.
    fields: Vec<String>,
}

/// Every `export interface` declared in `source`, with its field names.
///
/// A line scanner over the raw source, not over
/// [`strip_comments_and_literals`]: the interfaces live *inside* raw string
/// literals, which blanking would erase entirely. JSDoc lines are skipped by
/// shape (`/`, `*`) rather than by lexing, because inside a raw string they are
/// not Rust comments and the Rust comment lexer leaves them alone.
fn ts_interfaces(source: &str) -> Vec<TsInterface> {
    let mut interfaces = Vec::new();
    let mut current: Option<TsInterface> = None;

    for line in source.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("export interface ") {
            let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
            current = Some(TsInterface {
                name: rest[..end].to_owned(),
                fields: Vec::new(),
            });
            continue;
        }
        let Some(interface) = current.as_mut() else {
            continue;
        };
        if line.starts_with('}') {
            interfaces.push(current.take().expect("just borrowed"));
            continue;
        }
        // A JSDoc block: `/**`, its `*` continuations and its ` */`. Not a
        // field, and its prose says field names out loud.
        if line.starts_with('*') || line.starts_with('/') {
            continue;
        }
        if let Some(field) = ts_field(line) {
            interface.fields.push(field);
        }
    }

    interfaces
}

/// The field name a TypeScript member line declares, or `None`.
///
/// `readonly` is stripped because every field the boundary writes carries it —
/// these objects are values, and the chrome must not write back into one — and
/// an optional marker is stripped so `label?: string` and `label: string`
/// compare as one name.
fn ts_field(line: &str) -> Option<String> {
    let (before, _) = line.split_once(':')?;
    let name = before
        .trim()
        .strip_prefix("readonly ")
        .unwrap_or(before.trim())
        .trim()
        .trim_end_matches('?');
    let ok = !name.is_empty() && name.chars().all(is_ident_char);
    ok.then(|| name.to_owned())
}

/// Every key `source` writes onto a plain object: the first string literal
/// argument of a call to one of [`PLAIN_OBJECT_WRITERS`].
///
/// A byte scan rather than a line scan, because `cargo fmt` wraps a call whose
/// arguments are long — `set_value(&summary, "extent", ...)` is four lines in
/// `wasm_api/objects.rs` — so the key is routinely not on the same line as the
/// callee.
/// Comments are stripped first: the module header discusses these calls.
///
/// A call with no string literal before its closing parenthesis contributes
/// nothing, which is what makes the helpers' own definitions and their internal
/// forwarding calls invisible here.
fn written_keys(source: &str) -> Vec<String> {
    let cleaned = strip_comments(source);
    let src = cleaned.as_bytes();
    let mut keys = Vec::new();

    for writer in PLAIN_OBJECT_WRITERS {
        let mut from = 0;
        while let Some(at) = find_from(src, writer.as_bytes(), from) {
            from = at + writer.len();
            // A whole identifier, so `set_value` does not match `my_set_value`,
            // and it must be a call rather than a mention.
            if at > 0 && is_ident_byte(src[at - 1]) {
                continue;
            }
            if src.get(from) != Some(&b'(') {
                continue;
            }
            if let Some(key) = first_literal_in_call(src, from + 1) {
                keys.push(key);
            }
        }
    }

    keys.sort();
    keys.dedup();
    keys
}

/// The first string literal between `open` and the parenthesis that closes the
/// call, or `None` if the call has none.
fn first_literal_in_call(src: &[u8], open: usize) -> Option<String> {
    let mut depth = 1usize;
    let mut i = open;
    while i < src.len() {
        match src[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return None;
                }
            }
            b'"' => {
                let start = i + 1;
                let mut end = start;
                while end < src.len() && src[end] != b'"' {
                    // An escape cannot appear in a key and is stepped over
                    // rather than interpreted: what matters is where the
                    // literal ends.
                    end += if src[end] == b'\\' { 2 } else { 1 };
                }
                return std::str::from_utf8(src.get(start..end.min(src.len()))?)
                    .ok()
                    .map(str::to_owned);
            }
            _ => {}
        }
        i += 1;
    }
    None
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn every_hand_written_interface_matches_the_object_the_boundary_builds() {
    let wasm_api = wasm_api_source();
    let interfaces = ts_interfaces(&wasm_api);
    let keys = written_keys(&wasm_api);

    // Anti-vacuity, both halves. Two empty sets satisfy every containment
    // there is, which is exactly how a source-text check goes on passing after
    // it stops reading anything.
    assert!(
        !interfaces.is_empty(),
        "no `export interface` was found under crate/src/wasm_api, so this \
         check reads \
         nothing and proves nothing. If the plain-object boundary is gone, \
         delete this gate; if it moved, re-point it."
    );
    assert!(
        !keys.is_empty(),
        "no plain-object key was found under crate/src/wasm_api. \
         `PLAIN_OBJECT_WRITERS` \
         names the functions that write one; if the writer was renamed, update \
         that list."
    );

    let mut findings = Vec::new();
    for interface in &interfaces {
        assert!(
            !interface.fields.is_empty(),
            "`export interface {}` declares no fields, so it describes nothing",
            interface.name
        );
        for field in &interface.fields {
            if !keys.contains(field) {
                findings.push(format!(
                    "  {}.{field} is declared and never written",
                    interface.name
                ));
            }
        }
    }
    let declared: Vec<&String> = interfaces
        .iter()
        .flat_map(|interface| interface.fields.iter())
        .collect();
    for key in &keys {
        if !declared.contains(&key) {
            findings.push(format!(
                "  \"{key}\" is written onto a plain object and no interface declares it"
            ));
        }
    }

    assert!(
        findings.is_empty(),
        "{} plain-object field(s) disagree with the TypeScript that describes \
         them:\n\n{}\n\n\
         A plain object crossing to JS (`2.1a`) has a hand-written interface in \
         a `typescript_custom_section` and a hand-written builder using \
         `Reflect::set`, and nothing between them: the chrome believes the \
         declaration and reads `undefined`, which renders as a blank row rather \
         than as an error. Fix the pair, not this test. A key written through a \
         helper this gate does not know is the other way to reach this message \
         -- see `PLAIN_OBJECT_WRITERS`.",
        findings.len(),
        findings.join("\n"),
    );
}

// ---------------------------------------------------------------------------
// Tests of the interface reader
//
// The tree is clean, so the gate above passes by finding nothing. Each drift it
// exists for therefore has a fixture, and the last one is built from the real
// file for the reason `the_gate_would_catch_a_reorder_of_the_real_enum` gives.
// ---------------------------------------------------------------------------

/// An interface and the builder that fills it, as `wasm_api/objects.rs` writes
/// them —
/// JSDoc, wrapped call and all.
const PLAIN_OBJECT_FIXTURE: &str = "\
const OBJECT_HANDLE_TS: &str = r#\"\n\
/**\n\
 * A handle. `index` is an arena slot: prose naming a field is not a field.\n\
 */\n\
export interface ObjectHandle {\n    \
    readonly index: number;\n    \
    readonly generation: number;\n\
}\n\
\"#;\n\
impl From<ObjectId> for ObjectHandle {\n    \
    fn from(id: ObjectId) -> Self {\n        \
        set_u32(&object, \"index\", id.index());\n        \
        set_value(\n            \
            &object,\n            \
            \"generation\",\n            \
            &JsValue::from_f64(1.0),\n        \
        );\n    \
    }\n\
}\n";

#[test]
fn the_interface_reader_reads_fields_and_not_prose() {
    let interfaces = ts_interfaces(PLAIN_OBJECT_FIXTURE);
    assert_eq!(interfaces.len(), 1, "{interfaces:?}");
    assert_eq!(interfaces[0].name, "ObjectHandle");
    assert_eq!(interfaces[0].fields, vec!["index", "generation"]);

    // The wrapped call is the one a line scanner would miss, and `cargo fmt`
    // produces it whenever the arguments are long.
    assert_eq!(
        written_keys(PLAIN_OBJECT_FIXTURE),
        vec!["generation", "index"]
    );
}

#[test]
fn a_renamed_field_on_either_side_is_a_finding() {
    let declared = |source: &str| -> Vec<String> {
        ts_interfaces(source)
            .into_iter()
            .flat_map(|interface| interface.fields)
            .collect()
    };

    // Renamed in the interface: the builder still writes `index`.
    let interface_renamed = PLAIN_OBJECT_FIXTURE.replace("readonly index", "readonly slot");
    assert_ne!(interface_renamed, PLAIN_OBJECT_FIXTURE);
    assert!(!written_keys(&interface_renamed).contains(&"slot".to_owned()));
    assert!(declared(&interface_renamed).contains(&"slot".to_owned()));

    // Renamed in the builder: the interface still declares `index`.
    let builder_renamed = PLAIN_OBJECT_FIXTURE.replace("\"index\"", "\"slot\"");
    assert_ne!(builder_renamed, PLAIN_OBJECT_FIXTURE);
    assert!(!declared(&builder_renamed).contains(&"slot".to_owned()));
    assert!(written_keys(&builder_renamed).contains(&"slot".to_owned()));
}

/// The stem the rename self-test renames a real interface field *to*.
///
/// Two properties, and the second is the one `TOOL-90` exists for:
///
/// * It is a valid TypeScript identifier, because [`ts_field`] reads only
///   those. A deliberately illegal key would be skipped by the reader rather
///   than reported by the gate, so the renamed field would *vanish* instead of
///   drifting and the fixture would prove nothing.
/// * **No key the boundary writes can equal it** — established by construction
///   in [`unwritten_marker`], not by trusting today's source.
///
/// That second property used to be a bet on the boundary's vocabulary: the
/// fixture renamed `label` to `name`, so it held only while no object wrote a
/// key called `name`. `1.8` wrote one, this test went red with "a renamed real
/// interface field was not reported" — a message naming neither the
/// perturbation nor the field — and the tree was returned to green by spelling
/// a Level's field `label`. **A production key was named after a test
/// fixture.** A perturbation a reader can validate from the fixture alone
/// cannot send that bill again.
///
/// The general rule, for the next perturbation written here (D12): prefer one
/// whose invalidity is provable from the fixture, and where that is impossible
/// say in the assertion message which production fact the fixture is betting
/// on. Several fixtures above perturb real source; this is the only one whose
/// bet a legal edit elsewhere could lose.
const RENAME_FIXTURE_STEM: &str = "purityRenameFixtureNeverWritten";

/// [`RENAME_FIXTURE_STEM`], extended until no key in `keys` equals it.
///
/// Underscores, because [`is_ident_char`] accepts them, so the extended marker
/// is still a field the interface reader sees. It terminates: each extension
/// is longer than the key that forced it, and `keys` is finite.
fn unwritten_marker(keys: &[String]) -> String {
    let mut marker = RENAME_FIXTURE_STEM.to_owned();
    while keys.iter().any(|key| key == &marker) {
        marker.push('_');
    }
    marker
}

/// The self-test for the rename the gate above exists to catch: perturb the
/// **real** boundary, and assert the gate reports that perturbation and
/// nothing else.
///
/// **Watched fail, not merely observed to pass** (`TOOL-90`, 2026-08-11). Each
/// break below was injected, run, and reverted:
///
/// | Injected | Result |
/// | --- | --- |
/// | `written_keys` also returns every *declared* field — a checker blind to a rename | red, naming `LevelSummary.label` and the marker |
/// | `ts_field` drops the marker — the reader stops seeing the renamed field | red, naming both causes it can have |
/// | `ANCHOR` points at a declaration the boundary does not hold | red, at the anchor guard, printing the anchor |
/// | [`RENAME_FIXTURE_STEM`] set to `label`, a key the boundary really writes | **green** — [`unwritten_marker`] extends past the collision |
///
/// The last row is the property this test used to lack: its perturbation is
/// now valid whatever the boundary spells its keys.
#[test]
fn the_gate_would_catch_a_rename_in_the_real_boundary() {
    /// The real declaration the fixture perturbs. Two interfaces spell a field
    /// this way, so the rename is a `replacen` of the first — the one
    /// [`wasm_api_source`] reaches first in `BOUNDARY_MODULES` order — and the
    /// interface that ends up holding the marker is read back out of the
    /// perturbed source rather than named here, where it could go stale.
    const ANCHOR: &str = "readonly label: string;";

    let wasm_api = wasm_api_source();
    let keys = written_keys(&wasm_api);

    // The gate's declared-but-never-written direction, re-derived from
    // whatever source it is handed -- **both** halves, the interfaces and the
    // keys. Reading the keys once from the unperturbed source instead would
    // leave this fixture green against a `written_keys` that had stopped
    // distinguishing a written key from a declared field, which is one of the
    // ways the gate can break (watched: 2026-08-11).
    let gate_findings = |source: &str| -> Vec<String> {
        let written = written_keys(source);
        ts_interfaces(source)
            .into_iter()
            .flat_map(|interface| interface.fields)
            .filter(|field| !written.contains(field))
            .collect()
    };

    let already = gate_findings(&wasm_api);
    assert!(
        already.is_empty(),
        "the real boundary already disagrees ({already:?} declared and never \
         written), so this self-test cannot tell its own perturbation from \
         that. Fix the gate's finding first"
    );

    // A key no builder writes, by construction rather than by assumption.
    let marker = unwritten_marker(&keys);
    assert!(
        !keys.contains(&marker),
        "`unwritten_marker` returned `{marker}`, which the boundary does write \
         -- the perturbation below would go unreported for a reason that has \
         nothing to do with the gate"
    );

    // Rename one real field, in the interface only, exactly as a careless edit
    // would. `replacen` and not `replace`: the fixture perturbs the one
    // declaration it names, not every interface that happens to spell a field
    // the same way.
    //
    // The anchor is checked by `contains` and not by comparing the two
    // sources: an `assert_ne!` over them prints the whole concatenated
    // boundary twice, which is a red nobody can read.
    assert!(
        wasm_api.contains(ANCHOR),
        "this fixture renames `{ANCHOR}` and the boundary no longer declares \
         any field that way. Re-point it at a declaration that is really \
         there rather than deleting it: this is what proves the gate bites"
    );
    let renamed = wasm_api.replacen(ANCHOR, &format!("readonly {marker}: string;"), 1);

    let perturbed_interfaces = ts_interfaces(&renamed);
    let perturbed = perturbed_interfaces
        .iter()
        .find(|interface| interface.fields.iter().any(|field| field == &marker))
        .unwrap_or_else(|| {
            panic!(
                "the fixture renamed `{ANCHOR}` to `{marker}` and \
                 `ts_interfaces` then declares it nowhere. Either the anchor \
                 text is no longer inside an `export interface` -- so this \
                 fixture is perturbing prose and proves nothing -- or the \
                 interface reader has stopped reading a field it should read, \
                 which is the gate itself being broken"
            )
        });
    assert_eq!(
        gate_findings(&renamed),
        [marker.as_str()],
        "renaming `{}.label` to `{marker}` -- a key no builder writes -- left \
         the gate reporting something other than exactly that field, so \
         `every_hand_written_interface_matches_the_object_the_boundary_builds` \
         would not have caught the rename it exists for",
        perturbed.name,
    );
}
