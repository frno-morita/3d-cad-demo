// SSAO prepass (TOOL-411): the 1x depth + normal targets of the opaque solids.
//
// The main pass is 4x MSAA straight to a resolve, so an AO pass has no
// non-multisampled inputs to read from it — this thin prepass re-draws the
// same culled walk at 1x, writing only what the SSAO pass needs: hardware
// depth into a `Depth32Float` attachment and the render-space normal into an
// `Rgba8Unorm` target (encoded `n * 0.5 + 0.5`). Colour, lighting, contour
// rings — everything else the mesh shader does — is deliberately absent.
//
// These two targets are also the D12 room this row leaves: TOOL-412's shadow
// receive and any later post-processing (outline modes, depth-of-field) read
// the same 1x depth/normal pair. `renderer.rs#fn create_ao_resources` is the
// helper that owns their creation and sizes them with the surface.
//
// # The TOOL-204 section cut holds here too
//
// The fragment stage repeats mesh.wgsl's clip-plane discard, and that is a
// correctness requirement, not symmetry: geometry the section hides must not
// reach the depth buffer the SSAO pass reads, or clipped-away solids would
// still darken the surfaces around them.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    grid: vec4<f32>,
    render_origin: vec4<f32>,
    clip_plane: vec4<f32>,
    contour: vec4<f32>,
    // Unused here; declared because the block must match the Rust `Globals`
    // byte for byte (crate-wasm/tests/shaders.rs), size included.
    inv_view_proj: mat4x4<f32>,
    // The sun shadow frustum (TOOL-412), unused here for inv_view_proj's
    // reason: the prepass feeds AO alone; shadow.wgsl is the depth pass.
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
    // Unused: the prepass writes no colour. Declared because the pipeline
    // binds the same mesh vertex buffer, and the gate holds every shader to
    // the full layout its buffer supplies (crate-wasm/tests/shaders.rs).
    @location(2) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world = object.model * vec4<f32>(in.position, 1.0);
    out.world_position = world.xyz;
    // Rigid transforms and uniform scale only, mesh.wgsl's premise: the upper
    // 3x3 transforms normals without an inverse-transpose.
    out.world_normal = normalize((object.model * vec4<f32>(in.normal, 0.0)).xyz);
    out.clip_position = globals.view_proj * world;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // The live section (TOOL-204), exactly as mesh.wgsl tests it: a fragment
    // the cut hides writes neither depth nor normal here.
    if (dot(in.world_position, globals.clip_plane.xyz) - globals.clip_plane.w < 0.0) {
        discard;
    }
    // Encode the unit normal into unorm8 lanes; ssao.wgsl decodes with
    // `n * 2 - 1` and renormalises.
    let n = normalize(in.world_normal) * 0.5 + vec3<f32>(0.5);
    return vec4<f32>(n, 1.0);
}
