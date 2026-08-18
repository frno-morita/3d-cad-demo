// SSAO (TOOL-411): screen-space ambient occlusion from the 1x prepass.
//
// One fullscreen triangle (background.wgsl's construction) reading the
// prepass depth and normal (ssao_prepass.wgsl), writing a single occlusion
// factor into an `R8Unorm` target: 1 = open, 0 = fully occluded. The blur
// pass (ssao_blur.wgsl) smooths it, and mesh.wgsl multiplies the result into
// the hemispheric ambient term only — AO on direct light is physically wrong
// and reads muddy, so the key and its specular are never touched.
//
// # Everything here is render space and metres
//
// Positions are reconstructed from `(pixel, depth)` through
// `globals.inv_view_proj` — the exact f64 inverse of the uploaded
// view-projection (uniforms.rs), so the reconstruction is correct under both
// perspective and orthographic projection with no per-mode branch. The
// hemisphere kernel below is scaled by `AO_RADIUS_M`, a distance in metres
// (invariant 5): occlusion reach is a site-scale quantity, not a share of the
// screen, so a close-up shows tight contact shadows and a whole-site view
// shows none — which is the correct behaviour, not a fade hack.
//
// # The occlusion test
//
// For each kernel sample: step off the surface point along a hemisphere
// direction oriented about the prepass normal, project the sample back to the
// screen, and compare the depth the prepass recorded at that pixel with the
// sample's own depth. Scene geometry in front of the sample occludes it;
// a range check on the reconstructed occluder keeps a foreground silhouette
// from darkening the distant background behind it (the classic SSAO halo).

// Occlusion reach, in metres. Site scale: a wall meeting a slab darkens over
// roughly this span — the brief's 0.5-1.0 m band.
const AO_RADIUS_M: f32 = 0.75;
// How much of the hemispheric ambient the darkest occlusion removes. 1.0
// would let a fully-enclosed corner go black; architectural massing reads
// better with a floor under it.
const AO_INTENSITY: f32 = 0.85;
// Self-occlusion guard, in metres: samples start this far off the surface
// along its normal, absorbing depth quantisation and the f32 reconstruction
// rounding (uniforms.rs pins ~1 cm at the 512 m render-space bound).
const AO_BIAS_M: f32 = 0.03;
// Samples per pixel. 12 at 1x is the cost/quality point the ~2 ms budget
// buys; the 4-tap blur that follows is what makes the residual noise
// invisible at this count.
const AO_SAMPLE_COUNT: u32 = 12u;

// Hemisphere kernel about +Z, precomputed. Generator (awk, checked in with
// the row): azimuth on the golden angle `phi = i * 2.3999632`, elevation
// stratified `z = 0.2 + 0.65 * (i + 0.5) / 12`, radius progressive
// `s = 0.2 + 0.8 * ((i + 0.5) / 12)^2` — more samples near the surface where
// contact occlusion lives, none in the grazing band `z < 0.2` where the
// bias would eat them anyway.
const AO_KERNEL: array<vec3<f32>, 12> = array<vec3<f32>, 12>(
    vec3<f32>(0.196128, 0.000000, 0.045732),
    vec3<f32>(-0.150366, 0.137748, 0.059766),
    vec3<f32>(0.019332, -0.220278, 0.078730),
    vec3<f32>(0.150209, 0.195922, 0.104430),
    vec3<f32>(-0.275766, -0.048779, 0.138672),
    vec3<f32>(0.269316, -0.171317, 0.183261),
    vec3<f32>(-0.094098, 0.350039, 0.240003),
    vec3<f32>(-0.187856, -0.361704, 0.310703),
    vec3<f32>(0.424181, 0.154910, 0.397167),
    vec3<f32>(-0.453536, 0.187213, 0.501201),
    vec3<f32>(0.220245, -0.470650, 0.624609),
    vec3<f32>(0.158942, 0.506731, 0.769198),
);

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    grid: vec4<f32>,
    render_origin: vec4<f32>,
    clip_plane: vec4<f32>,
    contour: vec4<f32>,
    // Clip -> render space; the reconstruction below is its only consumer
    // today. Must match the Rust `Globals` byte for byte
    // (crate-wasm/tests/shaders.rs).
    inv_view_proj: mat4x4<f32>,
    // The sun shadow frustum (TOOL-412), declared unused: AO estimates
    // occlusion from the prepass pair and reads no shadow map. The block
    // must match the Rust `Globals` byte for byte, size included.
    light_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
