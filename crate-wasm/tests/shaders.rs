//! WGSL gate (`TOOL-6`).
//!
//! `renderer.rs` hands every shader to `device.create_shader_module`, which
//! compiles it **in the browser, at runtime**. Before this file existed, a
//! syntax error, a `@location` that disagreed with the vertex buffer, or a
//! reordered uniform field passed `cargo test`, `clippy -D warnings`,
//! `cargo fmt --check` *and* the wasm32 check — all four legs of
//! `scripts/task.sh done` — and first appeared as a blank canvas with a console
//! message no gate reads.
//!
//! This is an integration test rather than a `scripts/check_shaders.sh` called
//! from CI (the alternative `TOOL-6` weighed) because `done` runs it: a broken
//! shader is caught before the agent that broke it marks the task complete,
//! not after a push. See PLAN.md under `TOOL-6` for the dependency decision.
//!
//! Seven failure classes are covered — the three named in `TOOL-6`, the one
//! `TOOL-18` added, the two `TOOL-24` closed, and the one `TOOL-515` closed:
//!
//! 1. **The shader is not valid WGSL** — `parse_and_validate`.
//! 2. **A uniform field moved** — WGSL member offsets and struct size are
//!    compared against `uniforms::Globals` / `uniforms::ObjectData`. Validation
//!    alone cannot catch this: both sides are individually legal.
//! 3. **A vertex attribute disagrees with the buffer** — WGSL `@location`
//!    bindings are compared against the layout the pipeline binds.
//! 4. **A shader no pipeline uses, or a pipeline whose shader is gone** —
//!    `pair_shaders`. See below.
//! 5. **A `@group` / `@binding` the pipeline layout does not provide** —
//!    every bound global variable is looked up in `uniforms::UNIFORM_BLOCKS`.
//! 6. **A vertex attribute of the wrong *format*** — a `vec3<f32>` input fed by
//!    a four-component attribute, or the reverse.
//! 7. **A derivative-needing builtin under non-uniform control flow** —
//!    `textureSampleCompare` (or `textureSample`, `fwidth`, …) called from an
//!    `if` whose condition is per-fragment. The WGSL spec forbids it and the
//!    browser rejects the module at `createShaderModule` — but naga's own
//!    validator does not (`TOOL-515`).
//!
//! # Class 7, the one naga will not check for us (`TOOL-515`)
//!
//! `TOOL-412` put the sun-shadow PCF tap inside `if (diffuse > 0.0)` in
//! `mesh.wgsl`, and `diffuse` derives from a per-fragment varying — the exact
//! non-uniform-control-flow shape class 7 is. Naga's analyzer computes the
//! uniformity of every expression and knows the rule, but since naga #2515
//! ("temporarily disable uniformity analysis for the fragment stage",
//! 2024) the uniformity REQUIREMENT flags on derivative-needing expressions
//! are zeroed at compile time — so `ValidationFlags::all()` passes the module,
//! here AND inside `wgpu-core`, and the rejection comes from Dawn/Tint in the
//! browser instead. The model never drew (user-reported 2026-08-19). Crates.io
//! tops out at naga 30.0.0, so no pin or upgrade restores the check; upstream
//! main (naga #2703) proposes reporting it as a *warning*, which this gate
//! could not fail on either. Class 7 is therefore checked here:
//! [`uniform_control_flow_findings`] runs naga's own per-expression uniformity
//! analysis (kept for texture/sampler pairing and compute-stage barriers, so
//! the hard part is naga's and stays current) and walks the statement tree
//! itself, tracking which `if`/`switch` conditions are non-uniform.
//!
//! # The last blind half (`TOOL-24`)
//!
//! Classes 5 and 6 were unchecked for as long as they were because
//! `renderer.rs` and `scene.rs` are `#[cfg(target_arch = "wasm32")]`: a
//! `wgpu::VertexBufferLayout` and a bind group layout cannot be read from the
//! host at all, so this file's own header used to say so and stop there. A
//! `@group(1)` written where the pipeline binds group 0, or a four-float
//! attribute declared for a `vec3<f32>`, passed `cargo test`, `clippy -D
//! warnings`, `cargo fmt --check`, the wasm32 check, both CI jobs and every one
//! of `TOOL-6` / `TOOL-12` / `TOOL-18` / `TOOL-23` — and appeared as a blank
//! canvas with a console message no gate reads.
//!
//! The fix was not to reach into those files but to move what they were hiding.
//! `uniforms::UNIFORM_BLOCKS`, `MESH_VERTEX_LAYOUT` and `OVERLAY_VERTEX_LAYOUT`
//! are **plain data in a pure module**, `renderer.rs` and `scene.rs` build their
//! descriptors *from* them, and this file compares the shaders against the same
//! values. The consuming half is what makes the comparison mean anything: a
//! table nothing binds would be `TOOL-18`'s defect one level up — a green report
//! against a declaration no pipeline uses.
//!
//! Which leaves one link this file cannot see, stated so nobody assumes
//! otherwise: that `renderer.rs` and `scene.rs` really do build from the table.
//! That is held by construction — the literals are gone, and the vertex arrays
//! are `const`-evaluated from it — and by `crate/tests/purity.rs`, not by an
//! assertion here.
//!
//! Shaders are discovered by reading the directory, not from a list, so a new
//! `.wgsl` file is covered the moment it is added.
//!
//! # Which shaders are *used* (`TOOL-18`)
//!
//! That last property is what made failure class 4 invisible for as long as it
//! was: the directory says which shaders **exist**, and nothing said which ones
//! a pipeline can **reach**. `renderer.rs` names three by hand in `include_str!`
//! calls, and until `TOOL-18` the two lists were never compared — so a shader
//! renamed on one side, or left behind by a deleted pipeline, would be parsed,
//! validated and layout-checked on every `done` for the rest of the project
//! while no pipeline could reach it.
//!
//! Worse than merely unnoticed, it was **mis-verified**: the vertex-input test
//! selected the expected vertex struct by file name with a `_` fallback arm to
//! `geometry::Vertex`, so an orphan was asserted against a buffer nothing binds
//! and the gate reported *green* rather than staying silent. That arm now lists
//! the real file names and panics on anything else; the pairing below is what
//! makes that panic reachable only by a shader a pipeline genuinely uses.
//!
//! The scan is **textual**, and that is not a shortcut. `crate/src/lib.rs`
//! declares `mod renderer;` under `#[cfg(target_arch = "wasm32")]` and without
//! `pub`, so no integration test can link it, reflect over it, or read a
//! constant out of it on any target. Reading the source as a string is the only
//! route from the host, and this file already reads from disk, so it adds no
//! capability and no dependency. `renderer.rs` is read, never written.

use std::collections::BTreeSet;
use std::mem::{offset_of, size_of};
use std::path::PathBuf;

use aurora::uniforms::{
    Globals, ObjectData, ResourceKind, VertexLayout, MESH_VERTEX_LAYOUT, OVERLAY_VERTEX_LAYOUT,
    RESOURCE_BINDINGS, UNIFORM_BLOCKS,
};
use naga::valid::{Capabilities, FunctionInfo, ModuleInfo, ValidationFlags, Validator};
use naga::{Binding, Handle, Module, ScalarKind, StructMember, TypeInner};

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

/// `include_str!` in `renderer.rs` resolves relative to `src/`, so the shaders
/// live beside it rather than in a top-level `shaders/`.
fn shader_dir() -> String {
    format!("{}/src/shaders", manifest_dir())
}

/// The one file that says which shaders are *used*. Read as text: `mod renderer`
/// is private and `#[cfg(target_arch = "wasm32")]`, so it cannot be linked here.
fn renderer_src() -> String {
    format!("{}/src/renderer.rs", manifest_dir())
}

/// The entry point names `renderer.rs` asks every pipeline for. Renaming one
/// in WGSL validates cleanly and then fails at pipeline creation, in the
/// browser, with nothing on the host to notice.
const ENTRY_POINTS: [(&str, naga::ShaderStage); 2] = [
    ("vs_main", naga::ShaderStage::Vertex),
    ("fs_main", naga::ShaderStage::Fragment),
];

/// One uniform block, described from the Rust side: the WGSL struct it must
/// agree with, `size_of` of the Rust struct, and each field's name paired with
/// its `offset_of!`.
struct UniformLayout {
    wgsl_name: &'static str,
    rust_size: usize,
    fields: Vec<(&'static str, usize)>,
}

/// Every `*.wgsl` under `SHADER_DIR`, as `(file name, source)`, sorted so
/// failures report in a stable order.
fn shader_sources() -> Vec<(String, String)> {
    let dir = PathBuf::from(shader_dir());
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| e.expect("cannot read a directory entry").path());

    let mut sources: Vec<(String, String)> = entries
        .filter(|p| p.extension().is_some_and(|e| e == "wgsl"))
        .map(|p| {
            let source =
                std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {p:?}: {e}"));
            let name = p
                .file_name()
                .expect("a file path has a file name")
                .to_string_lossy()
                .into_owned();
            (name, source)
        })
        .collect();
    sources.sort();

    // Anti-vacuity. Every test below iterates this list, so a wrong path or a
    // moved directory would turn the whole gate into a silent no-op -- which is
    // the way TOOL-2 first shipped broken.
    assert!(
        !sources.is_empty(),
        "no .wgsl files found under {} -- this gate would pass vacuously",
        dir.display()
    );
    sources
}

/// The text of `renderer.rs`.
fn renderer_source() -> String {
    let renderer_src = renderer_src();
    std::fs::read_to_string(&renderer_src)
        .unwrap_or_else(|e| panic!("cannot read {renderer_src}: {e}"))
}

