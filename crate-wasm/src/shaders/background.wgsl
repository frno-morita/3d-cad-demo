// Sky-gradient background (TOOL-409).
//
// One fullscreen triangle, drawn as the first draw of the main pass: what the
// viewer sees behind the model, replacing the flat near-black clear that made
// the viewport read as a dark void. The gradient is **screen-vertical** --
// pale toward the bottom of the viewport, dimming to a muted blue at the top
// -- and deliberately NOT horizon-locked: a horizon needs the inverse
// view-projection, which `Globals` does not carry, and locking would collapse
// a plan view (looking straight down, half an architect's day) to the single
// below-horizon colour. A screen-fixed gradient keeps every view -- plan,
// elevation, perspective -- on the same quiet backdrop, which is how the
// CAD seats this product courts behave (Rhino's default gradient background
// is screen-fixed too).
//
// # This shader binds nothing, on purpose
//
// Its pipeline is created over an EMPTY pipeline layout (renderer.rs), with no
// vertex buffer: the triangle comes from `@builtin(vertex_index)` and the
// colours from the constants below. So unlike mesh/grid/overlay it declares
// neither `Globals` nor `ObjectData` -- there is no buffer here for a struct
// mismatch to misread, and `crate-wasm/tests/shaders.rs` pins exactly that
// (a binding added here must flip the expectations named there).
//
// # Colours are named constants, and linear
//
// The surface format is sRGB, so values here are linear light chosen for
// their displayed (sRGB) appearance. They are constants -- not uniforms --
// until real display modes land (`PLAN.d/1.4.md`); at that point background
// colours become per-mode parameters, and this file is the one place they
// live (D12: the room left is the single site, not a premature parameter
// block). The mesh pass tone-maps (mesh.wgsl); this pass does not -- these
// constants ARE the displayed intent, with nothing upstream to compress.

// Muted blue at the top of the viewport (~sRGB #97a8c2).
const SKY_ZENITH: vec3<f32> = vec3<f32>(0.31, 0.40, 0.54);
// Pale warm-grey at the bottom, where the model usually meets it
// (~sRGB #d6dde4).
const SKY_HORIZON: vec3<f32> = vec3<f32>(0.68, 0.73, 0.80);
// Exponent shaping the mix: > 1.0 holds the pale band low, so the upper
// two-thirds of the viewport stay calm behind toolbars and the model.
const SKY_CURVE: f32 = 1.35;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    // NDC y, interpolated: -1 at the bottom of the viewport, +1 at the top.
    @location(0) ndc_y: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    // The standard fullscreen triangle: indices 0,1,2 land on (-1,-1), (3,-1),
    // (-1,3), covering the whole viewport with no vertex buffer bound.
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    let ndc = corner * 2.0 - vec2<f32>(1.0, 1.0);
    var out: VertexOutput;
    // On the far plane. The pipeline neither tests nor writes depth, but far
    // is still the honest place for a backdrop to sit.
    out.clip_position = vec4<f32>(ndc, 1.0, 1.0);
    out.ndc_y = ndc.y;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // 0 at the bottom of the viewport, 1 at the top; clamped because the
    // triangle's corners interpolate past the visible range.
    let up = clamp(in.ndc_y * 0.5 + 0.5, 0.0, 1.0);
    let t = pow(up, SKY_CURVE);
    return vec4<f32>(mix(SKY_HORIZON, SKY_ZENITH, t), 1.0);
}
