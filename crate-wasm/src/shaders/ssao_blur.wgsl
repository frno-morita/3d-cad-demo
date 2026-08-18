// SSAO blur (TOOL-411): the brief's 4-tap smoothing pass.
//
// The raw AO (ssao.wgsl) carries deliberate high-frequency noise — the
// per-pixel kernel rotation trades banding for it — and this pass removes it:
// four bilinear taps placed 1.5 texels out on the diagonals, each averaging a
// 2x2 quad through the filtering sampler, so the write is an even 16-texel
// box for five texture instructions. Output goes to the `R8Unorm` map
// mesh.wgsl composites into the hemispheric ambient.
//
// Depth-blind on purpose: at a 16-texel footprint the worst cross-silhouette
// bleed is a pixel-scale rim, invisible under the MSAA edge, and a bilateral
// weight would put two more texture reads and a divide on every pixel of the
// frame. The brief names "bilateral or 4-tap" as the accepted band; this is
// the 4-tap end of it.

// The four diagonal tap centres, in texels. 1.5 lands each tap exactly
// between four texel centres, which is what makes bilinear average them
// evenly.
const BLUR_TAP_TEXELS: f32 = 1.5;

// The raw AO and its sampler, at the slots uniforms.rs declares
// (AO_RAW_BINDING / AO_SAMPLER_BINDING): group 0 beside the globals block's
// slot, never over it — this pass binds no globals at all.
@group(0) @binding(1) var ao_raw: texture_2d<f32>;
@group(0) @binding(2) var ao_sampler: sampler;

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

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(ao_raw));
    let uv = in.clip_position.xy / dims;
    let step = vec2<f32>(BLUR_TAP_TEXELS) / dims;

    let sum = textureSampleLevel(ao_raw, ao_sampler, uv + step * vec2<f32>(-1.0, -1.0), 0.0).r
        + textureSampleLevel(ao_raw, ao_sampler, uv + step * vec2<f32>(1.0, -1.0), 0.0).r
        + textureSampleLevel(ao_raw, ao_sampler, uv + step * vec2<f32>(-1.0, 1.0), 0.0).r
        + textureSampleLevel(ao_raw, ao_sampler, uv + step * vec2<f32>(1.0, 1.0), 0.0).r;
    return vec4<f32>(sum * 0.25, 0.0, 0.0, 1.0);
}