/// Which shaders a pipeline can reach, and which it cannot.
///
/// The two failure directions are separate fields on purpose. An orphan and a
/// dangling include are different defects with different fixes, and a check that
/// collapsed them into one boolean would re-create `TOOL-18` one level up.
/// Every field is sorted, so a failure reports in a stable order.
#[derive(Debug, PartialEq, Eq)]
struct Pairing {
    /// On disk *and* reached by an `include_str!`.
    paired: Vec<String>,
    /// On disk, reached by nothing: validated on every `done`, bound by no
    /// pipeline. This is the defect the row was filed for.
    orphaned: Vec<String>,
    /// Reached by an `include_str!`, absent from disk. A compile error in the
    /// real tree — but only because `include_str!` is a macro, so asserting
    /// just the other direction would leave this resting on an accident.
    unresolved: Vec<String>,
}

/// Every `shaders/<name>` path handed to `include_str!` in `source`, as bare
/// file names.
///
/// Deliberately conservative: anything that is not a plain `include_str!` on a
/// simple double-quoted literal is skipped rather than guessed at. Skipping
/// fails *safe* — a missed include shows up as an orphan on the other side of
/// `pair_shaders`, which is a loud failure, not a silent pass.
fn included_shader_names(source: &str) -> BTreeSet<String> {
    const CALL: &str = "include_str!";
    const PREFIX: &str = "shaders/";

    let mut names = BTreeSet::new();
    let mut rest = source;
    while let Some(at) = rest.find(CALL) {
        // Advance first and unconditionally: every `continue` below must still
        // make progress or this loop does not terminate.
        rest = &rest[at + CALL.len()..];

        let Some(open) = rest.find('"') else { break };
        // Only whitespace and one opening delimiter may sit between the bang and
        // the literal -- `include_str!(`, `include_str! [`, or a rustfmt-wrapped
        // newline. Anything else (a raw string, a `concat!`, a macro-built path)
        // is not a form this scan understands, so it declines to read it.
        if !rest[..open]
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{'))
        {
            continue;
        }

        let after = &rest[open + 1..];
        let Some(close) = after.find('"') else { break };
        let literal = &after[..close];
        rest = &after[close + 1..];

        if let Some(name) = literal.strip_prefix(PREFIX) {
            names.insert(name.to_owned());
        }
    }
    names
}

/// Compare the shaders that exist against the shaders a pipeline uses.
///
/// Pure in both arguments — `dir_listing` is the `.wgsl` file names under
/// `SHADER_DIR`, `renderer_source` the text of `renderer.rs` — so both failure
/// directions can be provoked with synthetic input. All three real shaders are
/// paired today, so a check written only against the real tree would pass on
/// arrival and pass just as well if it compared nothing at all. That is exactly
/// how `TOOL-2` first shipped.
fn pair_shaders(dir_listing: &[&str], renderer_source: &str) -> Pairing {
    let on_disk: BTreeSet<&str> = dir_listing.iter().copied().collect();
    let owned = included_shader_names(renderer_source);
    let included: BTreeSet<&str> = owned.iter().map(String::as_str).collect();

    let collect = |set: BTreeSet<&str>| set.into_iter().map(str::to_owned).collect();
    Pairing {
        paired: collect(&on_disk & &included),
        orphaned: collect(&on_disk - &included),
        unresolved: collect(&included - &on_disk),
    }
}

/// Parse a synthetic WGSL fixture.
///
/// Validation is deliberately skipped where [`parse_and_validate`] applies it:
/// a fixture is a handful of lines carrying one deliberate mistake, not a
/// complete pipeline, and the checks it feeds read the parsed module. Parse
/// errors still panic with the span-annotated diagnostic, because a fixture
/// that stopped parsing would otherwise quietly stop testing anything.
fn parse_fixture(source: &str) -> Module {
    naga::front::wgsl::parse_str(source).unwrap_or_else(|e| {
        panic!(
            "the fixture is not valid WGSL:\n{}",
            e.emit_to_string(source)
        )
    })
}

/// Parse and validate one shader, panicking with naga's span-annotated
/// diagnostic on failure. The diagnostic is the whole point: `unwrap` on a
/// `ParseError` prints a byte offset and nothing else.
///
/// The returned [`ModuleInfo`] is the validator's analysis output: the
/// class-7 check (`TOOL-515`) reads its per-expression uniformity, so the
/// real shaders below validate once, not twice.
fn parse_and_validate(name: &str, source: &str) -> (Module, ModuleInfo) {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(module) => module,
        Err(e) => panic!("{name} is not valid WGSL:\n{}", e.emit_to_string(source)),
    };

    // `ValidationFlags::all()` includes STRUCT_LAYOUTS and BINDINGS, the two
    // that matter most here. `Capabilities::default()` is the WebGPU baseline:
    // validating with `all()` would accept features the browser will reject.
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::default());
    let info = match validator.validate(&module) {
        Ok(info) => info,
        Err(e) => panic!(
            "{name} failed WGSL validation:\n{}",
            e.emit_to_string(source)
        ),
    };
    (module, info)
}

// ---------------------------------------------------------------------------
// Failure class 7: non-uniform control flow over a derivative-needing call
// (`TOOL-515`; the header's "Class 7" section says why naga cannot be asked
// to do this).
// ---------------------------------------------------------------------------

/// One derivative-needing call under non-uniform control flow, as a
/// `(line, column)` pair into the shader's source — the same numbering an
/// editor shows.
#[derive(Debug, PartialEq, Eq)]
struct UniformityFinding {
    line: u32,
    col: u32,
    /// The call site: `textureSampleCompare`, `fwidth`, …
    call: String,
    /// The non-uniform condition the call sits under: the text of the `if` or
    /// `switch` selector, as the author wrote it.
    condition: String,
    /// Whether the condition's non-uniformity descends from a fragment input
    /// (`in.<member>`) rather than only from buffer reads. This is what the
    /// class-7 filter keeps: the browser enforces the varying half of the
    /// uniformity rule and not the buffer half (see the driver's exemption).
    varying_origin: bool,
}

/// Byte offset -> 1-based `(line, column)`, the shape a compiler message
/// takes and a test can assert on.
fn line_col(source: &str, offset: usize) -> (u32, u32) {
    let mut line = 1u32;
    let mut col = 1u32;
    for byte in source.bytes().take(offset) {
        if byte == b'\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// The text of `expr`, or `"<unknown span>"` when the parser recorded no span
/// for it. `expr_span` is a byte range into `source`, so this is the WGSL the
/// author wrote, not a reconstruction.
fn expr_text(source: &str, expr_span: &naga::Span) -> String {
    source
        .get(expr_span.to_range().unwrap_or(0..0))
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or("<unknown span>")
        .to_owned()
}

/// What naga's analyzer traced an expression's non-uniformity back to, as
/// source text — typically the fragment input the condition's value descends
/// from. Returns `None` for a uniform expression, which callers have already
/// filtered out.
///
/// The chain ends at the value's producer: a varying read comes out as the
/// member access (`in.world_normal`), the useful name. A value read from a
/// uniform buffer comes out as the bare argument (`globals`) — which IS the
/// truthful origin: uniform-buffer reads are per-invocation values (WGSL
/// cannot prove two invocations in a derivative quad see the same bytes), so
/// a condition over them is non-uniform even though the value is the
/// author's. The message says so rather than inventing a varying.
/// Whether a condition's non-uniformity descends from a fragment input — the
/// half of the uniformity rule the browser enforces (see the driver's
/// exemption). Walks the analyzer's origin chain looking for the entry
/// point's input argument. The chain is not always well-founded in naga 30:
/// a condition over uniform-buffer reads can arrive as a **cycle of
/// `LocalVariable` handles pointing at each other** (measured on `mesh.wgsl`'s
/// contour branch, `object.flags.x > 0.5 && globals.contour.x > 0.0`) — an
/// artifact the origin was never meant to be read from, since naga #2515 made
/// it dead code upstream. That shape contains no fragment input, so the
/// bound returns `false` for it, which is the right answer by the same
/// reasoning the exemption applies.
fn origin_is_varying(
    function: &naga::Function,
    info: &FunctionInfo,
    condition: Handle<naga::Expression>,
) -> bool {
    // Bound the walk: a chain this long is the artifact above, and an
    // unbounded walk on it would hang `done` rather than fail it.
    let mut handle = condition;
    for _ in 0..function.expressions.len() {
        if matches!(
            function.expressions[handle],
            naga::Expression::FunctionArgument(_)
        ) {
            return true;
        }
        let Some(next) = info[handle].uniformity.non_uniform_result else {
            return false;
        };
        handle = next;
    }
    false
}

/// Whether a block RETURNS — every path through it ends in a `return`, so the
/// function exits and control never falls out the bottom. Used to detect the
/// early-exit shape (`if (x) { return …; }`) that puts the rest of the
/// enclosing block in the condition's control flow: after it, only the
/// invocations that did NOT take the branch are still running.
///
/// `discard` (naga's `Kill`) is deliberately NOT a diverger here. After
/// `if (x) { discard; }` the surviving fragments all failed `x` and control
/// reconverges — the standard clip-plane idiom (`mesh.wgsl`'s section cut)
/// relies on exactly this, and the browser accepts it. Only a `return`,
/// which removes invocations from the *function* for the rest of its body,
/// leaves the code below in the branch's control flow. Conservative: a
/// branch that returns on one side and falls through on the other does NOT
/// contaminate, matching how the fall-through side reaches the code below.
fn block_returns(block: &naga::Block) -> bool {
    match block.iter().last() {
        Some(naga::Statement::Return { .. }) => true,
        Some(naga::Statement::Block(inner)) => block_returns(inner),
        // An `if` whose BOTH sides return also returns from the function (the
        // `if (a) { return } else { return }` idiom); a fall-through side does
        // not.
        Some(naga::Statement::If { accept, reject, .. }) => {
            block_returns(accept) && block_returns(reject)
        }
        _ => false,
    }
}

/// Which derivative-needing builtin an [`naga::Expression`] is a call to, if
/// any. These are the operations WGSL requires to be in uniform control flow
/// (spec §"uniformity"): anything that samples with an implicit level (and so
/// needs screen-space derivatives, comparison sampling included) or computes
/// a derivative outright.
fn uniformity_required_call(expr: &naga::Expression) -> Option<&'static str> {
    match *expr {
        naga::Expression::ImageSample {
            level: naga::SampleLevel::Auto | naga::SampleLevel::Zero,
            depth_ref: Some(_),
            ..
        } => Some("textureSampleCompare"),
        naga::Expression::ImageSample {
            level: naga::SampleLevel::Auto | naga::SampleLevel::Zero,
            ..
        } => Some("textureSample / textureSampleBias"),
        naga::Expression::Derivative { .. } => Some("dpdx / dpdy / fwidth"),
        _ => None,
    }
}

/// The module, viewed for the uniformity walk: the functions arena plus a way
/// to get each function's analyzer output. `ModuleInfo` indexes regular
/// functions by handle but keeps entry points in a separate list, so the walk
/// carries both behind one lookup.
struct UniformityModule<'m> {
    module: &'m Module,
    info: &'m ModuleInfo,
}

