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

// --- Terrain contour rings (TOOL-410) ---
//
// Iso-elevation lines drawn per fragment on terrain-flagged objects
// (object.flags.x), fwidth-anti-aliased exactly like grid.wgsl's
// grid_coverage, one dimension down: distance to the nearest multiple of the
// interval, in pixels. The interval and index period arrive in
// globals.contour (x = metres, 0 = the off state -- a value, not a mode
// flag, clip_plane's pattern; y = every Nth ring is an index contour).
// Rings DARKEN the lit terrain multiplicatively rather than painting an ink
// colour over it, so they shade with the surface -- draped, not decaled --
// and they cannot go stale: the elevation is the mesh being drawn.
//
// Line widths in pixels: the index ring is the heavier of the two, the
// grid's major/minor split one level up.
const CONTOUR_MINOR_WIDTH: f32 = 1.0;
const CONTOUR_INDEX_WIDTH: f32 = 1.7;
// How far each ring class darkens the surface under it.
const CONTOUR_MINOR_STRENGTH: f32 = 0.38;
const CONTOUR_INDEX_STRENGTH: f32 = 0.62;
// The crowding band, in lines per pixel (that is what fwidth of the scaled
// elevation measures): rings start fading when they close to 4 px apart and
// are gone by 2 px, which is the moire guard steep slopes need. Index rings
// run the same rule at their own 5x-wider spacing, so they persist after
// the minors fade -- the topo-map zoom-out behaviour.
const CONTOUR_CROWD_START: f32 = 0.25;
const CONTOUR_CROWD_END: f32 = 0.5;

// --- Sun shadow receive (TOOL-412) ---
//
// A single fitted cascade, a comparison sampler, and a 3x3 PCF over it —
// the brief's whole shadow rig. The map is shadow.wgsl's depth pass; this
// shader is its only reader. The bias is in TEXELS of the map, not metres:
// the fitted frustum's texel footprint scales with the drawn set (a house's
// texel is millimetres, a site's is decimetres), so a constant metre bias
// would over-detach a small scene and under-detach a large one. The texel
// size in metres arrives in `light_dir.w`, uploaded by Globals::with_light.
//
// The constant term covers depth-map quantization on faces well-aligned
// with the light; the slope-scaled term covers grazing faces, whose depth
// changes fastest per texel — the classic acne/peter-panning trade, tuned
// so flat roofs stay clean at the default sun without contact gaps opening
// at wall/ground junctions.
const SHADOW_BIAS_CONST_TEXELS: f32 = 1.0;
const SHADOW_BIAS_SLOPE_TEXELS: f32 = 2.5;

// The fraction of the sun reaching `world_position`: 1.0 fully lit, 0.0
// fully shadowed. 3x3 PCF — nine hardware-comparison taps, each itself a
// 2x2 footprint estimate — which at the map's fitted texel size softens the
// stair-step a single tap leaves on every shadow edge.
//
// A face turned AWAY from the sun is sampled too (TOOL-516 made the call
// unconditional — `textureSampleCompare` requires uniform control flow), but
// its result is discarded by the caller's select: it is in shade by its own
// orientation, the diffuse term is already zero there, and its sample reads
// the surface's own depth — self-shadow acne no bias can tune away.
fn sun_shadow(world_position: vec3<f32>, ndotl: f32) -> f32 {
    let light_clip = globals.light_view_proj * vec4<f32>(world_position, 1.0);
    // Orthographic: w is 1.0, but divide anyway — the unfitted identity
    // matrix and any later perspective light both come out right.
    let light_ndc = light_clip.xyz / light_clip.w;
    // Outside the fitted frustum there is no map to consult. NDC x/y outside
    // [-1, 1] is off the fitted rect; z outside [0, 1] is beyond the depth
    // span. Both read LIT, not shadowed: the alternative darkens everything
    // the fit excluded, which is the whole scene whenever the camera looks
    // at empty ground beside the model. The unfitted identity frame lands
    // here too — NDC 0 is inside the cube — samples the cleared map, and
    // reads lit for the same reason.
    //
    // The out-of-frustum test cannot be an early `return` (TOOL-516): the
    // condition derives from `world_position`, a per-fragment-varying
    // argument, so the branch is non-uniform and the `textureSampleCompare`
    // below it would sit in non-uniform control flow — the browser rejects
    // the module. Compute both branches unconditionally and select instead
    // (the same idiom as the caller's ndotl guard).
    let in_frustum = !any(light_ndc.xy < vec2<f32>(-1.0)) && !any(light_ndc.xy > vec2<f32>(1.0)) &&
        light_ndc.z >= 0.0 && light_ndc.z <= 1.0;
    // NDC [-1, 1] -> uv [0, 1], flipping y: NDC +y is up, texture v grows
    // down. The shadow pass rasterised with the same convention, so this is
    // the one place the flip lives.
    let uv = vec2<f32>(light_ndc.x * 0.5 + 0.5, 0.5 - light_ndc.y * 0.5);
    // Slope-scaled bias, texels -> NDC depth: light_dir.w is the fitted
    // span over the map size, which is exactly one texel in NDC units (NDC
    // depth spans [0, 1] over the fitted span). Grazing faces get the
    // larger push toward the light — their depth changes fastest per texel.
    let texel_ndc = globals.light_dir.w;
    let bias = (SHADOW_BIAS_CONST_TEXELS + SHADOW_BIAS_SLOPE_TEXELS * (1.0 - ndotl)) * texel_ndc;
    let depth = light_ndc.z - bias;
    let texel_uv = 1.0 / vec2<f32>(textureDimensions(shadow_map));
    var lit = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let offset = vec2<f32>(f32(dx), f32(dy)) * texel_uv;
            lit = lit + textureSampleCompare(shadow_map, shadow_sampler, uv + offset, depth);
        }
    }
    let shadowed = lit / 9.0;
    // Out of frustum reads LIT (no map to consult); in frustum reads the tap.
    return select(1.0, shadowed, in_frustum);
}

