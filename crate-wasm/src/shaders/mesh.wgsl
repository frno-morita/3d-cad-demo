// Opaque lit mesh shader.
//
// Z-up world space. Faces are flat-shaded (normals are per-face), which suits
// architectural solids. Lighting is a directional key light plus a hemispheric
// ambient term so that downward-facing surfaces stay readable.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // xyz = normalized direction *toward* the light.
    light_dir: vec4<f32>,
    // x = minor spacing, y = major spacing, z = fade start, w = fade end.
    grid: vec4<f32>,
    // xyz = the render origin's offset: model = render + render_origin.xyz.
    // Unused here -- this shader works entirely in render space -- but declared
    // because one uniform buffer is bound to all three pipelines, and
    // crate/tests/shaders.rs compares every declaration of this struct against
    // the Rust `Globals` it is memcpy'd from, size included (0.7a).
    render_origin: vec4<f32>,
    // The live section cut (TOOL-204): xyz = unit normal toward the kept side,
    // w = signed distance from the render-space origin. A fragment on the
    // wrong side is discarded. [0,0,0,-MAX] when no section is active, which
    // keeps everything -- a value, not a mode, so there is no branch on one.
    clip_plane: vec4<f32>,
};

struct ObjectData {
    model: mat4x4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> object: ObjectData;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world = object.model * vec4<f32>(in.position, 1.0);
    out.world_position = world.xyz;
    // Only rigid transforms and uniform scale are used, so the upper 3x3 of the
    // model matrix transforms normals correctly without an inverse-transpose.
    out.world_normal = normalize((object.model * vec4<f32>(in.normal, 0.0)).xyz);
    out.color = in.color * object.color.rgb;
    out.clip_position = globals.view_proj * world;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // The live section (TOOL-204): fragments behind the cut are not drawn.
    // The test runs in render space, which is where `world_position` already
    // lives despite its name (renderer.rs's module header: everything this
    // renderer submits is render space). When no section is active the
    // uploaded constant is [0,0,0,-MAX] and this never discards.
    if (dot(in.world_position, globals.clip_plane.xyz) - globals.clip_plane.w < 0.0) {
        discard;
    }
    let n = normalize(in.world_normal);
    let l = normalize(globals.light_dir.xyz);
    let v = normalize(globals.camera_pos.xyz - in.world_position);

    // Hemispheric ambient: brighter from above (+Z), cooler from below.
    let sky = vec3<f32>(0.34, 0.38, 0.46);
    let ground = vec3<f32>(0.14, 0.13, 0.12);
    let hemi = mix(ground, sky, clamp(n.z * 0.5 + 0.5, 0.0, 1.0));

    let diffuse = max(dot(n, l), 0.0);

    // Modest Blinn-Phong highlight keeps large flat surfaces from looking dead.
    let h = normalize(l + v);
    let specular = pow(max(dot(n, h), 0.0), 48.0) * 0.18;

    let lit = in.color * (hemi + diffuse * 0.85) + vec3<f32>(specular);

    // Gamma is handled by the sRGB surface format, so output linear here.
    return vec4<f32>(lit, object.color.a);
}