impl UniformityModule<'_> {
    fn function(&self, handle: Handle<naga::Function>) -> (&naga::Function, &FunctionInfo) {
        (&self.module.functions[handle], &self.info[handle])
    }

    /// The fragment entry point and its analysis — class 7 is a
    /// fragment-stage rule (the browser enforces it there; a vertex stage has
    /// no derivatives to compute and compute uniformity is naga-checked).
    /// Panics when the module has none: the gate's other tests already
    /// require `fs_main`, so reaching here without one is a broken gate, not
    /// a shader to skip.
    fn fragment_entry_point(&self, name: &str) -> (&naga::Function, &FunctionInfo) {
        self.module
            .entry_points
            .iter()
            .enumerate()
            .find(|(_, ep)| ep.stage == naga::ShaderStage::Fragment)
            .map(|(i, ep)| (&ep.function, self.info.get_entry_point(i)))
            .unwrap_or_else(|| panic!("{name} has no fragment entry point"))
    }
}

/// A non-uniform `if`/`switch` condition, kept with the function it was
/// evaluated in: expression handles are per-function, so when the walk
/// crosses a call the condition's function must travel with it for the
/// message's span lookups.
struct Disruptor<'m> {
    condition: Handle<naga::Expression>,
    function: &'m naga::Function,
    /// Whether the condition's non-uniformity descends from a fragment input,
    /// decided where the condition was evaluated — see `varying_origin` for
    /// why this is computed here and not at the call site.
    varying: bool,
}

/// The class-7 findings under `block`, walking into branches. `disruptors`
/// stacks the non-uniform conditions of the enclosing `if`/`switch`
/// statements; a call needs uniform control flow when ANY of them is live.
#[allow(clippy::too_many_arguments)]
fn visit_block<'m>(
    source: &str,
    module: &'m UniformityModule<'m>,
    function: &'m naga::Function,
    info: &'m FunctionInfo,
    in_entry_point: bool,
    block: &naga::Block,
    disruptors: &mut Vec<Disruptor<'m>>,
    visited: &mut std::collections::BTreeSet<Handle<naga::Function>>,
    findings: &mut Vec<UniformityFinding>,
) {
    // Whether a non-uniform condition here counts as varying-derived. In a
    // HELPER function the parameter itself may carry a varying from any
    // caller, and naga cannot prove otherwise — so ANY non-uniform condition
    // inside a helper is treated as varying (the browser reasons the same
    // way, which is why it rejected `sun_shadow`'s parameter-derived branch).
    // In the fragment ENTRY POINT, by contrast, a non-uniform condition can
    // also arise from a uniform-BUFFER read (the contour pass), which the
    // browser does NOT enforce — so there the strict `origin_is_varying`
    // check separates the varying half (enforced) from the buffer half
    // (exempt).
    let varying_of = |condition: Handle<naga::Expression>| {
        !in_entry_point || origin_is_varying(function, info, condition)
    };
    for statement in block.iter() {
        match *statement {
            naga::Statement::Emit(ref range) => {
                if disruptors.is_empty() {
                    continue;
                }
                for handle in range.clone() {
                    let Some(call) = uniformity_required_call(&function.expressions[handle]) else {
                        continue;
                    };
                    let span = function.expressions.get_span(handle);
                    let (line, col) = line_col(source, span.to_range().map_or(0, |r| r.start));
                    // The message and the exemption both read the INNERMOST
                    // non-uniform condition — the one the author wrote closest
                    // to the call. Its varying-ness was decided in ITS OWN
                    // function (expression handles are per-function), never
                    // through a call result: the analyzer merges a branch's
                    // uniformity into the callee's, so the call's own value
                    // would point back at the condition itself.
                    let disruptor = disruptors.last().expect("checked above");
                    findings.push(UniformityFinding {
                        line,
                        col,
                        call: call.to_owned(),
                        varying_origin: disruptor.varying,
                        condition: format!(
                            "`{}`",
                            expr_text(
                                source,
                                &disruptor.function.expressions.get_span(disruptor.condition)
                            ),
                        ),
                    });
                }
            }
            naga::Statement::Block(ref inner) => {
                visit_block(
                    source,
                    module,
                    function,
                    info,
                    in_entry_point,
                    inner,
                    disruptors,
                    visited,
                    findings,
                );
            }
            naga::Statement::If {
                condition,
                ref accept,
                ref reject,
            } => {
                let non_uniform = info[condition].uniformity.non_uniform_result.is_some();
                if non_uniform {
                    disruptors.push(Disruptor {
                        condition,
                        function,
                        varying: varying_of(condition),
                    });
                }
                visit_block(
                    source,
                    module,
                    function,
                    info,
                    in_entry_point,
                    accept,
                    disruptors,
                    visited,
                    findings,
                );
                visit_block(
                    source,
                    module,
                    function,
                    info,
                    in_entry_point,
                    reject,
                    disruptors,
                    visited,
                    findings,
                );
                if non_uniform {
                    disruptors.pop();
                    // Early-exit contamination (TOOL-518): when a non-uniform
                    // branch RETURNS from the function — one side has a
                    // trailing `return` — every statement AFTER the `if` runs
                    // only on the invocations that took the other side, so the
                    // rest of the block is in non-uniform control flow too,
                    // even though it is not lexically inside the branch.
                    // `sun_shadow`'s `if (out of frustum) { return 1.0; }`
                    // before the PCF loop is exactly this, and the browser
                    // rejected the module for it. Re-push the disruptor and
                    // LEAVE it for the rest of the block; the enclosing
                    // frame's own `pop` discards it at the end.
                    if block_returns(accept) || block_returns(reject) {
                        disruptors.push(Disruptor {
                            condition,
                            function,
                            varying: varying_of(condition),
                        });
                    }
                }
            }
            naga::Statement::Switch {
                selector,
                ref cases,
            } => {
                let non_uniform = info[selector].uniformity.non_uniform_result.is_some();
                if non_uniform {
                    disruptors.push(Disruptor {
                        condition: selector,
                        function,
                        varying: varying_of(selector),
                    });
                }
                for case in cases {
                    visit_block(
                        source,
                        module,
                        function,
                        info,
                        in_entry_point,
                        &case.body,
                        disruptors,
                        visited,
                        findings,
                    );
                }
                if non_uniform {
                    disruptors.pop();
                }
            }
            naga::Statement::Loop {
                ref body,
                ref continuing,
                ..
            } => {
                // A loop's body is one control-flow construct: the whole body
                // repeats or none of it does, so the body's control flow is as
                // uniform as the construct's own context. A non-uniform
                // `break if` condition inside it is a branch of its own and
                // is handled when the walk reaches it.
                visit_block(
                    source,
                    module,
                    function,
                    info,
                    in_entry_point,
                    body,
                    disruptors,
                    visited,
                    findings,
                );
                visit_block(
                    source,
                    module,
                    function,
                    info,
                    in_entry_point,
                    continuing,
                    disruptors,
                    visited,
                    findings,
                );
            }
            // The callee's body executes under the CURRENT disruptors.
            // Recursion is rejected by validation, so the visited set
            // only guards against re-walking a shared callee — and with
            // it, against reporting the same defect once per call site.
            naga::Statement::Call {
                function: callee, ..
            } if visited.insert(callee) => {
                let (callee_function, callee_info) = module.function(callee);
                visit_block(
                    source,
                    module,
                    callee_function,
                    callee_info,
                    false,
                    &callee_function.body,
                    disruptors,
                    visited,
                    findings,
                );
            }
            _ => {}
        }
    }
}