// Coverage of the nearest iso-elevation line at `spacing` metres, `width`
// pixels wide, anti-aliased to ~1 px and faded out where lines crowd.
// grid.wgsl#fn grid_coverage is the recipe this follows.
fn contour_coverage(elevation: f32, spacing: f32, width: f32) -> f32 {
    let c = elevation / spacing;
    let deriv = max(fwidth(c), 1e-8);
    // Distance to the nearest line, measured in line-widths.
    let d = abs(fract(c - 0.5) - 0.5) / (deriv * width);
    let crowd = 1.0 - smoothstep(CONTOUR_CROWD_START, CONTOUR_CROWD_END, deriv);
    return (1.0 - min(d, 1.0)) * crowd;
}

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
    // The contour rings read .z to recover model elevation (TOOL-410) --
    // everything else in this shader stays render-space. The add-back is
    // exact: the offset snaps to 1024 m, which f32 carries exactly at site
    // scale (uniforms.rs, Globals::new).
    render_origin: vec4<f32>,
    // The live section cut (TOOL-204): xyz = unit normal toward the kept side,
    // w = signed distance from the render-space origin. A fragment on the
    // wrong side is discarded. [0,0,0,-MAX] when no section is active, which
    // keeps everything -- a value, not a mode, so there is no branch on one.
    clip_plane: vec4<f32>,
    // Terrain contour rings (TOOL-410): x = interval in metres, 0 = off;
    // y = every Nth ring is an index contour; z/w reserved. See the constants
    // above for the look.
    contour: vec4<f32>,
    // Clip -> render space (TOOL-411). Unused here — the SSAO pass is the
    // consumer — but the block must match the Rust `Globals` byte for byte,
    // size included (crate-wasm/tests/shaders.rs).
    inv_view_proj: mat4x4<f32>,
    // Render space -> the sun's shadow-map clip space (TOOL-412): the
    // orthographic frustum fitted per frame to the drawn set by
    // uniforms.rs#light_view_projection. This shader is its consumer — both
    // sampling the map below and, in the shadow depth pass's sibling
    // (shadow.wgsl), drawing with it. Identity when no light was fitted;
    // the receive below then samples a cleared map and reads fully lit.
    light_view_proj: mat4x4<f32>,
};

