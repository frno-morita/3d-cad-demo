// Sun shadow depth pass (TOOL-412): the opaque solids, drawn from the sun's
// frame into the shadow map.
//
// Depth-only: the pipeline this shader is bound with declares NO colour
// target, so the fragment stage writes nothing — its whole job is the clip
// test below, and the hardware depth attachment records the rest. The vertex
// stage projects with `globals.light_view_proj` rather than the camera's
// `view_proj`: the map is what the sun sees, fitted per frame to the drawn
// set by uniforms.rs#light_view_projection.
//
// The mesh vertex buffer is bound unchanged (the same `GpuMesh` the main
// pass draws), so the vertex input is the full layout — normals and colours
// declared and unused, ssao_prepass.wgsl's own pattern.
//
// # The TOOL-204 section cut holds here too — and here it is load-bearing
//
// The fragment stage repeats mesh.wgsl's clip-plane discard, and that is a
// correctness requirement, not symmetry: geometry the live section has cut
// away must not reach the shadow map, or the cut would still cast — a ghost
// shadow of a building that is no longer drawn, which is the failure the
// brief names. ssao_prepass.wgsl discards for the same reason one pass over.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    grid: vec4<f32>,
    render_origin: vec4<f32>,
    clip_plane: vec4<f32>,
    contour: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    // This pass's projection: render space -> the sun's fitted orthographic
    // clip space. Every field above is declared for the one reason the other
    // depth-class shaders declare them — the block must match the Rust
    // `Globals` byte for byte, size included (crate-wasm/tests/shaders.rs).
    light_view_proj: mat4x4<f32>,
};

struct ObjectData {
    model: mat4x4<f32>,
    color: vec4<f32>,
    flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> object: ObjectData;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Unused: a depth pass writes no colour. Declared because the pipeline
    // binds the mesh vertex buffer, and the gate holds every shader to the
    // full layout its buffer supplies (crate-wasm/tests/shaders.rs).
    @location(2) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    // The fragment stage's only input: the section test below runs in render
    // space, exactly as mesh.wgsl's does.
    @location(0) world_position: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world = object.model * vec4<f32>(in.position, 1.0);
    out.world_position = world.xyz;
    // The sun's frame, not the camera's — the one difference from
    // ssao_prepass.wgsl's vertex stage.
    out.clip_position = globals.light_view_proj * world;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) {
    // The live section (TOOL-204), exactly as mesh.wgsl tests it: a fragment
    // the cut hides writes no depth here, so it casts no shadow — the ghost
    // shadow is the named failure this line refuses.
    if (dot(in.world_position, globals.clip_plane.xyz) - globals.clip_plane.w < 0.0) {
        discard;
    }
}
