// Procedural ground grid, painted onto a large quad that lies in its own XY
// plane at z = 0 — placed in the world by `object.model`, which since 5.3 is the
// active CPlane's frame (see below), so "ground" is the plane being drawn on.
//
// Lines are derived analytically from the quad's own coordinates and
// anti-aliased with screen-space derivatives, so they stay one pixel wide at any
// zoom instead of aliasing like line geometry would. Distance fade makes the
// finite quad read as an infinite ground plane.
//
// Spacing is metric: 1 m minor, 10 m major (supplied via uniforms).
//
// # The lines live on the PLANE, not in world XY (5.3)
//
// `object.model` places this quad, and since 5.3 it carries the active CPlane's
// frame as well as the render offset (renderer.rs, `write_ground_slot`). So the
// quad's *local* coordinates are metres on the plane the user is drawing on --
// which is what the grid must be measured in (AGENTS.md invariant 5 does not
// bend because the plane tilted). The vertex stage passes them through
// untouched as `plane_position`, and `fs_main` derives every line from that and
// nothing else.
//
// **The red and green lines are therefore the CPlane's X and Y axes, through
// the CPlane's origin** -- deliberately, and this is 5.3's one behaviour change
// on the world plane's own terms: there they still fall exactly on the world
// axes, because `CPlane::world()`'s transform is the identity. A CPlane is the
// frame the user draws in, so the axes worth drawing are its own; world axes
// under a tilted plane would be a pair of lines at whatever angle the plane cuts
// them, marking coordinates no drawing operation uses.
//
// # Why the render origin no longer enters this shader
//
// Everything the renderer submits is in *render* space -- model space minus the
// document origin offset, which is what keeps f32 near zero at site scale
// (invariant 3). Until 5.3 this shader was the one place that undid that: it
// took the interpolated render position and added `globals.render_origin` back
// to recover model x and y for the lines. That is exactly right while the quad's
// frame is the world plane, and wrong the moment it tilts -- world XY of a point
// on a tilted plane is a *projection*, whose spacing is not metres on the plane
// and whose degenerate case (a vertical plane) collapses to a line.
//
// Local coordinates are the same values on the world plane, arrived at without
// the round trip, and they interpolate in the range the quad spans (+-2 km)
// rather than at site coordinates. `render_position` survives for the distance
// fade alone, which is offset-invariant.
//
// `globals.render_origin` therefore stays declared and unread here. The struct
// must match `uniforms::Globals` field for field -- crate-wasm/tests/shaders.rs
// compares offsets and size -- and mesh.wgsl and overlay.wgsl declare the same
// block.
//
// The history is worth keeping: before `render_origin` existed at all, the lines
// followed the render origin. The 1 m minor lines survived (the origin snaps to
// 1024 m, an integer number of them) but the 10 m major lines slipped by 0.4 m
// and the "world axes" were drawn wherever the render origin happened to be.

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    // x = minor spacing, y = major spacing, z = fade start, w = fade end.
    grid: vec4<f32>,
    // xyz = the render origin's offset: model = render + render_origin.xyz.
    render_origin: vec4<f32>,
    // The live section cut (TOOL-204), declared unused for overlay.wgsl's
    // reason: one buffer serves every pipeline, and crate/tests/shaders.rs
    // compares each declaration against the Rust `Globals`, size included.
    // The grid is deliberately NOT clipped by it -- the grid is the reference
    // plane the section is read against, and a cut that erases its own
    // reference reads as a broken view, not a section.
    clip_plane: vec4<f32>,
    // The terrain contour display (TOOL-410), declared unused here for the
    // same one-buffer reason. mesh.wgsl consumes it; the grid rings nothing.
    contour: vec4<f32>,
    // Clip -> render space (TOOL-411), declared unused for the same reason:
    // the SSAO pass consumes it, and the grid is deliberately outside the AO
    // chain — blended reference geometry neither occludes nor receives.
    inv_view_proj: mat4x4<f32>,
    // The sun shadow frustum (TOOL-412), declared unused for the same reason:
    // mesh.wgsl receives with it, and the grid neither casts nor receives —
    // a shadowed reference plane reads as a rendering bug, the brief's words.
    light_view_proj: mat4x4<f32>,
};

struct ObjectData {
    model: mat4x4<f32>,
    color: vec4<f32>,
    // Per-object display flags (TOOL-410), unused here: the ground quad is
    // not terrain. Declared because this struct too is compared field for
    // field against the Rust `ObjectData` (crate/tests/shaders.rs).
    flags: vec4<f32>,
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
    // Render space -- for the camera distance fade only, which is a difference
    // of two positions and so offset-invariant. Not the lines: see the header.
    @location(0) render_position: vec3<f32>,
    // The quad's own coordinates: metres on the CPlane `object.model` places it
    // in, spanning the quad's half-extent about the plane origin. Every line and
    // both axes are derived from this, and from nothing else (5.3).
    @location(1) plane_position: vec2<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let render = object.model * vec4<f32>(in.position, 1.0);
    out.render_position = render.xyz;
    // Untransformed on purpose. `object.model` is what carries the plane's
    // frame and the render offset; the fragment stage wants the quad before
    // either, which is the plane's own parameter space.
    out.plane_position = in.position.xy;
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
    // Metres on the plane, interpolated across the quad and nothing else --
    // no offset to add back, no matrix to undo (5.3, see the header).
    let p = in.plane_position;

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

    // Slate greys tuned against the light sky gradient (TOOL-409): on the old
    // near-black clear "stronger" meant brighter, over a pale backdrop it
    // means DARKER, so the major line is now the darker of the two. Only the
    // palette moved; the analytic AA, the CPlane-frame derivation and the
    // axis colours below are untouched.
    let minor_color = vec3<f32>(0.42, 0.45, 0.52);
    let major_color = vec3<f32>(0.24, 0.27, 0.33);

    var color = minor_color;
    var alpha = minor * 0.55 * minor_fade;

    if (major > 0.0) {
        color = major_color;
        alpha = max(alpha, major * 0.8);
    }

    // Highlight the CPlane's axes: X in red, Y in green (CAD convention). On
    // the world plane these are the world axes, which is what they were before
    // the quad carried a frame; see the header for why they follow the plane.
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