/// Failure class 7: every derivative-needing call in the fragment stage that
/// sits under a non-uniform `if`/`switch` condition. This is the check the
/// browser runs at `createShaderModule` and naga's validator does not
/// (`TOOL-515`, naga #2515) — so `parse_and_validate` above passes a module
/// the browser then rejects, which is exactly how `TOOL-412`'s shadow tap
/// landed and drew nothing.
///
/// The heavy lifting stays naga's: whether an expression is uniform is the
/// analyzer's per-expression output, which naga still computes for every
/// module (texture/sampler pairing and compute-stage uniformity read it).
/// What this adds is the part naga #2515 turned off — walking the control
/// flow and refusing when a derivative-needing call sits under it.
///
/// One exemption, carved out by hand and deliberately NOT delegated to naga:
/// a condition non-uniform ONLY through uniform-buffer reads (`globals`,
/// `object`) passes. The spec conservatively treats every buffer read as
/// per-invocation, and so does the analyzer — but the browser does not
/// enforce that half, and the project's contour pass branches on uploaded
/// data over an `fwidth`. The varying half — the class `TOOL-412` hit and
/// the browser enforces — is fully checked, and `UniformityFinding` records
/// which half a condition is on.
fn uniform_control_flow_findings(
    name: &str,
    source: &str,
    module: &Module,
    info: &ModuleInfo,
) -> Vec<UniformityFinding> {
    let module = UniformityModule { module, info };
    let (function, function_info) = module.fragment_entry_point(name);
    let mut findings = Vec::new();
    let mut visited = std::collections::BTreeSet::new();

    // Pass one: the entry point's own control flow. A derivative-needing call
    // under a non-uniform `if`/`switch` written directly in `fs_main` is the
    // class-7 defect — `TOOL-412`'s shadow tap behind `if (diffuse > 0.0)`.
    visit_block(
        source,
        &module,
        function,
        function_info,
        true,
        &function.body,
        &mut Vec::new(),
        &mut visited,
        &mut findings,
    );

    // Pass two (the blind spot `TOOL-516` surfaced): every function REACHABLE
    // from the entry point, walked on its own with an EMPTY disruptor stack.
    // A callee is otherwise visited only once, at its first call site — which
    // is in uniform control flow whenever the caller guards it correctly — so
    // a branch INSIDE the callee whose condition derives from a varying
    // (directly, or through a function argument like `world_position`) is
    // never re-evaluated. `sun_shadow`'s out-of-frustum early return was
    // exactly that: the caller sampled unconditionally, yet the browser
    // rejected the module for the callee's own non-uniform branch. Walking
    // each reachable body independently catches a varying-derived branch no
    // matter how the function is called.
    for (handle, _) in module.module.functions.iter() {
        if !visited.contains(&handle) {
            continue;
        }
        let (func, func_info) = module.function(handle);
        let mut inner = Vec::new();
        visit_block(
            source,
            &module,
            func,
            func_info,
            false,
            &func.body,
            &mut Vec::new(),
            &mut std::collections::BTreeSet::new(),
            &mut inner,
        );
        findings.extend(inner);
    }

    // Pass one and pass two can report the SAME call (a defect visible both
    // at its call site and inside the callee); dedupe on the call position.
    let mut seen = std::collections::BTreeSet::new();
    findings
        .into_iter()
        .filter(|finding| finding.varying_origin)
        .filter(|finding| seen.insert((finding.line, finding.col, finding.call.clone())))
        .collect()
}

/// The members and total byte size of a named WGSL struct.
fn wgsl_struct<'a>(name: &str, module: &'a Module, struct_name: &str) -> (&'a [StructMember], u32) {
    let ty = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(struct_name))
        .unwrap_or_else(|| panic!("{name} declares no struct named `{struct_name}`"))
        .1;
    match &ty.inner {
        TypeInner::Struct { members, span } => (members, *span),
        other => panic!("{name}: `{struct_name}` is not a struct, it is {other:?}"),
    }
}

/// Number of `f32` components in a vector or scalar type, rejecting anything
/// that is not 32-bit float. Vertex and uniform data is `f32` at the GPU
/// boundary by invariant 2; an `f16` or an `i32` here is a mismatch with the
/// `Pod` struct being memcpy'd in, not a stylistic choice.
fn f32_components(name: &str, module: &Module, ty: naga::Handle<naga::Type>, what: &str) -> usize {
    let (scalar, components) = match &module.types[ty].inner {
        TypeInner::Scalar(scalar) => (*scalar, 1),
        TypeInner::Vector { size, scalar } => (*scalar, *size as usize),
        other => panic!("{name}: {what} is {other:?}, not an f32 scalar or vector"),
    };
    assert_eq!(
        (scalar.kind, scalar.width),
        (ScalarKind::Float, 4),
        "{name}: {what} is not f32 -- the Rust side uploads f32 (invariant 2)"
    );
    components
}

/// Every `@location` a shader's vertex entry point reads, as
/// `(location, f32 component count)`, sorted by location.
///
/// Locations may arrive either as bound arguments or as members of an unbound
/// struct argument; WGSL allows both and the shaders here use the struct form.
/// Both are handled so this does not become a style rule.
fn vertex_locations(name: &str, module: &Module) -> Vec<(u32, usize)> {
    let vertex = module
        .entry_points
        .iter()
        .find(|ep| ep.stage == naga::ShaderStage::Vertex)
        .unwrap_or_else(|| panic!("{name} has no vertex entry point"));

    let mut attrs: Vec<(u32, usize)> = Vec::new();
    for (i, arg) in vertex.function.arguments.iter().enumerate() {
        match &arg.binding {
            Some(Binding::Location { location, .. }) => {
                let what = format!("`{}` argument {i}", vertex.name);
                attrs.push((*location, f32_components(name, module, arg.ty, &what)));
            }
            // A built-in such as @builtin(vertex_index) comes from the draw
            // call, not the vertex buffer.
            Some(Binding::BuiltIn(_)) => {}
            None => {
                let TypeInner::Struct { members, .. } = &module.types[arg.ty].inner else {
                    panic!("{name}: `{}` argument {i} has no binding", vertex.name);
                };
                for member in members {
                    let field = member.name.as_deref().unwrap_or("<unnamed>");
                    if let Some(Binding::Location { location, .. }) = member.binding {
                        let what = format!("vertex input `{field}`");
                        attrs.push((location, f32_components(name, module, member.ty, &what)));
                    }
                }
            }
        }
    }
    attrs.sort_by_key(|(location, _)| *location);
    attrs
}

/// One shader's vertex inputs measured against the layout its pipeline binds.
///
/// `compared` is separate from `findings` for the same reason [`Pairing`] has
/// three fields: a check that compared nothing reports the same empty
/// `findings` as a check that compared everything and agreed, and only the
/// count tells them apart.
#[derive(Debug, PartialEq, Eq)]
struct AttributeCheck {
    compared: usize,
    findings: Vec<String>,
}

/// Compare a shader's `@location` inputs against a declared [`VertexLayout`].
///
/// Pure in both arguments — the module comes from `parse_str`, the table from
/// `uniforms` — so both failure directions are provoked below with synthetic
/// WGSL rather than by breaking a real shader.
fn attribute_findings(name: &str, module: &Module, table: &VertexLayout) -> AttributeCheck {
    let attrs = vertex_locations(name, module);
    let mut findings = Vec::new();

    if attrs.len() != table.attributes.len() {
        findings.push(format!(
            "{name}: the vertex shader reads {} attribute(s), the layout it is \
             bound with supplies {}",
            attrs.len(),
            table.attributes.len()
        ));
    }

    for ((location, components), declared) in attrs.iter().zip(table.attributes) {
        if *location != declared.location {
            findings.push(format!(
                "{name}: expected @location({}), found @location({location}) -- \
                 attributes are supplied consecutively",
                declared.location
            ));
        }
        if *components != declared.format.components() {
            findings.push(format!(
                "{name}: @location({location}) reads {components} f32(s), but the \
                 layout declares {:?} at byte {} -- {} f32(s)",
                declared.format,
                declared.offset,
                declared.format.components()
            ));
        }
    }

    AttributeCheck {
        compared: attrs.len().min(table.attributes.len()),
        findings,
    }
}

/// One shader's bound resources measured against `uniforms::UNIFORM_BLOCKS`.
#[derive(Debug, PartialEq, Eq)]
struct BindCheck {
    /// How many `@group`/`@binding` declarations were looked up. Zero means the
    /// check was vacuous, not that the shader was clean.
    bound: usize,
    findings: Vec<String>,
}

/// The [`ResourceKind`] a WGSL global variable declares, or `None` when it is
/// not a texture or sampler — a uniform block, matched by struct name against
/// `UNIFORM_BLOCKS` instead (`TOOL-411`).
///
/// Anything image- or sampler-shaped the table has no kind for **panics**
/// rather than returning `None`: a storage texture, or an arrayed or
/// multisampled binding falling through to the uniform path would be
/// reported as an anonymous struct mismatch, which is a nonsense message
/// for a real defect. The comparison sampler arrived with `TOOL-412`'s
/// shadow receive, the tenant this match's old panic message named.
fn resource_kind(
    name: &str,
    module: &Module,
    ty: naga::Handle<naga::Type>,
) -> Option<ResourceKind> {
    match &module.types[ty].inner {
        TypeInner::Image {
            dim: naga::ImageDimension::D2,
            arrayed: false,
            class,
        } => match class {
            naga::ImageClass::Depth { multi: false } => Some(ResourceKind::DepthTexture),
            naga::ImageClass::Sampled {
                kind: ScalarKind::Float,
                multi: false,
            } => Some(ResourceKind::ColorTexture),
            other => panic!(
                "{name}: a 2d image binding of class {other:?} has no `ResourceKind` \
                 arm -- extend uniforms.rs's table and this match together"
            ),
        },
        TypeInner::Sampler { comparison: false } => Some(ResourceKind::FilteringSampler),
        TypeInner::Sampler { comparison: true } => Some(ResourceKind::ComparisonSampler),
        TypeInner::Image { .. } => panic!(
            "{name}: a non-2d or arrayed image binding has no `ResourceKind` \
             arm -- extend uniforms.rs's table and this match together"
        ),
        _ => None,
    }
}

