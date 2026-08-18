// Overlay line shader: wireframes, selection outlines, gumball handles,
// rubber-band previews and snap markers.
//
// Unlit by design. These are UI, not geometry: shading a selection outline by a
// light direction makes it fade out exactly where it crosses a dark face, which
// is where it is needed most. Colour arrives per vertex so that every overlay in
// a frame batches into one buffer and one draw per depth class.
//
// Rendered with `PrimitiveTopology::LineList`, so vertices come in pairs and
// lines are one pixel wide -- WebGPU has no `lineWidth`. Thick lines (the
// gumball's grab targets) will need vertex-shader quad expansion, which changes
// this shader's inputs but nothing outside renderer.rs.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    grid: vec4<f32>,
    // xyz = the render origin's offset: model = render + render_origin.xyz.
    // Unused here -- overlay positions arrive in render space already -- but
    // declared because one uniform buffer is bound to all three pipelines, and
    // crate/tests/shaders.rs compares every declaration of this struct against
    // the Rust `Globals` it is memcpy'd from, size included (0.7a).
    render_origin: vec4<f32>,
    // The live section cut (TOOL-204), declared unused: one buffer serves
    // every pipeline, and crate/tests/shaders.rs compares each declaration
    // against the Rust `Globals`, size included. Overlay lines are UI --
    // wireframes, handles, markers -- and UI is not sectioned: a gumball
    // handle behind the cut must still drag, for the reason the overlay is
    // unlit (see the header).
    clip_plane: vec4<f32>,
    // The terrain contour display (TOOL-410), declared unused for the same
    // one-buffer reason: mesh.wgsl consumes it, overlay lines never ring.
    contour: vec4<f32>,
    // Clip -> render space (TOOL-411), declared unused for the same
    // one-buffer reason: the SSAO pass consumes it, and overlay lines are UI
    // — they neither occlude nor receive ambient occlusion.
    inv_view_proj: mat4x4<f32>,
    // The sun shadow frustum (TOOL-412), declared unused for the same
    // one-buffer reason: UI is unlit by design, and unlit UI casts and
    // receives no shadow.
    light_view_proj: mat4x4<f32>,
};

struct ObjectData {
    model: mat4x4<f32>,
    color: vec4<f32>,
    // Per-object display flags (TOOL-410), unused here -- overlays are UI,
    // not terrain -- but compared field for field against the Rust
    // `ObjectData` like every declaration of it (crate/tests/shaders.rs).
    flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> object: ObjectData;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    // Positions are already world-space, so the bound object slot is the
    // identity. Going through `model` anyway leaves room for batching an
    // overlay per object later without touching the vertex format.
    let world = object.model * vec4<f32>(in.position, 1.0);
    out.clip_position = globals.view_proj * world;
    // Tint by the object colour so a whole batch can be dimmed or highlighted
    // from the uniform without rewriting the vertex buffer.
    out.color = in.color * object.color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Fully transparent segments are a normal way for a caller to switch an
    // overlay off; discarding beats blending a no-op.
    if (in.color.a <= 0.001) {
        discard;
    }
    // Gamma is handled by the sRGB surface format, so output linear here.
    return in.color;
}
