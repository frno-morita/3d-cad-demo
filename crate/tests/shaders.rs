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
//! Four failure classes are covered — the three named in `TOOL-6`, plus the one
//! `TOOL-18` added:
//!
//! 1. **The shader is not valid WGSL** — `parse_and_validate`.
//! 2. **A uniform field moved** — WGSL member offsets and struct size are
//!    compared against `uniforms::Globals` / `uniforms::ObjectData`. Validation
//!    alone cannot catch this: both sides are individually legal.
//! 3. **A vertex attribute disagrees with the buffer** — WGSL `@location`
//!    bindings are compared against `geometry::Vertex` / `geometry::LineVertex`.
//! 4. **A shader no pipeline uses, or a pipeline whose shader is gone** —
//!    `pair_shaders`. See below.
//!
//! What it deliberately does **not** cover: `renderer.rs` and `scene.rs` are
//! `#[cfg(target_arch = "wasm32")]`, so the `wgpu::VertexBufferLayout` and the
//! bind group layouts cannot be read from here. The Rust vertex struct is used
//! as the shared reference instead, which is sound because those layouts derive
//! their `array_stride` from `size_of` of the same structs. The `@group` /
//! `@binding` indices and the `vertex_attr_array!` formats remain unchecked.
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

use aurora::geometry::{LineVertex, Vertex};
use aurora::uniforms::{Globals, ObjectData};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, Module, ScalarKind, StructMember, TypeInner};

/// `include_str!` in `renderer.rs` resolves relative to `src/`, so the shaders
/// live beside it rather than in a top-level `shaders/`.
const SHADER_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders");

/// The one file that says which shaders are *used*. Read as text: `mod renderer`
/// is private and `#[cfg(target_arch = "wasm32")]`, so it cannot be linked here.
const RENDERER_SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/renderer.rs");

/// The entry point names `renderer.rs` passes to `create_pipeline` for all three
/// pipelines. Renaming one in WGSL validates cleanly and then fails at pipeline
/// creation, in the browser, with nothing on the host to notice.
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
    let dir = PathBuf::from(SHADER_DIR);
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
    std::fs::read_to_string(RENDERER_SRC)
        .unwrap_or_else(|e| panic!("cannot read {RENDERER_SRC}: {e}"))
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

/// Parse and validate one shader, panicking with naga's span-annotated
/// diagnostic on failure. The diagnostic is the whole point: `unwrap` on a
/// `ParseError` prints a byte offset and nothing else.
fn parse_and_validate(name: &str, source: &str) -> Module {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(module) => module,
        Err(e) => panic!("{name} is not valid WGSL:\n{}", e.emit_to_string(source)),
    };

    // `ValidationFlags::all()` includes STRUCT_LAYOUTS and BINDINGS, the two
    // that matter most here. `Capabilities::default()` is the WebGPU baseline:
    // validating with `all()` would accept features the browser will reject.
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::default());
    if let Err(e) = validator.validate(&module) {
        panic!(
            "{name} failed WGSL validation:\n{}",
            e.emit_to_string(source)
        );
    }
    module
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