/// Compare every `@group`/`@binding` a shader declares against the tables:
/// uniform blocks against `UNIFORM_BLOCKS` by struct name, textures and
/// samplers against `RESOURCE_BINDINGS` by type shape (`TOOL-411` — texture
/// and sampler types are anonymous in WGSL, so there is no name to compare).
/// The two namespaces are kept collision-free by `uniforms.rs`'s own
/// slot-uniqueness test, which is what lets each lookup stay per-kind.
///
/// **One direction only, deliberately.** Every binding the shader declares must
/// be in a table with the same type — otherwise the pipeline layout
/// has no such slot, or has a different resource there. The converse is *not*
/// required: a shader need not bind every group, so a future overlay-only
/// shader that skips `ObjectData` stays clean rather than being told to add a
/// uniform it does not read.
fn bind_slot_findings(name: &str, module: &Module) -> BindCheck {
    let mut findings = Vec::new();
    let mut bound = 0usize;

    for (_, variable) in module.global_variables.iter() {
        let Some(binding) = variable.binding else {
            continue;
        };
        bound += 1;
        let variable_name = variable.name.as_deref().unwrap_or("<unnamed>");

        if let Some(kind) = resource_kind(name, module, variable.ty) {
            match RESOURCE_BINDINGS.iter().find(|resource| {
                resource.slot.group == binding.group && resource.slot.binding == binding.binding
            }) {
                None => findings.push(format!(
                    "{name}: `{variable_name}` is bound at @group({}) @binding({}), \
                     which uniforms.rs declares no resource for -- the pipeline \
                     layout has no such slot, so pipeline creation fails in the \
                     browser",
                    binding.group, binding.binding
                )),
                Some(resource) if resource.kind != kind => findings.push(format!(
                    "{name}: @group({}) @binding({}) is {:?} in uniforms.rs, but \
                     `{variable_name}` declares {kind:?}",
                    binding.group, binding.binding, resource.kind
                )),
                Some(_) => {}
            }
            continue;
        }

        let declared = module.types[variable.ty]
            .name
            .as_deref()
            .unwrap_or("<anonymous>");

        match UNIFORM_BLOCKS.iter().find(|block| {
            block.slot.group == binding.group && block.slot.binding == binding.binding
        }) {
            None => findings.push(format!(
                "{name}: `{variable_name}` is bound at @group({}) @binding({}), \
                 which uniforms.rs declares no block for -- the pipeline layout \
                 has no such slot, so pipeline creation fails in the browser",
                binding.group, binding.binding
            )),
            Some(block) if block.wgsl_type != declared => findings.push(format!(
                "{name}: @group({}) @binding({}) is `{}` in uniforms.rs, but \
                 `{variable_name}` declares it as `{declared}`",
                binding.group, binding.binding, block.wgsl_type
            )),
            Some(_) => {}
        }
    }

    BindCheck { bound, findings }
}

/// The background pipeline binds **no vertex buffer** (`buffers: &[]` in
/// `renderer.rs#fn create_background_pipeline` — the fullscreen triangle comes
/// from `@builtin(vertex_index)`), and this empty table is that fact's mirror:
/// [`attribute_findings`] against it requires the shader to read zero
/// `@location` inputs, which is exactly what a buffer-less pipeline supplies.
const BACKGROUND_VERTEX_LAYOUT: VertexLayout = VertexLayout {
    stride: 0,
    attributes: &[],
};

/// Which vertex buffer each pipeline binds.
///
/// This mapping is the one thing here that mirrors `renderer.rs` rather than
/// being derived from it: the mesh and grid pipelines are created with
/// `scene::vertex_layout()`, the two overlay pipelines with
/// `overlay_vertex_layout()`, and the background pipeline with no buffer at
/// all (the empty table above). The first two are built from the tables named
/// below, so what is mirrored is only *which shader gets which*, not the
/// contents.
///
/// There is no `_` arm and there must not be one: it asserted every unlisted
/// shader against the mesh layout, so a shader nothing bound was reported GREEN
/// against a buffer nothing supplied rather than being skipped — `TOOL-18`'s
/// second finding.
fn bound_vertex_layout(name: &str) -> &'static VertexLayout {
    match name {
        // The AO estimate and its blur are fullscreen passes over
        // `@builtin(vertex_index)`, background.wgsl's construction (TOOL-411).
        "background.wgsl" | "ssao.wgsl" | "ssao_blur.wgsl" => &BACKGROUND_VERTEX_LAYOUT,
        "overlay.wgsl" => &OVERLAY_VERTEX_LAYOUT,
        // The AO prepass re-draws the mesh pipeline's own vertex buffer
        // (TOOL-411), so it answers to the same layout — colour included,
        // declared there and unused. The shadow depth pass binds the same
        // buffer for its own reason (TOOL-412): the map must be the same
        // vertices the camera sees.
        "mesh.wgsl" | "grid.wgsl" | "ssao_prepass.wgsl" | "shadow.wgsl" => &MESH_VERTEX_LAYOUT,
        unknown => panic!(
            "{unknown} is reached by a pipeline (the pairing test proves it) but \
             this test does not know which vertex buffer that pipeline binds. \
             Name the `uniforms::` layout its pipeline is created with and add \
             an arm above.\n\n\
             Do NOT restore a `_` fallback here -- see this function's note."
        ),
    }
}