struct ObjectData {
    model: mat4x4<f32>,
    color: vec4<f32>,
    // x = 1.0 marks a terrain object: the contour rings above apply to it
    // and to nothing else. y (per-object interval override) and z
    // (slope/aspect tint) are reserved lanes, uploaded zero today (TOOL-410).
    flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> object: ObjectData;
// The blurred screen-space ambient-occlusion map (TOOL-411), 1x while this
// pass is multisampled — one factor per pixel, shared by every sample of it,
// which is the accepted quality trade (the brief rules out per-sample AO).
// Bound at uniforms.rs's AO_MAP_BINDING; grid.wgsl and overlay.wgsl do not
// declare this group, which is what keeps AO off the reference grid and the
// UI overlay by construction.
@group(2) @binding(0) var ao_map: texture_2d<f32>;
// The sun shadow map and its comparison sampler (TOOL-412), at
// uniforms.rs's SHADOW_*_BINDING slots. Group 3 beside the AO map — the
// same one-group-per-post-effect construction — so grid and overlay keep
// shadows off themselves by never declaring the group, which is what the
// brief's "the grid quad neither casts nor receives" compiles down to.
@group(3) @binding(0) var shadow_map: texture_depth_2d;
@group(3) @binding(1) var shadow_sampler: sampler_comparison;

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

    // Screen-space ambient occlusion (TOOL-411): one factor for this pixel,
    // multiplying the AMBIENT term only. The key light and its specular stay
    // un-occluded — AO on direct light is physically wrong and reads muddy
    // (the brief's constraint, stated where the sum happens).
    let ao = textureLoad(ao_map, vec2<i32>(in.clip_position.xy), 0).r;

    let diffuse = max(dot(n, l), 0.0);

    // The sun shadow (TOOL-412): the direct sun is the ONLY term it gates.
    // The hemispheric fill is sky light, which no building occludes from
    // above; AO already covers contact darkening. Gating the ambient half
    // would double-darken — the mud the brief's "no visible acne" line is
    // really about. The sample is UNCONDITIONAL: `textureSampleCompare` must
    // be called from uniform control flow, and the `if (diffuse > 0.0)` this
    // used to sit inside is non-uniform (diffuse derives from a per-fragment
    // varying) — the browser rejected the module and the model never drew
    // (TOOL-516). The orientation guard moves into a select instead: a face
    // turned away reads fully lit, and its diffuse term is already 0 so the
    // shadow multiplies out — the standard shadow-map idiom (sample
    // unconditionally, let the lighting term gate). Sampling a back face is
    // safe: it reads the surface's own depth, which no bias could tune, so
    // the select keeps it out of the result.
    let shadow_raw = sun_shadow(in.world_position, diffuse);
    let shadow = select(1.0, shadow_raw, diffuse > 0.0);

    let h = normalize(l + v);
    let specular = pow(max(dot(n, h), 0.0), SPECULAR_POWER) * SPECULAR_STRENGTH;

    // Both the diffuse key and its highlight carry the key's warm tint; the
    // fill carries the sky's cool one. See the rig header. The shadow factor
    // multiplies the sun's whole contribution — diffuse AND specular, since a
    // highlight in shadow is a light leak — and nothing else.
    var lit = in.color * (hemi * ao + diffuse * shadow * KEY_STRENGTH * KEY_COLOR) + specular * shadow * KEY_COLOR;

    // Terrain contour rings (TOOL-410): derived per fragment from the mesh
    // being drawn, so they cannot go stale, and gated on data -- the object's
    // terrain flag and a non-zero interval -- so every other solid takes the
    // false branch and renders exactly as before. world_position is render
    // space (renderer.rs header); adding the origin's z back recovers model
    // elevation, the one model coordinate the rings are lines of.
    if (object.flags.x > 0.5 && globals.contour.x > 0.0) {
        let elevation = in.world_position.z + globals.render_origin.z;
        let interval = globals.contour.x;
        let index_every = max(globals.contour.y, 1.0);
        let minor = contour_coverage(elevation, interval, CONTOUR_MINOR_WIDTH);
        let index = contour_coverage(elevation, interval * index_every, CONTOUR_INDEX_WIDTH);
        // The heavier index ring wins where they coincide (every index ring
        // is also a minor ring); max, not sum, keeps the darkening bounded.
        let darken = max(minor * CONTOUR_MINOR_STRENGTH, index * CONTOUR_INDEX_STRENGTH);
        lit = lit * (1.0 - darken);
    }

    // Filmic roll-off, then linear out: the transfer-function encode (gamma)
    // is still the sRGB surface format's job.
    let mapped = tonemap_aces(lit * EXPOSURE);
    return vec4<f32>(mapped, object.color.a);
}
