// Procedural ground grid, painted onto a large quad in the XY plane at z = 0.
//
// Lines are derived analytically from model coordinates and anti-aliased with
// screen-space derivatives, so they stay one pixel wide at any zoom instead of
// aliasing like line geometry would. Distance fade makes the finite quad read
// as an infinite ground plane.
//
// Spacing is metric: 1 m minor, 10 m major (supplied via uniforms).
//
// # Model coordinates, in a pipeline that is otherwise render-space (0.7a)
//
// Everything the renderer submits is in *render* space -- model space minus the
// document origin offset, which is what keeps f32 near zero at site scale
// (AGENTS.md invariant 3). This shader is the one place that has to undo that:
// a grid line and a red/green world axis mean nothing unless they are drawn at
// *model* x and y. `globals.render_origin` carries the offset for exactly this,
// and `fs_main` adds it back.
//
// Before that field existed the lines followed the render origin: the 1 m minor
// lines survived (the origin snaps to 1024 m, an integer number of them) but the
// 10 m major lines slipped by 0.4 m and the "world axes" were drawn wherever the
// render origin happened to be.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    // x = minor spacing, y = major spacing, z = fade start, w = fade end.
    grid: vec4<f32>,
    // xyz = the render origin's offset: model = render + render_origin.xyz.
    render_origin: vec4<f32>,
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
    // Render space, not model space -- see the header. Kept small on purpose:
    // the offset is added back in the fragment shader rather than here, so the
    // value interpolated across a 4 km quad is metres rather than site
    // coordinates and keeps its f32 precision.
    @location(0) render_position: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let render = object.model * vec4<f32>(in.position, 1.0);
    out.render_position = render.xyz;
    out.clip_position = globals.view_proj * render;
    return out;
}

/// Coverage of the nearest grid line at `spacing`, anti-aliased to ~1px.
fn grid_coverage(p: vec2<f32>, spacing: f32) -> f32 {
    let c = p / spacing;
    let deriv = max(fwidth(c), vec2<f32>(1e-8));
    // Distance to the nearest line, measured in pixels.
    let d = abs(fract(c - 0.5) - 0.5) / deriv;
    return 1.0 - min(min(d.x, d.y), 1.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Back to model space, for the lines and the axes only. The offset is an
    // exact multiple of 1024 m in f32 (uniforms.rs states why), so this adds no
    // error beyond quantising p to the f32 spacing at site coordinates -- ~1 mm
    // at 12 km, against a line one pixel wide.
    let p = in.render_position.xy + globals.render_origin.xy;

    let minor_spacing = globals.grid.x;
    let major_spacing = globals.grid.y;
    let fade_start = globals.grid.z;
    let fade_end = globals.grid.w;

    let minor = grid_coverage(p, minor_spacing);
    let major = grid_coverage(p, major_spacing);

    // Both sides render-space: the eye is narrowed there too (uniforms.rs), and
    // a distance is offset-invariant anyway.
    let dist = length(globals.camera_pos.xyz - in.render_position);
    let fade = 1.0 - smoothstep(fade_start, fade_end, dist);
    // Minor lines drop out earlier to avoid moire when zoomed out.
    let minor_fade = 1.0 - smoothstep(fade_start * 0.15, fade_end * 0.45, dist);

    let minor_color = vec3<f32>(0.26, 0.28, 0.34);
    let major_color = vec3<f32>(0.42, 0.45, 0.54);

    var color = minor_color;
    var alpha = minor * 0.55 * minor_fade;

    if (major > 0.0) {
        color = major_color;
        alpha = max(alpha, major * 0.8);
    }

    // Highlight the world axes: X in red, Y in green (CAD convention).
    let deriv = max(fwidth(p), vec2<f32>(1e-8));
    let to_y_axis = 1.0 - min(abs(p.x) / deriv.x, 1.0);
    let to_x_axis = 1.0 - min(abs(p.y) / deriv.y, 1.0);

    if (to_x_axis > 0.0) {
        color = vec3<f32>(0.85, 0.28, 0.32);
        alpha = max(alpha, to_x_axis);
    }
    if (to_y_axis > 0.0) {
        color = vec3<f32>(0.38, 0.76, 0.38);
        alpha = max(alpha, to_y_axis);
    }

    let final_alpha = clamp(alpha * fade, 0.0, 1.0);
    if (final_alpha <= 0.001) {
        discard;
    }
    return vec4<f32>(color, final_alpha);
}