#[test]
fn the_include_str_scan_reads_shader_paths_and_nothing_else() {
    let found = included_shader_names(
        r#"
        source: wgpu::ShaderSource::Wgsl(include_str!("shaders/mesh.wgsl").into()),
        include_str! (
            "shaders/grid.wgsl"
        )
        include_str!["shaders/overlay.wgsl"]
        include_str!("../../README.md")
        include_bytes!("shaders/font.wgsl")
        "#,
    );
    let found: Vec<&str> = found.iter().map(String::as_str).collect();

    // Whitespace, a wrapped line and a bracket delimiter are all read; a
    // non-shader path and a different macro are not.
    assert_eq!(found, ["grid.wgsl", "mesh.wgsl", "overlay.wgsl"]);

    // A form the scan does not understand is skipped, not guessed at. It still
    // fails loudly, as an orphan -- see `pair_shaders`.
    assert!(included_shader_names(r##"include_str!(r#"shaders/raw.wgsl"#)"##).is_empty());
    assert!(included_shader_names("no macro here at all").is_empty());
}

#[test]
fn the_pairing_distinguishes_an_orphan_shader_from_a_dangling_include() {
    // Both real shaders reached, nothing left over: the shape the real tree
    // must have.
    let clean = pair_shaders(
        &["grid.wgsl", "mesh.wgsl"],
        r#"include_str!("shaders/mesh.wgsl") include_str!("shaders/grid.wgsl")"#,
    );
    assert_eq!(clean.paired, ["grid.wgsl", "mesh.wgsl"]);
    assert!(clean.orphaned.is_empty());
    assert!(clean.unresolved.is_empty());

    // Direction one: a file on disk no pipeline includes. This is the defect
    // TOOL-18 exists for, and before it this input was indistinguishable from
    // `clean` -- worse, `ghost.wgsl` was asserted against geometry::Vertex and
    // reported green.
    let orphan = pair_shaders(
        &["ghost.wgsl", "mesh.wgsl"],
        r#"include_str!("shaders/mesh.wgsl")"#,
    );
    assert_eq!(orphan.paired, ["mesh.wgsl"]);
    assert_eq!(orphan.orphaned, ["ghost.wgsl"]);
    assert!(orphan.unresolved.is_empty());

    // Direction two: an include with no file behind it.
    let dangling = pair_shaders(
        &["mesh.wgsl"],
        r#"include_str!("shaders/mesh.wgsl") include_str!("shaders/gone.wgsl")"#,
    );
    assert_eq!(dangling.paired, ["mesh.wgsl"]);
    assert!(dangling.orphaned.is_empty());
    assert_eq!(dangling.unresolved, ["gone.wgsl"]);

    // A rename touching one side only is both failures at once, and must not
    // cancel out into a clean report.
    let renamed = pair_shaders(&["new.wgsl"], r#"include_str!("shaders/old.wgsl")"#);
    assert!(renamed.paired.is_empty());
    assert_eq!(renamed.orphaned, ["new.wgsl"]);
    assert_eq!(renamed.unresolved, ["old.wgsl"]);
}

#[test]
fn every_shader_is_reached_by_a_pipeline_and_every_pipeline_finds_its_shader() {
    let sources = shader_sources();
    let names: Vec<&str> = sources.iter().map(|(name, _)| name.as_str()).collect();
    let pairing = pair_shaders(&names, &renderer_source());
    let shader_dir = shader_dir();

    assert!(
        pairing.orphaned.is_empty(),
        "{:?} under {shader_dir} are validated by this gate but no `include_str!` \
         in renderer.rs reaches them -- no pipeline can use them. Delete the \
         shader, or add the pipeline.",
        pairing.orphaned
    );
    assert!(
        pairing.unresolved.is_empty(),
        "renderer.rs includes {:?}, which do not exist under {shader_dir}.",
        pairing.unresolved
    );

    // Anti-vacuity, the same reason `shader_sources` carries one: if the
    // textual scan ever stops matching, both assertions above go quiet while
    // `orphaned` fills up -- but if BOTH sides were somehow empty this would
    // pass having compared nothing.
    assert_eq!(
        pairing.paired.len(),
        names.len(),
        "every shader on disk should be paired"
    );
    assert!(
        !pairing.paired.is_empty(),
        "no shaders were compared at all"
    );
}

#[test]
fn every_shader_is_valid_wgsl() {
    for (name, source) in shader_sources() {
        parse_and_validate(&name, &source);
    }
}

#[test]
fn no_shader_calls_a_derivative_needing_builtin_under_non_uniform_control_flow() {
    // Failure class 7 (`TOOL-515`). The browser rejects such a module at
    // `createShaderModule`; naga's validator does not, so without this test
    // the defect is first seen as a black viewport — which is how `TOOL-412`'s
    // shadow tap landed. All real shaders pass today; the fixtures below
    // prove the check can fire.
    for (name, source) in shader_sources() {
        let (module, info) = parse_and_validate(&name, &source);
        let findings = uniform_control_flow_findings(&name, &source, &module, &info);
        assert!(
            findings.is_empty(),
            "{name}: WGSL requires uniform control flow for derivative-needing \
             calls, and the browser enforces it at createShaderModule:\n\n{}",
            findings
                .iter()
                .map(|f| format!(
                    "  {}:{}: `{}` under the non-uniform condition {}",
                    f.line, f.col, f.call, f.condition
                ))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

#[test]
fn every_shader_declares_the_entry_points_the_renderer_asks_for() {
    for (name, source) in shader_sources() {
        let (module, _info) = parse_and_validate(&name, &source);
        for (entry, stage) in ENTRY_POINTS {
            let found = module
                .entry_points
                .iter()
                .find(|ep| ep.name == entry)
                .unwrap_or_else(|| {
                    panic!("{name} has no `{entry}` -- renderer.rs asks for it by name")
                });
            assert_eq!(
                found.stage, stage,
                "{name}: `{entry}` is a {:?} entry point, not {stage:?}",
                found.stage
            );
        }
    }
}

/// Which uniform blocks a shader declares — the same explicit,
/// no-`_`-fallback shape as [`bound_vertex_layout`], for the same reason: a
/// new shader must say which side it is on, in this file, where the claim is
/// checked. A list rather than the pre-`TOOL-411` bool because the SSAO pass
/// binds `Globals` without `ObjectData` — it draws no object.
///
/// `background.wgsl` is bound over an EMPTY pipeline layout and
/// `ssao_blur.wgsl` over a textures-only one; neither reads a uniform, so
/// there is no buffer for a struct mismatch to misread — and the test below
/// asserts each declares NO listed struct, so a binding quietly added there
/// must extend this arm (and the layout in `renderer.rs`) to get past the
/// gate rather than shipping a declaration nothing compares.
fn declared_uniform_blocks(name: &str) -> &'static [&'static str] {
    match name {
        "background.wgsl" | "ssao_blur.wgsl" => &[],
        "mesh.wgsl" | "grid.wgsl" | "overlay.wgsl" | "ssao_prepass.wgsl" | "shadow.wgsl" => {
            &["Globals", "ObjectData"]
        }
        "ssao.wgsl" => &["Globals"],
        unknown => panic!(
            "{unknown} is reached by a pipeline (the pairing test proves it) but \
             this test does not know which uniform blocks that pipeline's layout \
             provides. Add an arm above listing the structs the shader declares \
             (empty for a pipeline layout with no uniform buffer).\n\n\
             Do NOT add a `_` fallback here -- an unlisted shader asserted \
             against nothing reports green forever."
        ),
    }
}

#[test]
fn wgsl_uniform_blocks_match_the_rust_upload_structs() {
    // `Globals` and `ObjectData` are memcpy'd into uniform buffers as `Pod`, so
    // a field inserted or reordered on one side silently reinterprets every
    // field after it: the matrix becomes garbage and the canvas goes blank with
    // no error anywhere. Offsets come from `offset_of!`, so this compares the
    // real Rust layout, not a transcription of it.
    let expected = [
        UniformLayout {
            wgsl_name: "Globals",
            rust_size: size_of::<Globals>(),
            fields: vec![
                ("view_proj", offset_of!(Globals, view_proj)),
                ("camera_pos", offset_of!(Globals, camera_pos)),
                ("light_dir", offset_of!(Globals, light_dir)),
                ("grid", offset_of!(Globals, grid)),
                ("render_origin", offset_of!(Globals, render_origin)),
                ("clip_plane", offset_of!(Globals, clip_plane)),
                ("contour", offset_of!(Globals, contour)),
                ("inv_view_proj", offset_of!(Globals, inv_view_proj)),
                ("light_view_proj", offset_of!(Globals, light_view_proj)),
            ],
        },
        UniformLayout {
            wgsl_name: "ObjectData",
            rust_size: size_of::<ObjectData>(),
            fields: vec![
                ("model", offset_of!(ObjectData, model)),
                ("color", offset_of!(ObjectData, color)),
                ("flags", offset_of!(ObjectData, flags)),
            ],
        },
    ];

    let mut compared = 0usize;
    for (name, source) in shader_sources() {
        let (module, _info) = parse_and_validate(&name, &source);
        let declared = declared_uniform_blocks(&name);

        for UniformLayout {
            wgsl_name: struct_name,
            rust_size,
            fields,
        } in &expected
        {
            if !declared.contains(struct_name) {
                // The absence is asserted, not assumed: a struct declared here
                // without extending `declared_uniform_blocks` would otherwise
                // be a declaration this gate never compares — drift with a
                // green light.
                assert!(
                    !module
                        .types
                        .iter()
                        .any(|(_, ty)| ty.name.as_deref() == Some(*struct_name)),
                    "{name} declares `{struct_name}` but `declared_uniform_blocks` \
                     does not list it, so nothing would compare that declaration \
                     against the Rust layout. Extend the arm there (and give the \
                     pipeline the layout) or drop the struct."
                );
                continue;
            }

            let (members, span) = wgsl_struct(&name, &module, struct_name);
            compared += 1;

            assert_eq!(
                span as usize, *rust_size,
                "{name}: WGSL `{struct_name}` is {span} bytes, Rust is {rust_size}"
            );
            assert_eq!(
                members.len(),
                fields.len(),
                "{name}: WGSL `{struct_name}` has {} fields, Rust has {}",
                members.len(),
                fields.len()
            );

            for (member, (field, offset)) in members.iter().zip(fields) {
                assert_eq!(
                    member.name.as_deref(),
                    Some(*field),
                    "{name}: `{struct_name}` field order differs from Rust"
                );
                assert_eq!(
                    member.offset as usize, *offset,
                    "{name}: `{struct_name}.{field}` is at byte {} in WGSL, {offset} in Rust",
                    member.offset
                );
            }
        }
    }

    // Anti-vacuity: mesh, grid, overlay, the AO prepass and the shadow pass
    // declare both blocks; the SSAO pass declares `Globals` alone (TOOL-411,
    // TOOL-412). If `shader_sources` or the declaration scan ever went
    // quiet, this is the line that says so.
    assert_eq!(
        compared, 11,
        "expected to compare 11 uniform struct declarations across the shaders, \
         compared {compared}"
    );
}

#[test]
fn wgsl_vertex_inputs_match_the_vertex_layout_the_pipeline_binds() {
    // Failure classes 3 and 6. The expectation is the *table* the descriptor is
    // built from, not the Rust struct: the table's offsets and stride come from
    // `offset_of!` / `size_of` and its formats are checked against those in
    // `uniforms.rs`'s own tests, so this compares WGSL against the values the
    // GPU is actually handed rather than against a second derivation of them.
    let mut compared = 0usize;
    let mut findings = Vec::new();

    for (name, source) in shader_sources() {
        let (module, _info) = parse_and_validate(&name, &source);
        let check = attribute_findings(&name, &module, bound_vertex_layout(&name));
        compared += check.compared;
        findings.extend(check.findings);
    }

    assert!(
        findings.is_empty(),
        "{} vertex attribute mismatch(es):\n\n{}",
        findings.len(),
        findings.join("\n")
    );

    // Anti-vacuity: three attributes per buffer-fed shader — mesh, grid,
    // overlay, the AO prepass and the shadow pass (TOOL-411, TOOL-412) —
    // and none in the fullscreen passes (their pipelines bind no buffer,
    // and `attribute_findings` against the empty table refuses any input
    // they grew). A check that compared nothing reports clean forever.
    assert_eq!(
        compared, 14,
        "expected to compare 14 vertex attributes across the buffer-fed shaders, \
         compared {compared}"
    );
}

#[test]
fn wgsl_bind_slots_match_the_pipeline_layout() {
    // Failure class 5, and the half of `TOOL-24` that cannot be seen from the
    // Rust structs at all: `Globals` is the same 128 bytes whichever group it is
    // bound at, so classes 2 and 3 pass over a shader whose `@group` the
    // pipeline layout never provides.
    let mut bound = 0usize;
    let mut findings = Vec::new();

    for (name, source) in shader_sources() {
        let (module, _info) = parse_and_validate(&name, &source);
        let check = bind_slot_findings(&name, &module);
        bound += check.bound;
        findings.extend(check.findings);
    }

    assert!(
        findings.is_empty(),
        "{} bind slot mismatch(es):\n\n{}\n\n\
         The group and binding indices are declared once, in \
         `uniforms::UNIFORM_BLOCKS`; `renderer.rs` builds its bind group \
         layouts and its pipeline layout from them. Change the shader, or \
         change the table and let the descriptors follow.",
        findings.len(),
        findings.join("\n")
    );

    // Anti-vacuity: mesh binds both blocks plus the AO map and the shadow
    // map/sampler pair; grid and overlay bind both blocks; the AO prepass
    // binds both blocks; the SSAO pass binds globals plus the prepass pair;
    // the blur binds its input and sampler (TOOL-411); the shadow pass
    // binds both blocks (TOOL-412). Background binds nothing (empty
    // pipeline layout, pinned by the uniform-structs test).
    assert_eq!(
        bound, 18,
        "expected 18 bound resources across the shaders, found {bound}"
    );
}

// ---------------------------------------------------------------------------
// Tests of the two checks `TOOL-24` added
//
// Every real shader agrees with the table today, so a check written only
// against the tree would pass on arrival and pass just as well if it compared
// nothing at all -- which is how `TOOL-2` first shipped, and why `TOOL-18` and
// `TOOL-23` both wrote their failing fixtures. One per direction.
// ---------------------------------------------------------------------------

/// The two blocks, declared minimally. Only the struct *names* reach
/// [`bind_slot_findings`], so the members are whatever parses.
const FIXTURE_BLOCKS: &str = "\
struct Globals { view_proj: mat4x4<f32> }
struct ObjectData { model: mat4x4<f32> }
";

#[test]
fn a_bind_slot_the_pipeline_layout_does_not_provide_is_a_finding() {
    // Clean: what all three real shaders declare.
    let clean = parse_fixture(&format!(
        "{FIXTURE_BLOCKS}
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> object: ObjectData;
"
    ));
    let check = bind_slot_findings("clean.wgsl", &clean);
    assert_eq!(check.bound, 2);
    assert!(check.findings.is_empty(), "{:?}", check.findings);

    // Direction one: the two groups swapped. Both structs are still the right
    // size with the right members in the right order, so failure classes 2 and
    // 3 report green -- this is the mistake that used to reach the browser.
    let swapped = parse_fixture(&format!(
        "{FIXTURE_BLOCKS}
@group(1) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(0) var<uniform> object: ObjectData;
"
    ));
    let findings = bind_slot_findings("swapped.wgsl", &swapped).findings;
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .any(|f| f.contains("declares it as `Globals`")),
        "{findings:?}"
    );
    assert!(
        findings
            .iter()
            .any(|f| f.contains("declares it as `ObjectData`")),
        "{findings:?}"
    );

    // Direction two: a group the pipeline layout does not have at all. Nothing
    // on the Rust side can be compared against it, which is precisely why the
    // table has to be the thing consulted.
    let stray = parse_fixture(&format!(
        "{FIXTURE_BLOCKS}
@group(0) @binding(0) var<uniform> globals: Globals;
@group(2) @binding(0) var<uniform> object: ObjectData;
"
    ));
    let findings = bind_slot_findings("stray.wgsl", &stray).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("@group(2) @binding(0)"),
        "{findings:?}"
    );

    // ...and the same one binding index out, inside a group that does exist.
    let shifted = parse_fixture(&format!(
        "{FIXTURE_BLOCKS}
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(1) var<uniform> object: ObjectData;
"
    ));
    let findings = bind_slot_findings("shifted.wgsl", &shifted).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("@group(1) @binding(1)"),
        "{findings:?}"
    );
}

#[test]
fn a_texture_or_sampler_off_the_resource_table_is_a_finding() {
    // Clean: the SSAO chain's own shape (TOOL-411) — the prepass pair at
    // AO_PREPASS_*_BINDING's slots, the blur sampler at AO_SAMPLER_BINDING's
    // — plus the shadow map and its comparison sampler at the
    // SHADOW_*_BINDING slots (TOOL-412).
    let clean = parse_fixture(
        "@group(1) @binding(1) var d: texture_depth_2d;
@group(1) @binding(2) var n: texture_2d<f32>;
@group(0) @binding(2) var s: sampler;
@group(3) @binding(0) var m: texture_depth_2d;
@group(3) @binding(1) var c: sampler_comparison;
",
    );
    let check = bind_slot_findings("clean.wgsl", &clean);
    assert_eq!(check.bound, 5);
    assert!(check.findings.is_empty(), "{:?}", check.findings);

    // Direction one: a texture at a slot no table declares. Nothing on the
    // Rust side corresponds, so pipeline creation fails in the browser —
    // exactly the uniform-block failure, one resource class over. (Group 3
    // is the shadow map's since TOOL-412, so the stray goes to group 4.)
    let stray = parse_fixture("@group(4) @binding(0) var t: texture_2d<f32>;");
    let findings = bind_slot_findings("stray.wgsl", &stray).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("@group(4) @binding(0)") && findings[0].contains("no resource"),
        "{findings:?}"
    );

    // Direction two: the right slot, the wrong kind — a float texture where
    // the table promises the depth prepass. The bind group layout the
    // renderer builds from the table would reject the real view at group
    // creation; this reports it where the shader is the thing that moved.
    let wrong_kind = parse_fixture("@group(1) @binding(1) var t: texture_2d<f32>;");
    let findings = bind_slot_findings("wrong_kind.wgsl", &wrong_kind).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("DepthTexture") && findings[0].contains("ColorTexture"),
        "{findings:?}"
    );

    // ...and a sampler where the table holds the blur's input texture.
    let sampler_on_texture = parse_fixture("@group(0) @binding(1) var s: sampler;");
    let findings = bind_slot_findings("sampler_on_texture.wgsl", &sampler_on_texture).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("ColorTexture") && findings[0].contains("FilteringSampler"),
        "{findings:?}"
    );
}