// The prepass pair, at the slots uniforms.rs declares (AO_PREPASS_*_BINDING):
// group 1 beside the object block's slot, never over it.
@group(1) @binding(1) var prepass_depth: texture_depth_2d;
@group(1) @binding(2) var prepass_normal: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    // The standard fullscreen triangle; see background.wgsl.
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOutput;
    out.clip_position = vec4<f32>(corner * 2.0 - vec2<f32>(1.0, 1.0), 1.0, 1.0);
    return out;
}

// Render-space position of the surface at `pixel`, whose prepass depth is
// `depth`: undo the viewport transform to NDC, then the view-projection.
fn reconstruct(pixel: vec2<f32>, depth: f32, dims: vec2<f32>) -> vec3<f32> {
    let uv = (pixel + vec2<f32>(0.5)) / dims;
    let ndc = vec3<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth);
    let h = globals.inv_view_proj * vec4<f32>(ndc, 1.0);
    return h.xyz / h.w;
}

// Interleaved gradient noise (Jimenez 2014): a stable per-pixel rotation
// angle that decorrelates the kernel between neighbours, turning banding
// into high-frequency noise the 4-tap blur removes. No noise texture, no
// frame dependence — a still camera gets a still image.
fn gradient_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(0.06711056 * pixel.x + 0.00583715 * pixel.y));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(prepass_depth));
    let pixel = floor(in.clip_position.xy);
    let depth = textureLoad(prepass_depth, vec2<i32>(pixel), 0);
    // The cleared far plane: sky. Nothing to occlude.
    if (depth >= 1.0) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }

    let p = reconstruct(pixel, depth, dims);
    let encoded = textureLoad(prepass_normal, vec2<i32>(pixel), 0).xyz;
    let n = normalize(encoded * 2.0 - vec3<f32>(1.0));

    // An orthonormal tangent frame about `n`, spun per pixel by the gradient
    // noise: the kernel's azimuth is arbitrary, so the rotation is free.
    let angle = gradient_noise(pixel) * 6.2831853;
    let helper = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(n.x) > 0.9);
    let t = normalize(cross(helper, n));
    let b = cross(n, t);
    let cs = cos(angle);
    let sn = sin(angle);

    var occlusion = 0.0;
    for (var i = 0u; i < AO_SAMPLE_COUNT; i++) {
        let k = AO_KERNEL[i];
        let spun = vec2<f32>(k.x * cs - k.y * sn, k.x * sn + k.y * cs);
        let dir = t * spun.x + b * spun.y + n * k.z;
        // Off the surface by the bias, then out along the hemisphere.
        let sample_pos = p + n * AO_BIAS_M + dir * AO_RADIUS_M;

        let clip = globals.view_proj * vec4<f32>(sample_pos, 1.0);
        // Behind a perspective eye: no screen position to test.
        if (clip.w <= 0.0) {
            continue;
        }
        let ndc = clip.xyz / clip.w;
        if (abs(ndc.x) > 1.0 || abs(ndc.y) > 1.0) {
            continue;
        }
        let sample_pixel = floor(vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * dims);
        let scene_depth = textureLoad(prepass_depth, vec2<i32>(sample_pixel), 0);
        // Open in this direction: the scene at that pixel is behind the
        // sample point (depth grows into the screen under both projections).
        if (scene_depth >= ndc.z) {
            continue;
        }
        // The occluder the prepass recorded there. The range check fades its
        // contribution with distance from the shaded point, so a near
        // silhouette does not halo the far wall behind it: full weight inside
        // the radius, ~zero a few radii out.
        let q = reconstruct(sample_pixel, scene_depth, dims);
        occlusion += smoothstep(0.0, 1.0, AO_RADIUS_M / max(distance(p, q), 1.0e-4));
    }

    let ao = 1.0 - AO_INTENSITY * (occlusion / f32(AO_SAMPLE_COUNT));
    return vec4<f32>(clamp(ao, 0.0, 1.0), 0.0, 0.0, 1.0);
}
