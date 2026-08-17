// Opaque lit mesh shader.
//
// Z-up world space. Faces are flat-shaded (normals are per-face), which suits
// architectural solids. Lighting is a directional key light plus a hemispheric
// ambient term so that downward-facing surfaces stay readable.
//
// # The rig and the tone map (TOOL-409)
//
// The key is slightly WARM and the hemispheric fill slightly COOL -- the
// daylight split every physical site has -- so orientation reads as a colour
// temperature shift as well as a brightness step, instead of the flat grey
// the first rig produced. Output goes through a filmic tone map
// (`tonemap_aces` below): highlights roll off instead of clipping, which is
// what lets the key run bright enough for sunlit faces to read near-white
// over the sky-gradient background (background.wgsl) while specular ping
// stays bounded.
//
// Every rig value is a named constant below, not an inline literal: when real
// display modes land (`PLAN.d/1.4.md`) these become per-mode parameters, and
// one named site per value is the room left for that (D12).

// Key light tint: slightly warm, as sunlight against a blue sky reads.
const KEY_COLOR: vec3<f32> = vec3<f32>(1.05, 1.00, 0.93);
// Diffuse weight of the key. Headroom above the old 0.85 is deliberate: the
// tone map compresses the top end back into range.
const KEY_STRENGTH: f32 = 0.95;
// Hemispheric fill, cool from above (+Z)...
const SKY_FILL_COLOR: vec3<f32> = vec3<f32>(0.40, 0.44, 0.52);
// ...and dim, slightly warm bounce from below.
const GROUND_FILL_COLOR: vec3<f32> = vec3<f32>(0.20, 0.19, 0.18);
// Modest Blinn-Phong highlight keeps large flat surfaces from looking dead.
const SPECULAR_POWER: f32 = 48.0;
const SPECULAR_STRENGTH: f32 = 0.15;
// Linear scene exposure feeding the tone map.
const EXPOSURE: f32 = 1.1;

// The ACES filmic fit (Narkowicz 2015): the canonical five constants of the
// single-curve approximation `x(ax + b) / (x(cx + d) + e)`.
const ACES_A: f32 = 2.51;
const ACES_B: f32 = 0.03;
const ACES_C: f32 = 2.43;
const ACES_D: f32 = 0.59;
const ACES_E: f32 = 0.14;

// Filmic tone map: monotone, [0,1]-bounded, with a shoulder that rolls
// highlights off smoothly. Applied to LINEAR light; the sRGB surface format
// still does the transfer-function encode after it.
fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let mapped = (x * (ACES_A * x + ACES_B)) / (x * (ACES_C * x + ACES_D) + ACES_E);
    return clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0));
}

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

    // Hemispheric ambient: brighter and cooler from above (+Z).
    let hemi = mix(GROUND_FILL_COLOR, SKY_FILL_COLOR, clamp(n.z * 0.5 + 0.5, 0.0, 1.0));

    let diffuse = max(dot(n, l), 0.0);

    let h = normalize(l + v);
    let specular = pow(max(dot(n, h), 0.0), SPECULAR_POWER) * SPECULAR_STRENGTH;

    // Both the diffuse key and its highlight carry the key's warm tint; the
    // fill carries the sky's cool one. See the rig header.
    let lit = in.color * (hemi + diffuse * KEY_STRENGTH * KEY_COLOR) + specular * KEY_COLOR;

    // Filmic roll-off, then linear out: the transfer-function encode (gamma)
    // is still the sRGB surface format's job.
    let mapped = tonemap_aces(lit * EXPOSURE);
    return vec4<f32>(mapped, object.color.a);
}