#[test]
fn a_vertex_attribute_of_the_wrong_format_is_a_finding() {
    // One vertex entry point over the mesh layout, with `color` and the
    // location list as the two things a fixture varies.
    fn mesh_shader(color_type: &str, color_location: u32) -> Module {
        parse_fixture(&format!(
            "struct VertexInput {{
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location({color_location}) color: {color_type},
}}

@vertex
fn vs_main(input: VertexInput) -> @builtin(position) vec4<f32> {{
    return vec4<f32>(input.position + input.normal + input.color.xyz, 1.0);
}}
"
        ))
    }

    // Clean: exactly `MESH_VERTEX_LAYOUT`.
    let check = attribute_findings(
        "clean.wgsl",
        &mesh_shader("vec3<f32>", 2),
        &MESH_VERTEX_LAYOUT,
    );
    assert_eq!(check.compared, 3);
    assert!(check.findings.is_empty(), "{:?}", check.findings);

    // Direction one: a four-component input fed by a three-component
    // attribute. Valid WGSL, a legal descriptor, and the vertex buffer has no
    // fourth float to give -- `w` reads whatever follows it in the buffer.
    let findings = attribute_findings(
        "wide.wgsl",
        &mesh_shader("vec4<f32>", 2),
        &MESH_VERTEX_LAYOUT,
    )
    .findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("@location(2) reads 4 f32(s)") && findings[0].contains("Float32x3"),
        "{findings:?}"
    );

    // Direction two: a location the buffer never supplies. Attributes are
    // assigned consecutively, so a gap is not a renumbering -- it is an input
    // bound to nothing.
    let findings = attribute_findings(
        "gap.wgsl",
        &mesh_shader("vec3<f32>", 3),
        &MESH_VERTEX_LAYOUT,
    )
    .findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("expected @location(2)"),
        "{findings:?}"
    );

    // Direction three: the wrong buffer entirely. The mesh shader against the
    // overlay layout is the shape a mis-paired pipeline has, and it is the case
    // the removed `_` fallback used to report green.
    let check = attribute_findings(
        "mispaired.wgsl",
        &mesh_shader("vec3<f32>", 2),
        &OVERLAY_VERTEX_LAYOUT,
    );
    assert!(
        check
            .findings
            .iter()
            .any(|f| f.contains("reads 3 attribute")),
        "{:?}",
        check.findings
    );
}

#[test]
fn the_two_checks_bite_on_the_real_shaders_and_not_only_on_fixtures() {
    // A synthetic fixture proves the comparison works; it does not prove the
    // gate is pointed at the tree. This mutates what the real `mesh.wgsl` is
    // measured against -- its own text in one direction, the layout it is
    // compared with in the other -- and requires each to be reported. Neither
    // mutation is written to disk.
    let sources = shader_sources();
    let (name, source) = sources
        .iter()
        .find(|(name, _)| name == "mesh.wgsl")
        .expect("mesh.wgsl is one of the three shaders a pipeline uses");

    // A group index one out, in the file's real text.
    let moved = source.replace(
        "@group(1) @binding(0) var<uniform> object",
        "@group(2) @binding(0) var<uniform> object",
    );
    assert_ne!(
        &moved, source,
        "the substitution matched nothing -- mesh.wgsl no longer declares the \
         object block the way this test expects, so the mutation measured \
         nothing"
    );
    let findings = bind_slot_findings(name, &parse_fixture(&moved)).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");

    // The real module against the wrong buffer: `mesh.wgsl` reads three
    // three-float attributes, the overlay buffer supplies a vec3 and a vec4.
    let (module, _info) = parse_and_validate(name, source);
    let findings = attribute_findings(name, &module, &OVERLAY_VERTEX_LAYOUT).findings;
    assert!(
        findings.iter().any(|f| f.contains("@location(1) reads 3")),
        "the format mismatch was not reported: {findings:?}"
    );

    // And the resource half (TOOL-411): the real `ssao.wgsl` with its depth
    // input moved one binding over — off the table, so it must be reported,
    // proving the texture lookup is pointed at the tree too.
    let (name, source) = sources
        .iter()
        .find(|(name, _)| name == "ssao.wgsl")
        .expect("ssao.wgsl is one of the shaders a pipeline uses");
    let moved = source.replace(
        "@group(1) @binding(1) var prepass_depth",
        "@group(1) @binding(3) var prepass_depth",
    );
    assert_ne!(
        &moved, source,
        "the substitution matched nothing -- ssao.wgsl no longer declares the \
         depth input the way this test expects, so the mutation measured nothing"
    );
    let findings = bind_slot_findings(name, &parse_fixture(&moved)).findings;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("@group(1) @binding(3)"),
        "{findings:?}"
    );
}

// ---------------------------------------------------------------------------
// Tests of the class-7 check `TOOL-515` added
//
// Every real shader is clean today, so — exactly as with the `TOOL-24` checks
// above — each direction is provoked with synthetic WGSL. The fixtures share
// one shape: a fragment stage with a per-fragment varying (`in.world_normal`)
// and a depth texture / comparison sampler pair, `mesh.wgsl`'s shadow-receive
// machinery reduced to the two lines the check reads.
// ---------------------------------------------------------------------------

/// A fragment stage over a varying, with `body` as its statements. The
/// varying is what makes a condition non-uniform; the bindings let the
/// sampling calls validate. `extra_decls` carries any helper function a
/// fixture needs.
fn uniformity_fixture(extra_decls: &str, body: &str) -> (String, Module, ModuleInfo) {
    let source = format!(
        "struct VertexOutput {{
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
}}
@group(3) @binding(0) var shadow_map: texture_depth_2d;
@group(3) @binding(1) var shadow_sampler: sampler_comparison;
@group(0) @binding(2) var surface: texture_2d<f32>;
@group(0) @binding(3) var surface_sampler: sampler;
{extra_decls}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {{
{body}
}}
"
    );
    let (module, info) = parse_and_validate("fixture.wgsl", &source);
    (source, module, info)
}