/// Byte offset and `f32` component count of each field of a tightly packed
/// `#[repr(C)]` vertex struct, derived from `offset_of!` rather than written out,
/// so the expectation cannot drift from the Rust type it describes.
fn packed_fields(name: &str, offsets: &[usize], size: usize) -> Vec<(usize, usize)> {
    offsets
        .iter()
        .enumerate()
        .map(|(i, &offset)| {
            let end = offsets.get(i + 1).copied().unwrap_or(size);
            let bytes = end - offset;
            assert_eq!(
                bytes % 4,
                0,
                "{name} field {i} spans {bytes} bytes, not a whole number of f32s"
            );
            (offset, bytes / 4)
        })
        .collect()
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

    assert!(
        pairing.orphaned.is_empty(),
        "{:?} under {SHADER_DIR} are validated by this gate but no `include_str!` \
         in renderer.rs reaches them -- no pipeline can use them. Delete the \
         shader, or add the pipeline.",
        pairing.orphaned
    );
    assert!(
        pairing.unresolved.is_empty(),
        "renderer.rs includes {:?}, which do not exist under {SHADER_DIR}.",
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
fn every_shader_declares_the_entry_points_the_renderer_asks_for() {
    for (name, source) in shader_sources() {
        let module = parse_and_validate(&name, &source);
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
            ],
        },
        UniformLayout {
            wgsl_name: "ObjectData",
            rust_size: size_of::<ObjectData>(),
            fields: vec![
                ("model", offset_of!(ObjectData, model)),
                ("color", offset_of!(ObjectData, color)),
            ],
        },
    ];

    for (name, source) in shader_sources() {
        let module = parse_and_validate(&name, &source);

        for UniformLayout {
            wgsl_name: struct_name,
            rust_size,
            fields,
        } in &expected
        {
            let (members, span) = wgsl_struct(&name, &module, struct_name);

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
}

#[test]
fn wgsl_vertex_inputs_match_the_rust_vertex_structs() {
    // Which vertex buffer each pipeline binds. This mapping is the one thing
    // here that mirrors `renderer.rs` rather than being derived from it: the
    // mesh and grid pipelines take `scene::vertex_layout()` over
    // `geometry::Vertex`, the overlay pipeline `overlay_vertex_layout()` over
    // `geometry::LineVertex`. Both layouts take their `array_stride` from
    // `size_of` of these structs, so comparing against the struct is equivalent
    // to comparing against the stride -- see the module note on what that
    // leaves uncovered.
    let mesh_vertex = packed_fields(
        "geometry::Vertex",
        &[
            offset_of!(Vertex, position),
            offset_of!(Vertex, normal),
            offset_of!(Vertex, color),
        ],
        size_of::<Vertex>(),
    );
    let line_vertex = packed_fields(
        "geometry::LineVertex",
        &[
            offset_of!(LineVertex, position),
            offset_of!(LineVertex, color),
        ],
        size_of::<LineVertex>(),
    );

    for (name, source) in shader_sources() {
        let module = parse_and_validate(&name, &source);

        let (rust_name, expected) = match name.as_str() {
            "overlay.wgsl" => ("geometry::LineVertex", &line_vertex),
            "mesh.wgsl" | "grid.wgsl" => ("geometry::Vertex", &mesh_vertex),
            unknown => panic!(
                "{unknown} is reached by a pipeline (the pairing test proves it) but \
                 this test does not know which vertex buffer that pipeline binds. \
                 Name the `geometry::` struct its vertex layout takes its \
                 `array_stride` from and add an arm above.\n\n\
                 Do NOT restore a `_` fallback here. It asserted every unlisted \
                 shader against geometry::Vertex, so a shader nothing bound was \
                 reported GREEN against a buffer nothing supplied, rather than \
                 being skipped -- that is TOOL-18's second finding."
            ),
        };

        let vertex = module
            .entry_points
            .iter()
            .find(|ep| ep.stage == naga::ShaderStage::Vertex)
            .unwrap_or_else(|| panic!("{name} has no vertex entry point"));

        // Locations may arrive either as bound arguments or as members of an
        // unbound struct argument; WGSL allows both and the shaders here use the
        // struct form. Handle both so this does not become a style rule.
        let mut attrs: Vec<(u32, usize)> = Vec::new();
        for (i, arg) in vertex.function.arguments.iter().enumerate() {
            match &arg.binding {
                Some(Binding::Location { location, .. }) => {
                    let what = format!("`{}` argument {i}", vertex.name);
                    attrs.push((*location, f32_components(&name, &module, arg.ty, &what)));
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
                            attrs
                                .push((location, f32_components(&name, &module, member.ty, &what)));
                        }
                    }
                }
            }
        }
        attrs.sort_by_key(|(location, _)| *location);

        assert_eq!(
            attrs.len(),
            expected.len(),
            "{name}: vertex shader reads {} attributes, {rust_name} supplies {}",
            attrs.len(),
            expected.len()
        );

        // Locations must be 0..n with no gaps: `vertex_attr_array!` assigns them
        // consecutively, so a gap means an attribute the buffer never supplies.
        for (slot, ((location, components), (offset, expected_components))) in
            attrs.iter().zip(expected).enumerate()
        {
            assert_eq!(
                *location as usize, slot,
                "{name}: expected @location({slot}), found @location({location})"
            );
            assert_eq!(
                components, expected_components,
                "{name}: @location({location}) reads {components} f32s, but \
                 {rust_name} supplies {expected_components} at byte {offset}"
            );
        }
    }
}
