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
//! Three failure classes are covered, matching the three named in the task:
//!
//! 1. **The shader is not valid WGSL** — `parse_and_validate`.
//! 2. **A uniform field moved** — WGSL member offsets and struct size are
//!    compared against `uniforms::Globals` / `uniforms::ObjectData`. Validation
//!    alone cannot catch this: both sides are individually legal.
//! 3. **A vertex attribute disagrees with the buffer** — WGSL `@location`
//!    bindings are compared against `geometry::Vertex` / `geometry::LineVertex`.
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

use std::mem::{offset_of, size_of};
use std::path::PathBuf;

use aurora::geometry::{LineVertex, Vertex};
use aurora::uniforms::{Globals, ObjectData};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, Module, ScalarKind, StructMember, TypeInner};

/// `include_str!` in `renderer.rs` resolves relative to `src/`, so the shaders
/// live beside it rather than in a top-level `shaders/`.
const SHADER_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders");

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
            _ => ("geometry::Vertex", &mesh_vertex),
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