/// The check fires on `TOOL-412`'s own shape: `textureSampleCompare` inside
/// `if (diffuse > 0.0)`, with `diffuse` derived from a per-fragment varying —
/// the module that passed `done` and never drew (user-reported 2026-08-19).
#[test]
fn texture_sample_compare_under_a_non_uniform_if_is_a_finding() {
    let (source, module, info) = uniformity_fixture(
        "",
        "    let n = normalize(in.world_normal);
    let diffuse = max(dot(n, vec3<f32>(0.0, 0.0, 1.0)), 0.0);
    var shadow = 1.0;
    if (diffuse > 0.0) {
        shadow = textureSampleCompare(shadow_map, shadow_sampler, in.clip_position.xy, 0.5);
    }
    return vec4<f32>(shadow);",
    );
    let findings = uniform_control_flow_findings("fixture.wgsl", &source, &module, &info);
    assert_eq!(findings.len(), 1, "{findings:?}");
    let finding = &findings[0];
    assert_eq!(finding.call, "textureSampleCompare");
    // The message names the non-uniform condition itself — the `if`'s own
    // line, which is what the author has to restructure.
    assert!(
        finding.condition.contains("diffuse > 0.0"),
        "the condition text is the `if`'s own line: {finding:?}"
    );
    // The position is the call site's, in the numbering an editor shows: the
    // fixture's body starts at the line after `fn fs_main`, and the call is
    // on the 7th body line of this fixture.
    let expected_line = source
        .find("textureSampleCompare(shadow_map")
        .map(|at| line_col(&source, at).0)
        .expect("the fixture contains the call");
    assert_eq!(finding.line, expected_line);
}

/// The clean shape `TOOL-516` landed: the condition still decides WHETHER to
/// sample, but the sampling itself is outside the branch — the call's control
/// flow is the function's, which is uniform.
#[test]
fn texture_sample_compare_outside_the_if_is_clean() {
    let (source, module, info) = uniformity_fixture(
        "",
        "    let n = normalize(in.world_normal);
    let diffuse = max(dot(n, vec3<f32>(0.0, 0.0, 1.0)), 0.0);
    var gate = 0.0;
    if (diffuse > 0.0) {
        gate = 1.0;
    }
    let depth = mix(0.5, 0.75, gate);
    let shadow = textureSampleCompare(shadow_map, shadow_sampler, in.clip_position.xy, depth);
    return vec4<f32>(shadow);",
    );
    let findings = uniform_control_flow_findings("fixture.wgsl", &source, &module, &info);
    assert!(findings.is_empty(), "{findings:?}");
}

/// A non-uniform condition does not have to be the call's own line: the
/// branch can sit in the caller and the sample in a helper — the shape
/// `TOOL-412` actually shipped, `sun_shadow` called from inside the `if`.
#[test]
fn a_sample_inside_a_helper_called_under_a_non_uniform_if_is_a_finding() {
    let (source, module, info) = uniformity_fixture(
        "fn sun_shadow(uv: vec2<f32>, depth: f32) -> f32 {
    return textureSampleCompare(shadow_map, shadow_sampler, uv, depth);
}",
        "    let n = normalize(in.world_normal);
    let diffuse = max(dot(n, vec3<f32>(0.0, 0.0, 1.0)), 0.0);
    var shadow = 1.0;
    if (diffuse > 0.0) {
        shadow = sun_shadow(in.clip_position.xy, 0.5);
    }
    return vec4<f32>(shadow);",
    );
    let findings = uniform_control_flow_findings("fixture.wgsl", &source, &module, &info);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].call, "textureSampleCompare");
}

/// The other derivative-needing builtins take the same rule: an implicit
/// `textureSample` and an `fwidth` are both refused. (`fwidth` appears in the
/// real shaders — `mesh.wgsl`'s contour pass — but in uniform control flow.)
#[test]
fn texture_sample_and_fwidth_under_a_non_uniform_if_are_findings() {
    let (source, module, info) = uniformity_fixture(
        "",
        "    let n = normalize(in.world_normal);
    var color = vec4<f32>(1.0);
    if (n.z > 0.0) {
        color = textureSample(surface, surface_sampler, in.clip_position.xy);
    }
    var width = 1.0;
    if (n.x > 0.0) {
        width = fwidth(n.y);
    }
    return color * width;",
    );
    let findings = uniform_control_flow_findings("fixture.wgsl", &source, &module, &info);
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .any(|f| f.call == "textureSample / textureSampleBias"),
        "{findings:?}"
    );
    assert!(
        findings.iter().any(|f| f.call == "dpdx / dpdy / fwidth"),
        "{findings:?}"
    );
}

/// Two clean shapes that must stay clean: a uniform condition (a literal
/// comparison — the branch is the same for every fragment) and an explicit
/// level, which needs no derivative at all. The second matters because it is
/// the spec-sanctioned way to sample in non-uniform control flow, so flagging
/// it would steer the author away from the fix.
#[test]
fn uniform_conditions_and_explicit_levels_are_clean() {
    let (source, module, info) = uniformity_fixture(
        "",
        "    var color = vec4<f32>(1.0);
    if (0.5 > 0.0) {
        color = textureSample(surface, surface_sampler, in.clip_position.xy);
    }
    let n = normalize(in.world_normal);
    var lod_color = vec4<f32>(1.0);
    if (n.z > 0.0) {
        lod_color = textureSampleLevel(surface, surface_sampler, in.clip_position.xy, 0.0);
    }
    return color + lod_color;",
    );
    let findings = uniform_control_flow_findings("fixture.wgsl", &source, &module, &info);
    assert!(findings.is_empty(), "{findings:?}");
}

/// The exemption the real `mesh.wgsl` exercises: a branch over UNIFORM-BUFFER
/// data (`object.flags`, `globals.contour`) is non-uniform to the analyzer —
/// WGSL cannot prove two invocations see the same bytes — but the browser
/// does not enforce that half of the rule, and the project's contour pass
/// branches on uploaded data over an `fwidth`. This fixture is that pass's
/// shape reduced: if the exemption ever stops working, THIS test goes red,
/// not the contour feature.
#[test]
fn a_branch_over_uniform_buffer_data_alone_is_clean() {
    let source = "struct Globals { contour: vec2<f32> }
struct ObjectData { flags: vec4<f32> }
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> object: ObjectData;
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var c = 0.0;
    if (object.flags.x > 0.5 && globals.contour.x > 0.0) {
        c = fwidth(in.world_position.z);
    }
    return vec4<f32>(c);
}
";
    let (module, info) = parse_and_validate("fixture.wgsl", source);
    let findings = uniform_control_flow_findings("fixture.wgsl", source, &module, &info);
    assert!(findings.is_empty(), "{findings:?}");
}

/// A non-uniform `switch` selector is the same defect in the other branching
/// construct.
#[test]
fn a_non_uniform_switch_selector_is_a_finding() {
    let (source, module, info) = uniformity_fixture(
        "",
        "    let n = normalize(in.world_normal);
    let pick = i32(n.x * 0.5 + 0.5);
    var color = vec4<f32>(1.0);
    switch (pick) {
        case 0: {
            color = textureSample(surface, surface_sampler, in.clip_position.xy);
        }
        default: {}
    }
    return color;",
    );
    let findings = uniform_control_flow_findings("fixture.wgsl", &source, &module, &info);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].call, "textureSample / textureSampleBias");
}

/// The class `TOOL-518` closed: a derivative-needing call AFTER a non-uniform
/// branch that RETURNS early. The sample is not lexically inside the `if`,
/// but the early return means only the invocations that did NOT take the
/// branch reach it — non-uniform control flow, and the browser rejects it.
/// This is `sun_shadow`'s out-of-frustum shape (user-reported black viewport,
/// 2026-08-19), and it slipped every prior gate because the call site in
/// `fs_main` was uniform and the branch lived in the callee.
#[test]
fn a_sample_after_a_non_uniform_early_return_is_a_finding() {
    // The helper holds both the early return and the sample, exactly like
    // sun_shadow, and the caller is uniform — so only the callee pass can see
    // it. (Self-contained source rather than `uniformity_fixture`, which only
    // injects a body and cannot declare the helper.)
    let source = "struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
}
@group(3) @binding(0) var shadow_map: texture_depth_2d;
@group(3) @binding(1) var shadow_sampler: sampler_comparison;
fn shadow_for(n: vec3<f32>, uv: vec2<f32>) -> f32 {
    if (n.z > 0.0) {
        return 1.0;
    }
    // Only fragments with n.z <= 0.0 reach this sample: non-uniform control
    // flow over an early return.
    return textureSampleCompare(shadow_map, shadow_sampler, uv, 0.5);
}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let s = shadow_for(normalize(in.world_normal), in.clip_position.xy);
    return vec4<f32>(s);
}
";
    let (module, info) = parse_and_validate("fixture.wgsl", source);
    let findings = uniform_control_flow_findings("fixture.wgsl", source, &module, &info);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].call, "textureSampleCompare");
}

/// The negative half of the early-exit rule: a non-uniform branch that
/// DISCARDS does NOT contaminate the code after it. After `if (x) { discard;
/// }` the surviving fragments all failed `x` and control reconverges — the
/// clip-plane idiom every clip shader uses, and the browser accepts it. If
/// this ever starts flagging, `mesh.wgsl`'s section cut goes red.
#[test]
fn a_sample_after_a_non_uniform_discard_is_clean() {
    let source = "struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
}
@group(3) @binding(0) var shadow_map: texture_depth_2d;
@group(3) @binding(1) var shadow_sampler: sampler_comparison;
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Clip plane: fragments behind the cut are discarded, the rest reconverge.
    if (in.world_position.z < 0.0) {
        discard;
    }
    let s = textureSampleCompare(shadow_map, shadow_sampler, in.clip_position.xy, 0.5);
    return vec4<f32>(s);
}
";
    let (module, info) = parse_and_validate("fixture.wgsl", source);
    let findings = uniform_control_flow_findings("fixture.wgsl", source, &module, &info);
    assert!(findings.is_empty(), "{findings:?}");
}
