//! WebGPU renderer. Owns the surface, the depth and multisample targets, and
//! the mesh/grid pipelines.
//!
//! Notable choices:
//! * A real **depth buffer** — mandatory once more than one solid is on screen.
//! * **4x MSAA** with a resolve to the surface, since unantialiased edges look
//!   unacceptable in architectural views. Falls back to 1x if unsupported.
//! * Per-object uniforms via a **dynamic-offset** uniform buffer.
//!
//! # Everything this file submits is in *render* space (`GATE`)
//!
//! Render space is model space minus [`RenderOrigin::offset`], which is what
//! keeps f32 coordinates near zero at site scale (`AGENTS.md` invariant 3).
//! `kernel/tess.rs` applies the offset to vertices; this file applies it to the
//! **camera** and to **every placement**, and the two must use one value or the
//! whole model shifts by a constant — a defect every screenshot hides and every
//! pick reveals. So [`Renderer::render`] takes the origin as an argument rather
//! than deriving one: the frame's vertices were tessellated against a specific
//! origin ([`TessCache::origin`](aurora::kernel::tess::TessCache::origin)), and
//! that is the only value this frame may use.
//!
//! Two consequences worth stating, because neither is visible in a screenshot:
//!
//! * A [`Scene`] object's placement is a [`RenderPlacement`], which is the
//!   render-space claim above written into the type rather than into a comment
//!   (`2.1`). The objects `wasm_api/objects.rs` builds today are all
//!   tessellated solids carrying absolute coordinates, so their placements are
//!   [`RenderPlacement::IDENTITY`] and the subtraction has nothing to bite on
//!   yet; the ground quad below is the worked example of the non-identity case,
//!   and it is built through [`RenderPlacement::from_model`] so the sign of the
//!   offset is written down in one place.
//! * The grid in `grid.wgsl` derives its lines and its red/green axis highlight
//!   from the ground quad's **own** coordinates, which the vertex stage passes
//!   through untouched — so they are metres on whatever plane the quad is
//!   drawn in, and the offset never enters the arithmetic (`5.3`). Before the
//!   quad carried a frame the fragment stage reconstructed model coordinates as
//!   `render_position + Globals::render_origin` instead (`0.7a`), which is the
//!   same thing while the frame is the world plane and wrong the moment it
//!   tilts: it would read a *projection* of the plane onto world XY. Earlier
//!   still, before `render_origin` existed at all, the axes followed the render
//!   origin.
//!
//! # This file no longer composes the offset (`0.7a`)
//!
//! It hands [`Globals::new`] a **model**-space camera and the origin, and the
//! folding — `view_proj * translate(+offset)`, the render-space eye, the offset
//! the grid adds back — happens in `uniforms.rs`, which is pure. That is not
//! tidiness: this module is `#[cfg(target_arch = "wasm32")]`, so while the
//! composition lived here the only host test that could exist was a second copy
//! of the formula in `crate/tests/gate.rs`, checking itself. The gate now calls
//! the real one, and a mutated sign fails on the host.

use glam::{DAffine3, DMat4, DVec3};
use web_sys::HtmlCanvasElement;

use crate::scene::{vertex_attributes, vertex_layout, GpuMesh, RenderPlacement, Scene};
use aurora::camera::{aabb_intersects_frustum, OrbitCamera};
use aurora::geometry::objects::DrawableMesh;
use aurora::geometry::overlay::{FrameCache, OverlayKey, UniformKey};
use aurora::geometry::{primitives, OverlayLines};
use aurora::kernel::tess::RenderOrigin;
use aurora::uniforms::{
    align_to, Globals, ObjectData, ResourceBinding, ResourceKind, AO_MAP_BINDING,
    AO_PREPASS_DEPTH_BINDING, AO_PREPASS_NORMAL_BINDING, AO_RAW_BINDING, AO_SAMPLER_BINDING,
    BIND_GROUP_COUNT, GLOBALS_BLOCK, OBJECT_BLOCK, OVERLAY_VERTEX_LAYOUT, SHADOW_MAP_BINDING,
    SHADOW_MAP_SIZE, SHADOW_SAMPLER_BINDING,
};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const PREFERRED_SAMPLE_COUNT: u32 = 4;
/// The SSAO chain's target formats (`TOOL-411`). Normals at unorm8, encoded
/// `n * 0.5 + 0.5` — plenty of resolution to orient an occlusion hemisphere —
/// and occlusion as a single unorm8 factor in `[0, 1]`. Both formats are
/// core-WebGPU renderable and filterable, so no feature gate moves with them.
const AO_NORMAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const AO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// Half-extent of the ground plane the grid is drawn on, in metres.
const GROUND_HALF_EXTENT: f32 = 2_000.0;
/// Grid line spacing: 1 m minor, 10 m major.
const GRID_MINOR_M: f32 = 1.0;
const GRID_MAJOR_M: f32 = 10.0;
/// Terrain contour rings (`TOOL-410`): the default iso-line interval, in
/// metres (invariant 5), and how many rings apart the heavier index contours
/// sit. 1 m at every 5th matches `Document::contour_index`'s `(5, 1.0)`
/// default, so the always-on display and the `Contour` command's minted
/// curves agree out of the box — convention shared, state deliberately not:
/// the document setting drives minted geometry, this drives display, and
/// the brief keeps the two systems disjoint.
const CONTOUR_INTERVAL_M: f64 = 1.0;
const CONTOUR_INDEX_EVERY: f32 = 5.0;
/// How many objects the per-object uniform buffer can hold before it grows.
const INITIAL_OBJECT_CAPACITY: u64 = 256;
/// Uniform slot of the ground quad. Its placement is
/// `translate(-offset) * cplane`: the quad is a *model-local* mesh centred on
/// the model origin, so it is the one draw in the frame that carries the offset
/// in its transform — and since `5.3` it also carries the active CPlane's
/// local-to-model frame, which is how the grid follows the plane the user draws
/// on ([`Renderer::ground_frame`], [`Renderer::write_ground_slot`]).
const GROUND_SLOT: u64 = 0;
/// Uniform slot the overlay draws use — the identity, on its own slot rather
/// than borrowing the ground's.
///
/// Not a micro-optimisation avoided: once the ground stops being the identity,
/// sharing its slot would silently translate every overlay line by `-offset`,
/// which happens to be *right* for a producer that pushes model-space points and
/// wrong for one that pushes render-space points. `OverlayLines` documents the
/// offset as subtracted on the way in (`geometry/mod.rs`), so render space is the
/// convention and the identity is what it needs.
const OVERLAY_SLOT: u64 = 1;
/// Scene objects start here; the two slots above are reserved.
///
/// # A slot is a position in [`Scene::draw_order`], never a handle (`2.1`)
///
/// Objects live in a generational arena, so their handles are sparse — after one
/// removal the ids have holes in them. A dynamic offset derived from a handle
/// would leave the same holes in the uniform buffer, which reads correct and
/// silently reserves capacity for every id the scene has ever issued. So the
/// slot is the object's *ordinal* in `Scene::draw_order`, and that one walk
/// feeds both the uniform write and the draw call: an object filtered out of one
/// and not the other would misalign every offset after it.
///
/// # The ordinal is the FULL walk's, culling aside (`TOOL-466`)
///
/// The culling filter (`TOOL-148`) removes objects from the *draw* list, never
/// from the numbering: a culled object keeps its slot, and the uniform write
/// skips it exactly as the draw does. Numbering by the culled list instead
/// re-slots every survivor after the first gap while the cache key
/// (`PERF-1`) still matches — the camera is no input to it — so the frame
/// draws each survivor with its predecessor's placement, colour and terrain
/// flag left in the slot it moved into. Capacity is already sized by
/// `object_count`, the full walk's length, so holding a culled object's slot
/// costs nothing.
const FIRST_OBJECT_SLOT: u64 = 2;
/// How many overlay line vertices fit before the buffer grows. Two per segment;
/// the wireframe of a 12-edge box is 48, so this covers a modest scene without
/// a single reallocation.
const INITIAL_OVERLAY_CAPACITY: u64 = 4_096;
/// Bytes per overlay vertex — the stride the overlay pipelines bind, taken from
/// the layout table rather than from `size_of` a second time (`TOOL-24`).
const LINE_VERTEX_SIZE: u64 = OVERLAY_VERTEX_LAYOUT.stride;
/// What the main pass clears to (TOOL-409). Covered every frame by
/// `background.wgsl`'s fullscreen gradient triangle, so it is visible only if
/// that draw were ever skipped; it matches the gradient's `SKY_ZENITH`
/// constant so even that frame stays in palette instead of flashing the old
/// dark void this row retired.
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.31,
    g: 0.40,
    b: 0.54,
    a: 1.0,
};

/// What one half of the overlay was last **copied into the buffer** from
/// (`PERF-4`): the key its producers composed it under, and the vertex offset it
/// was written at.
///
/// The offset is half of the key because the two halves share one buffer. The
/// camera-dependent half is written after the camera-free one, so a document
/// edit that changes how many wireframe vertices there are *moves* the
/// camera-dependent half without changing a single one of its lines — and
/// unchanged lines at a new offset are still a copy that is owed. Keying the
/// upload on `(key, base)` is what makes that case impossible to forget; keying
/// it on the key alone would leave the gumball drawn from whatever the previous
/// tenant of those vertices was.
#[derive(Clone, Copy, PartialEq, Eq)]
struct OverlaySpan {
    key: OverlayKey,
    base: u64,
}

/// What the per-object uniform block was last written from: the pure key
/// (`PERF-1`) and the ground quad's frame (`5.3`).
///
/// [`UniformKey`] covers the scene's objects and the render origin, which is
/// every input the *object* slots have. The ground slot has one more — the
/// active CPlane — and a CPlane change moves nothing else: the same objects at
/// the same origin, so the pure key holds still while the grid must move. A
/// wrapper here rather than a field there because the frame is render state
/// this file owns, and because the comparison is all the pure side would be
/// asked for.
///
/// The whole block is rewritten when the frame moves, not just slot 0. A
/// `CPlane` command is a user action, not a per-frame event, so the cost is one
/// write per object on the frame the plane changes; splitting the gate in two
/// would buy that back and put a second cache on the idle path to keep correct.
#[derive(Clone, Copy, PartialEq)]
struct ObjectSlotKey {
    /// Objects and render origin — everything `PERF-1` keyed on.
    uniforms: UniformKey,
    /// The ground quad's local-to-model frame, compared exactly. This is a
    /// change detector, not geometry: a frame that differs in the last bit is a
    /// frame worth re-uploading.
    ground_frame: DAffine3,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,

    sample_count: u32,
    depth_view: wgpu::TextureView,
    /// `None` when MSAA is unavailable and we render straight to the surface.
    msaa_view: Option<wgpu::TextureView>,

    /// The sky-gradient backdrop (TOOL-409): a fullscreen triangle drawn
    /// first, over an EMPTY pipeline layout — it binds no uniform block and no
    /// vertex buffer, so `create_pipeline` does not build it (that helper's
    /// contract is exactly a shared-shape layout plus one vertex buffer).
    background_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    /// The SSAO chain (`TOOL-411`), in pass order. The prepass re-draws the
    /// culled walk at 1x into depth+normal targets (the main pass is
    /// multisampled straight to a resolve, so an AO pass has no 1x inputs
    /// without it); the SSAO pass estimates occlusion from that pair; the
    /// blur smooths it into the map `mesh.wgsl` composites. All three run at
    /// 1x — per-sample AO is explicitly not wanted (the brief's accepted
    /// quality trade), and the main pass stays exactly as multisampled as it
    /// was.
    prepass_pipeline: wgpu::RenderPipeline,
    ssao_pipeline: wgpu::RenderPipeline,
    ao_blur_pipeline: wgpu::RenderPipeline,
    /// The sun shadow pass (`TOOL-412`): the opaque walk drawn from the
    /// sun's fitted orthographic frame, depth-only (no colour target) into
    /// [`Renderer::shadow_map_view`]. Runs after the AO chain and before the
    /// main pass, over the same `drawn` list — the one-list construction
    /// every depth-class pass shares, so nothing the camera sees casts a
    /// shadow from a different lod of itself.
    shadow_pipeline: wgpu::RenderPipeline,
    /// The map itself: fixed [`SHADOW_MAP_SIZE`]², 1x (the brief: MSAA of
    /// the main pass untouched; the shadow map is its own depth target),
    /// cleared to far every frame so the unfitted-identity state reads lit.
    /// Fixed size, so it lives beside the pipelines rather than in
    /// [`AoResources`], which `resize` rebuilds.
    shadow_map_view: wgpu::TextureView,
    /// Group 3's bind group: the map plus the comparison sampler, at the
    /// slots `uniforms::SHADOW_*_BINDING` declare. The layout that produced
    /// it and the sampler it holds reach the pipeline layout and the bind
    /// group in `new` and are never rebuilt — the bind group keeps both
    /// alive, so only it is state.
    shadow_bind_group: wgpu::BindGroup,
    /// The blur's bilinear sampler. Size-independent, so it lives beside the
    /// pipelines rather than in [`AoResources`], which `resize` rebuilds.
    ao_sampler: wgpu::Sampler,
    /// The AO bind group layouts, kept because `resize` must rebuild the
    /// bind groups in [`AoResources`] around fresh size-dependent views.
    ssao_inputs_layout: wgpu::BindGroupLayout,
    blur_inputs_layout: wgpu::BindGroupLayout,
    mesh_ao_layout: wgpu::BindGroupLayout,
    /// The size-dependent half of the chain; see [`AoResources`] and
    /// [`create_ao_resources`], the helper `TOOL-412` reuses.
    ao: AoResources,
    /// Overlay lines occluded by solids: wireframe, selection outlines.
    overlay_pipeline: wgpu::RenderPipeline,
    /// Overlay lines drawn through solids: gumball handles, snap markers.
    overlay_on_top_pipeline: wgpu::RenderPipeline,

    globals_buffer: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,

    object_buffer: wgpu::Buffer,
    object_bind_group: wgpu::BindGroup,
    object_bind_group_layout: wgpu::BindGroupLayout,
    object_stride: u64,
    object_capacity: u64,

    /// One persistent, growable vertex buffer for every overlay line in the
    /// frame — never a buffer per frame, which would allocate 60 times a second
    /// and leave the driver to reclaim them.
    ///
    /// **Two halves share it, in the order [`Renderer::render`] uploads them**
    /// (`PERF-4`): the camera-free half first, from vertex 0, and the
    /// camera-dependent half straight after it. See
    /// [`Renderer::overlay_model`].
    overlay_buffer: wgpu::Buffer,
    /// Capacity of `overlay_buffer`, in vertices — both halves together.
    overlay_capacity: u64,

    /// Overlay lines that **no camera field is an input to** (`PERF-4`): the
    /// wireframe, the selection outline and the document's drawn curves.
    ///
    /// Callers `clear()` and refill this when its own key moves; `render`
    /// uploads whatever it finds. Public because the producers live outside the
    /// renderer.
    ///
    /// **Which half a producer writes into is decided by
    /// `wasm_api/draw.rs#rebuild_overlay`, and it is the same split as the two
    /// keys below.** A producer in this half that started reading the camera
    /// would freeze on screen while the camera moved — that is what the split
    /// costs, and why the assignment is stated at both ends.
    pub overlay_model: OverlayLines,
    /// Overlay lines that **are** a function of the camera (`PERF-4`): the snap
    /// marker and the rubber band, and the gumball — both sized or oriented in
    /// screen pixels, so an orbit redraws them and nothing else.
    ///
    /// Small and bounded by construction (one marker, one widget), which is
    /// what makes rebuilding it every camera frame cheap enough to be the
    /// default.
    pub overlay_session: OverlayLines,

    /// What the lines now in [`Renderer::overlay_model`] were produced from,
    /// written by the producers' caller (`PERF-1`). Public for the same reason
    /// the lines are: composition lives at the boundary, and this is the
    /// composition's record of its own last frame.
    pub overlay_model_built: FrameCache<OverlayKey>,
    /// The same record for [`Renderer::overlay_session`] (`PERF-4`). Two
    /// records rather than one because the two halves are rebuilt
    /// independently, which is the whole of what this row buys.
    pub overlay_session_built: FrameCache<OverlayKey>,
    /// What was last copied into `overlay_buffer` for the camera-free half. A
    /// second cache over the same key rather than a flag beside the first,
    /// because the two costs are independent: a rebuild that produced identical
    /// lines still has to be uploaded if a capacity growth threw the buffer
    /// away, and an unchanged overlay must not be copied again just because a
    /// frame ran.
    overlay_model_uploaded: FrameCache<OverlaySpan>,
    /// The same, for the camera-dependent half.
    overlay_session_uploaded: FrameCache<OverlaySpan>,
    /// What the per-object uniform slots were last written from (`PERF-1`,
    /// widened by `5.3`). Every value in them is derived from the scene's
    /// objects, the render origin and the ground frame, so when none of the
    /// three moved the whole write loop is skippable.
    object_uniforms: FrameCache<ObjectSlotKey>,

    /// The active CPlane's **local-to-model** transform: the frame the ground
    /// quad — and so the grid painted on it — is drawn in (`5.3`).
    ///
    /// Public and written from outside for the same reason the overlay lines
    /// are: the session's plane is `wasm_api/draw.rs`'s to read, and this file
    /// must not reach into a `Session` to find one.
    /// [`CPlane::to_world_transform`](aurora::cplane::CPlane::to_world_transform)
    /// is the supplier; `DAffine3::IDENTITY` is the world plane, which is what a
    /// renderer nobody has told anything draws.
    ///
    /// **Model space, not render space.** It is composed with the render
    /// origin at the write ([`Renderer::write_ground_slot`]) rather than
    /// carrying the offset itself, so invariant 3 stays the business of one
    /// constructor.
    pub ground_frame: DAffine3,

    /// Whether terrain draws its always-on contour rings (`TOOL-410`).
    /// Default **on**: the row exists because a user who never types
    /// `Contour` saw no ring, ever.
    ///
    /// Public and written from outside for `active_clip`'s reason: the
    /// setting is the session's (`wasm_api/view.rs` owns the setter, the
    /// TOOL-413 toolbox wires the control), and this file must not reach
    /// into a session to find it. Read every frame and folded into
    /// `Globals` — which is rewritten every frame regardless — so a toggle
    /// costs nothing and needs no cache key; the per-object terrain *flag*
    /// rides the object slots, whose own key already covers it (a mesh
    /// swap bumps `object_revision`).
    pub contours_on: bool,

    /// The contour interval, in **metres** (invariant 5), f64 because it is
    /// session state arriving from an f64 boundary (D30) — narrowed once per
    /// frame beside the grid fade radii, where shader parameters narrow.
    /// Only read when [`Renderer::contours_on`]; the off state uploads 0.
    pub contour_interval: f64,

    /// The live section cut (`TOOL-204`): a model-space point on the plane and
    /// the unit normal pointing toward the **kept** side, or `None` when no
    /// section is active.
    ///
    /// Public and written from outside for `ground_frame`'s reason, one domain
    /// over: which stored section is live is `wasm_api/section_view.rs`'s
    /// reading of the document, and this file must not reach into a
    /// [`Document`](aurora::model::Document) to find one. The folding into
    /// render space happens in [`Globals::new`], so invariant 3 stays the
    /// business of one constructor — exactly the render-origin rule this
    /// file's header states for the camera.
    ///
    /// Read every frame by [`Renderer::render`], which is why it is a plain
    /// value rather than a key: the `Globals` block is rewritten every frame
    /// regardless, so a change here costs nothing extra and needs no cache.
    pub active_clip: Option<(DVec3, DVec3)>,

    /// Ground quad carrying the procedural grid.
    ground: GpuMesh,

    /// GPU-side counters for the frame being drawn: draw calls and
    /// `queue.write_buffer` bytes issued by this renderer.
    ///
    /// **Per-frame, reset at the top of every `render` call and read by
    /// `wasm_api` only once that call has returned.** A counter that
    /// accumulates forever would force the caller to remember a read offset;
    /// per-frame keeps the question "what did this frame cost" answerable from
    /// the loop that drew it (`TOOL-134`).
    pub frame_draw_calls: u64,
    /// `queue.write_buffer` bytes this frame — uniform slots and overlay
    /// halves. Mesh uploads happen on document change, not per frame, and are
    /// counted by `wasm_api`'s own sync instrumentation instead (`TOOL-134`).
    pub frame_upload_bytes: u64,
    /// Scene objects this frame's cull skipped (`TOOL-148`): the measure of
    /// what frustum culling saves, read through the same probe as the two
    /// above. Per-frame for their reason — "what did this camera position
    /// cost" is only answerable against this camera position.
    pub frame_objects_culled: u64,
}

impl Renderer {
    pub async fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("request_adapter failed: {e}"))?;

        // Use the full WebGPU default limits rather than the WebGL2 downlevel
        // set: the latter zeroes every compute and storage-buffer limit, which
        // would rule out GPU compute entirely.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("aurora-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::default(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let sample_count = if adapter
            .get_texture_format_features(format)
            .flags
            .sample_count_supported(PREFERRED_SAMPLE_COUNT)
        {
            PREFERRED_SAMPLE_COUNT
        } else {
            log::warn!("aurora: {PREFERRED_SAMPLE_COUNT}x MSAA unsupported, falling back to 1x");
            1
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Srgb,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, width, height, sample_count);
        let msaa_view = create_msaa_view(&device, format, width, height, sample_count);

        // --- `GLOBALS_BLOCK`: per-frame globals ---
        //
        // Every group and binding index below comes from the table in
        // `uniforms.rs`, which is what `crate/tests/shaders.rs` compares the
        // three shaders against (`TOOL-24`). A literal written here instead
        // would put the index in a `wasm32`-gated file, where no host test can
        // read it -- which is how a `@group` mismatch reached a blank canvas
        // through four green `done` legs.
        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aurora-globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurora-globals-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: GLOBALS_BLOCK.slot.binding,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aurora-globals-bind-group"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: GLOBALS_BLOCK.slot.binding,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        // --- `OBJECT_BLOCK`: per-object, addressed by dynamic offset ---
        let object_stride = align_to(
            std::mem::size_of::<ObjectData>() as u64,
            device.limits().min_uniform_buffer_offset_alignment as u64,
        );

        let object_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("aurora-object-layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: OBJECT_BLOCK.slot.binding,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<ObjectData>() as u64
                        ),
                    },
                    count: None,
                }],
            });

        let (object_buffer, object_bind_group) = create_object_buffer(
            &device,
            &object_bind_group_layout,
            object_stride,
            INITIAL_OBJECT_CAPACITY,
        );

        // --- The AO chain's bind group layouts (`TOOL-411`) ---
        //
        // Entries come from `uniforms::RESOURCE_BINDINGS`'s constants, the
        // same table `crate-wasm/tests/shaders.rs` holds the shaders to —
        // the group/binding literal never appears here, exactly as the
        // uniform blocks' never do.
        let ssao_inputs_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("aurora-ssao-inputs-layout"),
                entries: &[
                    resource_layout_entry(&AO_PREPASS_DEPTH_BINDING),
                    resource_layout_entry(&AO_PREPASS_NORMAL_BINDING),
                ],
            });
        let blur_inputs_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("aurora-ao-blur-inputs-layout"),
                entries: &[
                    resource_layout_entry(&AO_RAW_BINDING),
                    resource_layout_entry(&AO_SAMPLER_BINDING),
                ],
            });
        let mesh_ao_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurora-mesh-ao-layout"),
            entries: &[resource_layout_entry(&AO_MAP_BINDING)],
        });

        // --- The shadow map and its bind group (`TOOL-412`) ---
        //
        // Fixed-size state: unlike the AO chain the map does not track the
        // surface (it is the sun's view, not the camera's), so it is built
        // once here and `resize` never touches it.
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aurora-shadow-layout"),
            entries: &[
                resource_layout_entry(&SHADOW_MAP_BINDING),
                resource_layout_entry(&SHADOW_SAMPLER_BINDING),
            ],
        });
        let shadow_map_view = create_shadow_map_view(&device);
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aurora-shadow-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // The comparison the hardware runs per tap: `textureSampleCompare`
            // returns the lit fraction of the 2x2 footprint — the first PCF
            // tap free. `LessEqual` rather than `Less`: a surface exactly at
            // the stored depth (a coplanar re-read after the bias) is lit,
            // which is what keeps the bias's own landing zone clean.
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aurora-shadow-bind-group"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: SHADOW_MAP_BINDING.slot.binding,
                    resource: wgpu::BindingResource::TextureView(&shadow_map_view),
                },
                wgpu::BindGroupEntry {
                    binding: SHADOW_SAMPLER_BINDING.slot.binding,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        // --- Pipelines ---
        let mesh_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-mesh-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/mesh.wgsl").into()),
        });
        let grid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-grid-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/grid.wgsl").into()),
        });
        let overlay_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-overlay-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/overlay.wgsl").into()),
        });

        // The pipeline layout's list is **positional**: index n is `@group(n)`.
        // Filled by index from the table rather than written in order, so the
        // group number a shader declares is the one its layout lands on -- a
        // reordered literal pair here is exactly the swap the gate now refuses,
        // and it would have compiled.
        let mut bind_group_layouts: [Option<&wgpu::BindGroupLayout>; BIND_GROUP_COUNT] =
            [None; BIND_GROUP_COUNT];
        bind_group_layouts[GLOBALS_BLOCK.slot.group as usize] = Some(&globals_layout);
        bind_group_layouts[OBJECT_BLOCK.slot.group as usize] = Some(&object_bind_group_layout);
        // The AO map rides the shared layout at its own group (`TOOL-411`):
        // mesh.wgsl reads it, grid/overlay simply never declare the group —
        // which is what keeps AO off the grid and the UI by construction.
        bind_group_layouts[AO_MAP_BINDING.slot.group as usize] = Some(&mesh_ao_layout);
        // The shadow map at its own group for the AO map's reason
        // (`TOOL-412`): only mesh.wgsl declares group 3, which is what keeps
        // shadows off the grid and the UI by the same construction.
        bind_group_layouts[SHADOW_MAP_BINDING.slot.group as usize] = Some(&shadow_layout);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurora-pipeline-layout"),
            bind_group_layouts: &bind_group_layouts,
            immediate_size: 0,
        });

        // The prepass binds only the two uniform groups: no AO map exists
        // yet when it runs, and a two-entry layout spares its pass a
        // pointless third bind (`TOOL-411`).
        let prepass_group_layouts: [Option<&wgpu::BindGroupLayout>; 2] =
            [Some(&globals_layout), Some(&object_bind_group_layout)];
        let prepass_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("aurora-ao-prepass-layout"),
                bind_group_layouts: &prepass_group_layouts,
                immediate_size: 0,
            });
        // SSAO reads globals (the matrices) plus the prepass pair at group 1;
        // the blur reads only its own inputs at group 0. Group indices are
        // the table's — see the `uniforms::AO_*_BINDING` docs for why the
        // slots sit beside the uniform blocks' rather than over them.
        let ssao_group_layouts: [Option<&wgpu::BindGroupLayout>; 2] =
            [Some(&globals_layout), Some(&ssao_inputs_layout)];
        let ssao_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aurora-ssao-layout"),
            bind_group_layouts: &ssao_group_layouts,
            immediate_size: 0,
        });
        let blur_group_layouts: [Option<&wgpu::BindGroupLayout>; 1] = [Some(&blur_inputs_layout)];
        let ao_blur_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("aurora-ao-blur-layout"),
                bind_group_layouts: &blur_group_layouts,
                immediate_size: 0,
            });

        let mesh_pipeline = create_pipeline(
            &device,
            "aurora-mesh-pipeline",
            &pipeline_layout,
            &mesh_shader,
            format,
            sample_count,
            // Opaque: write depth, cull backfaces.
            PipelineOptions {
                vertex_layout: vertex_layout(),
                topology: wgpu::PrimitiveTopology::TriangleList,
                blend: Some(wgpu::BlendState::REPLACE),
                depth_write: true,
                depth_compare: wgpu::CompareFunction::Less,
                cull_back: true,
            },
        );

        let grid_pipeline = create_pipeline(
            &device,
            "aurora-grid-pipeline",
            &pipeline_layout,
            &grid_shader,
            format,
            sample_count,
            // Blended overlay: depth-tested so solids occlude it, but it must
            // not write depth. Double-sided so it is visible from below.
            PipelineOptions {
                vertex_layout: vertex_layout(),
                topology: wgpu::PrimitiveTopology::TriangleList,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                depth_write: false,
                depth_compare: wgpu::CompareFunction::Less,
                cull_back: false,
            },
        );

        // Two overlay pipelines differing only in the depth comparison. Both
        // are `LineList` over the same vertex buffer, so a frame costs two draw
        // calls regardless of how many overlays contributed to it.
        let overlay_options = |depth_compare| PipelineOptions {
            vertex_layout: overlay_vertex_layout(),
            topology: wgpu::PrimitiveTopology::LineList,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            // Overlay lines never occlude anything, including each other.
            depth_write: false,
            depth_compare,
            // Lines have no back face.
            cull_back: false,
        };

        let overlay_pipeline = create_pipeline(
            &device,
            "aurora-overlay-pipeline",
            &pipeline_layout,
            &overlay_shader,
            format,
            sample_count,
            // `LessEqual`, not `Less`: a wireframe edge is coplanar with the
            // faces that produced it, so `Less` drops it to z-fighting. The
            // usual fix, a depth bias, is not available -- WebGPU forbids a
            // non-zero bias on line and point topologies.
            overlay_options(wgpu::CompareFunction::LessEqual),
        );

        let overlay_on_top_pipeline = create_pipeline(
            &device,
            "aurora-overlay-on-top-pipeline",
            &pipeline_layout,
            &overlay_shader,
            format,
            sample_count,
            overlay_options(wgpu::CompareFunction::Always),
        );

        let background_pipeline =
            create_background_pipeline(&device, format, sample_count, DEPTH_FORMAT);

        // --- The SSAO chain's pipelines (`TOOL-411`) ---
        let prepass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-ao-prepass-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ssao_prepass.wgsl").into()),
        });
        let prepass_pipeline = create_pipeline(
            &device,
            "aurora-ao-prepass-pipeline",
            &prepass_pipeline_layout,
            &prepass_shader,
            AO_NORMAL_FORMAT,
            // 1x by design: these targets are what the AO estimate reads,
            // and per-sample AO is explicitly out of scope.
            1,
            // The mesh pipeline's geometry premises exactly — same vertex
            // buffer, same cull, same depth test — writing normals instead
            // of light.
            PipelineOptions {
                vertex_layout: vertex_layout(),
                topology: wgpu::PrimitiveTopology::TriangleList,
                blend: Some(wgpu::BlendState::REPLACE),
                depth_write: true,
                depth_compare: wgpu::CompareFunction::Less,
                cull_back: true,
            },
        );
        let ssao_pipeline = create_fullscreen_pipeline(
            &device,
            "aurora-ssao-pipeline",
            &ssao_pipeline_layout,
            include_str!("shaders/ssao.wgsl"),
            AO_FORMAT,
        );
        let ao_blur_pipeline = create_fullscreen_pipeline(
            &device,
            "aurora-ao-blur-pipeline",
            &ao_blur_pipeline_layout,
            include_str!("shaders/ssao_blur.wgsl"),
            AO_FORMAT,
        );
        // The shadow depth pass (`TOOL-412`): the mesh pipeline's geometry
        // premises exactly — same vertex buffer, same cull, same depth test
        // — writing depth alone. It binds only the two uniform groups: no
        // post-effect map exists when it runs, the prepass's own argument
        // for a two-entry layout.
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aurora-shadow-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/shadow.wgsl").into()),
        });
        let shadow_group_layouts: [Option<&wgpu::BindGroupLayout>; 2] =
            [Some(&globals_layout), Some(&object_bind_group_layout)];
        let shadow_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("aurora-shadow-layout-pipeline"),
                bind_group_layouts: &shadow_group_layouts,
                immediate_size: 0,
            });
        let shadow_pipeline =
            create_shadow_pipeline(&device, &shadow_pipeline_layout, &shadow_shader);
        let ao_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aurora-ao-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let ao = create_ao_resources(
            &device,
            width,
            height,
            &ssao_inputs_layout,
            &blur_inputs_layout,
            &mesh_ao_layout,
            &ao_sampler,
        );

        let overlay_buffer = create_overlay_buffer(&device, INITIAL_OVERLAY_CAPACITY);

        let ground = GpuMesh::upload(
            &device,
            "aurora-ground",
            &primitives::ground_quad(GROUND_HALF_EXTENT),
        );

        Ok(Self {
            surface,
            device,
            queue,
            config,
            sample_count,
            depth_view,
            msaa_view,
            background_pipeline,
            mesh_pipeline,
            grid_pipeline,
            prepass_pipeline,
            ssao_pipeline,
            ao_blur_pipeline,
            shadow_pipeline,
            shadow_map_view,
            shadow_bind_group,
            ao_sampler,
            ssao_inputs_layout,
            blur_inputs_layout,
            mesh_ao_layout,
            ao,
            overlay_pipeline,
            overlay_on_top_pipeline,
            globals_buffer,
            globals_bind_group,
            object_buffer,
            object_bind_group,
            object_bind_group_layout,
            object_stride,
            object_capacity: INITIAL_OBJECT_CAPACITY,
            overlay_buffer,
            overlay_capacity: INITIAL_OVERLAY_CAPACITY,
            overlay_model: OverlayLines::new(),
            overlay_session: OverlayLines::new(),
            overlay_model_built: FrameCache::new(),
            overlay_session_built: FrameCache::new(),
            overlay_model_uploaded: FrameCache::new(),
            overlay_session_uploaded: FrameCache::new(),
            object_uniforms: FrameCache::new(),
            // The world plane until something sets one; see `ground_frame`.
            ground_frame: DAffine3::IDENTITY,
            // Rings on at 1 m until the session says otherwise (TOOL-410).
            contours_on: true,
            contour_interval: CONTOUR_INTERVAL_M,
            // No cut until the document says otherwise; see `active_clip`.
            active_clip: None,
            ground,
            frame_draw_calls: 0,
            frame_upload_bytes: 0,
            frame_objects_culled: 0,
        })
    }

    /// Viewport width / height. f64 to match the camera: every consumer feeds it
    /// straight into projection math.
    pub fn aspect(&self) -> f64 {
        self.config.width as f64 / self.config.height.max(1) as f64
    }

    /// Reconfigure the surface and rebuild size-dependent attachments. Without
    /// this the surface config goes stale after any canvas resize and the view
    /// never recovers.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.config.width && height == self.config.height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, width, height, self.sample_count);
        self.msaa_view = create_msaa_view(
            &self.device,
            self.config.format,
            width,
            height,
            self.sample_count,
        );
        // The AO chain's targets track the surface (`TOOL-411`): AO is
        // per-pixel of the frame, so a stale size would smear or crop it.
        self.ao = create_ao_resources(
            &self.device,
            width,
            height,
            &self.ssao_inputs_layout,
            &self.blur_inputs_layout,
            &self.mesh_ao_layout,
            &self.ao_sampler,
        );
    }

    /// Grow the per-object uniform buffer when the scene outgrows it.
    fn ensure_object_capacity(&mut self, needed: u64) {
        if needed <= self.object_capacity {
            return;
        }
        let capacity = needed.next_power_of_two();
        let (buffer, bind_group) = create_object_buffer(
            &self.device,
            &self.object_bind_group_layout,
            self.object_stride,
            capacity,
        );
        self.object_buffer = buffer;
        self.object_bind_group = bind_group;
        self.object_capacity = capacity;
        // The old buffer's contents did not move into the new one: what the
        // slots hold is now nothing, whatever the scene's stamp still says
        // (`PERF-1`).
        self.object_uniforms.invalidate();
    }

    /// Grow the overlay vertex buffer when a frame outgrows it. Capacity only
    /// ever rises, so a scene that peaks once stops reallocating afterwards.
    fn ensure_overlay_capacity(&mut self, needed: u64) {
        if needed <= self.overlay_capacity {
            return;
        }
        let capacity = needed.next_power_of_two();
        self.overlay_buffer = create_overlay_buffer(&self.device, capacity);
        self.overlay_capacity = capacity;
        // A fresh buffer holds no lines; see `ensure_object_capacity`. Both
        // halves live in it, so both records are void — the growth is the one
        // event neither key can see.
        self.overlay_model_uploaded.invalidate();
        self.overlay_session_uploaded.invalidate();
    }

    /// Copy one half of the overlay into `buffer` at `base`, unless exactly
    /// those lines are already there at exactly that offset (`PERF-1`,
    /// `PERF-4`).
    ///
    /// The two depth classes go in back to back, so the caller can draw each as
    /// one contiguous range. `built` is the producers' own record of what they
    /// last composed; `None` means nothing has claimed a key for these lines,
    /// and an unkeyed half is uploaded every frame rather than trusted.
    ///
    /// A free function over the four fields it needs, rather than a method:
    /// `render` holds `&mut self` and the caches, the queue and the lines are
    /// disjoint fields of it.
    fn upload_overlay_half(
        queue: &wgpu::Queue,
        buffer: &wgpu::Buffer,
        lines: &OverlayLines,
        base: u64,
        built: &FrameCache<OverlayKey>,
        uploaded: &mut FrameCache<OverlaySpan>,
        upload_bytes: &mut u64,
    ) {
        let span = built.current().map(|key| OverlaySpan { key, base });
        if let Some(span) = span {
            if !uploaded.needs_work(&span) {
                // The buffer is persistent: these vertices are still the ones
                // this key produced, at this offset.
                return;
            }
        }
        let tested = lines.depth_tested();
        if !tested.is_empty() {
            let bytes = bytemuck::cast_slice(tested);
            *upload_bytes += bytes.len() as u64;
            queue.write_buffer(buffer, base * LINE_VERTEX_SIZE, bytes);
        }
        let on_top = lines.on_top();
        if !on_top.is_empty() {
            let bytes = bytemuck::cast_slice(on_top);
            *upload_bytes += bytes.len() as u64;
            queue.write_buffer(
                buffer,
                (base + tested.len() as u64) * LINE_VERTEX_SIZE,
                bytes,
            );
        }
        match span {
            Some(span) => uploaded.done(span),
            None => uploaded.invalidate(),
        }
    }

    /// Write the ground quad's uniform slot: the quad drawn in `frame`, placed
    /// against `origin` (`5.3`).
    ///
    /// The composition is `translate(-offset) * frame`, and the order is the
    /// whole content of this method:
    ///
    /// * `frame` is **model**-space local-to-world — the CPlane's own
    ///   transform, straight from
    ///   [`CPlane::to_world_transform`](aurora::cplane::CPlane::to_world_transform)
    ///   — so it takes the quad's local metres to model coordinates;
    /// * [`RenderPlacement::from_model`] then subtracts the render origin,
    ///   which is where invariant 3 lives. The CPlane **composes** with the
    ///   offset and never replaces it: putting the frame on the other side, or
    ///   dropping the offset because a frame arrived, is a precision bug that
    ///   only shows at site scale and looks fine at a zero origin.
    ///
    /// All of it is f64 (invariant 2). The single narrowing is
    /// [`ObjectData::new`]'s, one line down, exactly as it was before a frame
    /// existed.
    fn write_ground_slot(&mut self, origin: RenderOrigin, frame: DAffine3) {
        let ground_placement = RenderPlacement::from_model(origin, DMat4::from(frame));
        self.frame_upload_bytes += std::mem::size_of::<ObjectData>() as u64;
        self.queue.write_buffer(
            &self.object_buffer,
            GROUND_SLOT * self.object_stride,
            bytemuck::bytes_of(&ObjectData::new(ground_placement.matrix(), [1.0; 4])),
        );
    }

    /// Draw one frame, with `origin` the render origin its vertex data was
    /// tessellated against.
    ///
    /// Passing an origin that disagrees with the meshes' is the one mistake this
    /// signature exists to make hard: the model still draws, shifted by the
    /// difference, and nothing reports it.
    pub fn render(
        &mut self,
        scene: &Scene,
        camera: &OrbitCamera,
        origin: RenderOrigin,
    ) -> Result<(), RenderError> {
        let aspect = self.aspect();

        // Two reserved slots (ground, overlay) plus one per scene object. An
        // upper bound, not the exact count: `draw_order` may yield fewer than
        // `object_count` objects, and reserving for the maximum keeps the buffer
        // from resizing when a hidden or mid-rebuild object comes back.
        let object_count = scene.object_count() as u64 + FIRST_OBJECT_SLOT;
        self.ensure_object_capacity(object_count);

        // Fresh frame: the counters answer "what did THIS frame cost" from the
        // loop that drew it (`TOOL-134`). An early return below (transient
        // surface state) leaves them at zero, which is the honest answer for a
        // frame that drew nothing.
        self.frame_draw_calls = 0;
        self.frame_upload_bytes = 0;
        self.frame_objects_culled = 0;

        // The culling matrix (`TOOL-148`): render space -> clip, the same
        // composition `Globals::new` uploads, so the CPU test below and the
        // GPU's own clipper agree by construction rather than by two foldings
        // of the offset happening to match.
        let cull_vp = camera.render_view_projection(aspect, origin);

        // **One walk, one cull, one drawn set.** The uniform write and the
        // draw call both consume `drawn` below — so the slot is the stable
        // `draw_order` ordinal each entry carries, and a culled object keeps
        // its slot while its draw is skipped. The two loops agreeing by both
        // reading the same list is the same construction `draw_order`'s doc
        // demands, one filter later: two loops each re-running the filter
        // would have to agree on it, which is precisely the divergence the
        // single walk exists to prevent.
        //
        // The test is each object's **render-space** AABB: the mesh's local
        // bounds pushed through its placement and re-enclosed, exactly as
        // `ObjectStore::bounds` does for framing. The ground quad and the
        // overlays are exempt by position, not by a special case — they are
        // not in this walk at all: the grid must survive every camera (it is
        // the reference the scene sits on, and its quad is 4 km wide, so a
        // test would nearly always pass it anyway), and the overlay is
        // screen-space by definition. A culled object keeps its buffers and
        // still picks: `Scene::raycast` walks `draw_order` itself and never
        // reads this list, which is the decoupling the brief requires —
        // feeding the cull back into `draw_order` would unpick off-screen
        // geometry, and that edit belongs to a reviewer, not to this row.
        //
        // One entry per drawn object: the mesh to draw, its stable
        // `draw_order` ordinal (its uniform slot — see `FIRST_OBJECT_SLOT`),
        // and the slot's contents — placement and colour — so the write loop
        // and the draw loop enumerate one list and cannot disagree about
        // either.
        let mut drawn: Vec<(&GpuMesh, u64, RenderPlacement, [f32; 4])> = Vec::new();
        // The drawn set's union AABB, accumulated in the same walk
        // (`TOOL-412`): the sun's shadow frustum is fitted to it, so a
        // camera move that changes what is visible refits the map, and a
        // culled object never stretches it. `None` until the first object
        // survives the cull; an empty frame fits no light and uploads the
        // constructor's fully-lit identity.
        let mut drawn_bounds: Option<(DVec3, DVec3)> = None;
        for (ordinal, (_, object, mesh)) in scene.draw_order().enumerate() {
            let (lo, hi) = mesh.bounds();
            let mut bmin = DVec3::splat(f64::INFINITY);
            let mut bmax = DVec3::splat(f64::NEG_INFINITY);
            for i in 0..8 {
                let corner = glam::Vec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                );
                let world = object
                    .placement
                    .matrix()
                    .transform_point3(corner.as_dvec3());
                bmin = bmin.min(world);
                bmax = bmax.max(world);
            }
            if aabb_intersects_frustum(cull_vp, bmin, bmax) {
                drawn_bounds = Some(match drawn_bounds {
                    Some((umin, umax)) => (umin.min(bmin), umax.max(bmax)),
                    None => (bmin, bmax),
                });
                drawn.push((
                    mesh,
                    ordinal as u64,
                    object.placement,
                    object.display.color(),
                ));
            }
        }
        self.frame_objects_culled = (scene.draw_order().count() - drawn.len()) as u64;

        // Model space in, render space out: `Globals::new` folds `origin` into
        // the matrix and the eye, and carries the offset itself for `grid.wgsl`.
        // Composing there rather than here is what puts the arithmetic somewhere
        // `cargo test` can reach — see the module header and `crate/tests/gate.rs`.
        //
        // Built AFTER the cull: `with_light` fits the sun's frustum to the
        // drawn set's bounds, which only this walk knows (`TOOL-412`). An
        // empty frame (nothing survived the cull) fits no light and uploads
        // the constructor's identity — fully lit, per the field's doc.
        let globals = Globals::new(
            camera.view_projection(aspect),
            origin,
            camera.eye(),
            // Key light from above and to one side.
            DVec3::new(0.35, -0.55, 0.75),
            [
                GRID_MINOR_M,
                GRID_MAJOR_M,
                // Grid fade radii are shader parameters, not model coordinates,
                // so they narrow here rather than travelling as f64.
                (camera.distance * 4.0) as f32,
                (camera.distance * 14.0) as f32,
            ],
            // The live section cut, folded into the block by the same
            // constructor that folds the offset — so the viewport's plane and
            // the DXF drawing's plane are the one model-space derivation
            // (`TOOL-204`), narrowed in the one place invariant 2 allows.
            self.active_clip,
        )
        // The terrain contour display (`TOOL-410`): 0 is the off state, so
        // one field serves both. The interval narrows here beside the fade
        // radii — a shader parameter compared against render-relative z,
        // never a model coordinate.
        .with_contour(
            if self.contours_on {
                self.contour_interval as f32
            } else {
                0.0
            },
            CONTOUR_INDEX_EVERY,
        )
        // The sun shadow (`TOOL-412`): the same toward-the-light direction
        // as the key above — the sun IS the key light — and the drawn set's
        // bounds. The fit itself is pure and host-tested
        // (`uniforms::light_view_projection`); this call only hands it data.
        .with_light(
            DVec3::new(0.35, -0.55, 0.75),
            drawn_bounds.unwrap_or((DVec3::ZERO, DVec3::ZERO)),
        );

        self.frame_upload_bytes += std::mem::size_of::<Globals>() as u64;
        self.queue
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));

        // **Every per-object slot below is a function of the scene's objects,
        // the render origin and the ground frame, so an unchanged triple is an
        // unchanged buffer** (`PERF-1`, `5.3`). The uniform buffer is
        // persistent, so what was written last frame is still in it — the write
        // is not the frame's state, it is how the frame's state gets there.
        // Skipping the loop when nothing moved is what stops an idle frame
        // paying one `write_buffer` per object at 60 Hz; the *draw* loop below
        // still runs, because a draw call is not a cache.
        let uniform_key = ObjectSlotKey {
            uniforms: UniformKey::new(scene.object_revision(), origin),
            ground_frame: self.ground_frame,
        };
        if self.object_uniforms.needs_work(&uniform_key) {
            // The frame is passed in rather than read inside the write: a
            // per-viewport CPlane is one call per viewport from here, and never
            // a second field this method has to remember to consult (D12).
            self.write_ground_slot(origin, self.ground_frame);
            // The overlay slot stays the identity: overlay positions arrive in
            // render space (see `OVERLAY_SLOT`).
            self.frame_upload_bytes += std::mem::size_of::<ObjectData>() as u64;
            self.queue.write_buffer(
                &self.object_buffer,
                OVERLAY_SLOT * self.object_stride,
                bytemuck::bytes_of(&ObjectData::new(DMat4::IDENTITY, [1.0; 4])),
            );
            // Slot = position in the full `draw_order` walk (`TOOL-466`); see
            // `FIRST_OBJECT_SLOT` and the `drawn` list above, whose entries
            // carry that ordinal — the write loop and the draw loop agree
            // because both read this one list, and a culled object keeps its
            // slot rather than renumbering every survivor after it.
            //
            // The camera is not in `uniform_key`: a pure camera move changes
            // *which* slots are drawn but not what any drawn slot holds —
            // placements and colours are camera-independent — and the
            // persistent buffer still holds last frame's writes. So an orbit
            // rewrites nothing here, which is exactly what `PERF-1` bought;
            // an object that orbits back into the frustum reads the slot its
            // own ordinal wrote, never a neighbour's.
            for (mesh, ordinal, placement, color) in &drawn {
                // Already a render-space placement; see the module header. The
                // colour rode along in `drawn` from the same object, so the
                // two cannot come from different tenants of one slot.
                let slot = (ordinal + FIRST_OBJECT_SLOT) * self.object_stride;
                self.frame_upload_bytes += std::mem::size_of::<ObjectData>() as u64;
                self.queue.write_buffer(
                    &self.object_buffer,
                    slot,
                    bytemuck::bytes_of(
                        &ObjectData::new(
                            placement.matrix(),
                            // Already linear: `DisplayMirror` converted it from the
                            // element's sRGB bytes (`2.3`, D51), so nothing here decodes
                            // a colour space.
                            *color,
                        )
                        // A terrain mesh draws contour rings (`TOOL-410`); the
                        // flag rides the same walk as the placement and colour,
                        // so it cannot come from a different tenant either.
                        .with_terrain(mesh.terrain),
                    ),
                );
            }
            self.object_uniforms.done(uniform_key);
        }

        // Overlay lines, rewritten into the persistent buffer — **one half at a
        // time** (`PERF-4`). The camera-free half occupies the front of the
        // buffer and the camera-dependent half follows it, each with its two
        // depth classes back to back, which is what leaves every class one
        // contiguous draw range below.
        //
        // Skipped on the same principle as the uniforms above: the buffer keeps
        // what it was given, so the copy is owed only when the lines differ from
        // the ones already there — or when the offset they sit at moved, which
        // is what [`OverlaySpan`] carries. An orbit frame rewrites the widget
        // and the marker — 4 480 B measured — and re-copies nothing else;
        // before the split it re-copied every wireframe vertex in the scene
        // alongside them, 1 369 200 B at a thousand solids.
        let model_tested = self.overlay_model.depth_tested().len() as u64;
        let model_on_top = self.overlay_model.on_top().len() as u64;
        let session_tested = self.overlay_session.depth_tested().len() as u64;
        let session_on_top = self.overlay_session.on_top().len() as u64;
        let model_len = model_tested + model_on_top;
        let session_len = session_tested + session_on_top;
        // Before either upload: a growth throws the buffer away, and
        // `ensure_overlay_capacity` voids both records when it does.
        self.ensure_overlay_capacity(model_len + session_len);
        // One borrow of the counters for both halves: the free function takes
        // disjoint fields of `self`, and `frame_upload_bytes` is one of them.
        let mut overlay_bytes = 0;
        Self::upload_overlay_half(
            &self.queue,
            &self.overlay_buffer,
            &self.overlay_model,
            0,
            &self.overlay_model_built,
            &mut self.overlay_model_uploaded,
            &mut overlay_bytes,
        );
        Self::upload_overlay_half(
            &self.queue,
            &self.overlay_buffer,
            &self.overlay_session,
            model_len,
            &self.overlay_session_built,
            &mut self.overlay_session_uploaded,
            &mut overlay_bytes,
        );
        self.frame_upload_bytes += overlay_bytes;

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            // Transient: skip this frame.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(())
            }
            // Reconfigure with the *current* config, then skip.
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => return Err(RenderError::SurfaceLost),
            wgpu::CurrentSurfaceTexture::Validation => return Err(RenderError::Validation),
        };

        let surface_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aurora-encoder"),
            });

        // Counted outside the pass block: `pass` borrows fields of `self`, so
        // the tally lives here and lands on `self.frame_draw_calls` after the
        // block ends.
        let mut draw_calls = 0u64;

        // --- The SSAO chain (`TOOL-411`): three 1x passes before the main
        // pass, same encoder ---
        //
        // Prepass: the SAME culled walk the main pass draws, enumerated the
        // same way over the same uniform slots — the one-list construction
        // `drawn` exists for — into the 1x depth+normal pair. A solid absent
        // here but drawn in the main pass would read AO from whatever
        // occupied its pixels, so the two loops consuming one list is
        // correctness, not tidiness.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora-ao-prepass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.ao.prepass_normal_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Encoded +Z. Cosmetic: the SSAO pass early-outs on
                        // cleared depth before it reads a normal.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.5,
                            g: 0.5,
                            b: 1.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.ao.prepass_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.prepass_pipeline);
            pass.set_bind_group(GLOBALS_BLOCK.slot.group, &self.globals_bind_group, &[]);
            for (mesh, ordinal, _, _) in &drawn {
                let slot = ((ordinal + FIRST_OBJECT_SLOT) * self.object_stride) as u32;
                pass.set_bind_group(OBJECT_BLOCK.slot.group, &self.object_bind_group, &[slot]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                draw_calls += 1;
            }
        }
        // AO estimate: fullscreen over the prepass pair, into the raw target.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora-ssao-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.ao.ao_raw_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Covered by the fullscreen triangle; white = open is
                        // the honest value for the frame that never draws it.
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.ssao_pipeline);
            pass.set_bind_group(GLOBALS_BLOCK.slot.group, &self.globals_bind_group, &[]);
            pass.set_bind_group(
                AO_PREPASS_DEPTH_BINDING.slot.group,
                &self.ao.ssao_inputs,
                &[],
            );
            pass.draw(0..3, 0..1);
            draw_calls += 1;
        }
        // 4-tap blur into the map the mesh shader composites.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora-ao-blur-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.ao.ao_map_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.ao_blur_pipeline);
            pass.set_bind_group(AO_RAW_BINDING.slot.group, &self.ao.blur_inputs, &[]);
            pass.draw(0..3, 0..1);
            draw_calls += 1;
        }

        // --- The sun shadow pass (`TOOL-412`): the drawn set from the sun's
        // frame, depth-only, into the shadow map ---
        //
        // The SAME culled walk the main pass draws, the one-list
        // construction every depth-class pass shares — the map must be
        // exactly what the camera sees or shadows arrive from geometry the
        // frame hid (the brief's ghost-shadow line, one pass over). The
        // ground quad and the overlays are NOT in `drawn`: the grid quad
        // neither casts nor receives (it is blended reference linework; a
        // shadowed grid reads as a rendering bug), and unlit UI casts
        // nothing. Terrain casts like any solid — it is in the walk.
        //
        // Cleared to far (1.0) so the unfitted-identity frame and every
        // texel no caster reached both read lit, per `Globals::light_view_proj`'s
        // doc.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_map_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(GLOBALS_BLOCK.slot.group, &self.globals_bind_group, &[]);
            for (mesh, ordinal, _, _) in &drawn {
                let slot = ((ordinal + FIRST_OBJECT_SLOT) * self.object_stride) as u32;
                pass.set_bind_group(OBJECT_BLOCK.slot.group, &self.object_bind_group, &[slot]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                draw_calls += 1;
            }
        }

        {
            // With MSAA we render into the multisampled target and resolve into
            // the surface; without it we draw to the surface directly.
            let (target_view, resolve_target) = match &self.msaa_view {
                Some(msaa) => (msaa, Some(&surface_view)),
                None => (&surface_view, None),
            };

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aurora-main-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            // The sky-gradient backdrop before anything else (TOOL-409): its
            // pipeline layout is empty, so it is legal before any bind group is
            // set, and everything after it covers it — no depth is written.
            pass.set_pipeline(&self.background_pipeline);
            pass.draw(0..3, 0..1);
            draw_calls += 1;

            pass.set_bind_group(GLOBALS_BLOCK.slot.group, &self.globals_bind_group, &[]);
            // The blurred AO map (`TOOL-411`), set once for the pass: the
            // shared layout carries it for every pipeline after the backdrop,
            // and only mesh.wgsl declares — so reads — the group.
            pass.set_bind_group(AO_MAP_BINDING.slot.group, &self.ao.mesh_ao, &[]);
            // The shadow map and its comparison sampler (`TOOL-412`), the
            // AO map's construction one group over: set once, and only
            // mesh.wgsl declares group 3.
            pass.set_bind_group(SHADOW_MAP_BINDING.slot.group, &self.shadow_bind_group, &[]);

            // Opaque solids first so the blended grid can depth-test against them.
            pass.set_pipeline(&self.mesh_pipeline);
            // The same culled walk that wrote the uniforms above, read off the
            // same entries, so `ordinal` names the same slot in both loops —
            // by construction (`drawn` is one list), which is the property
            // `draw_order`'s doc has demanded of every pair of consumers since
            // `2.1`.
            for (mesh, ordinal, _, _) in &drawn {
                let slot = ((ordinal + FIRST_OBJECT_SLOT) * self.object_stride) as u32;
                pass.set_bind_group(OBJECT_BLOCK.slot.group, &self.object_bind_group, &[slot]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                draw_calls += 1;
            }

            // Ground grid last: alpha-blended, no depth write.
            pass.set_pipeline(&self.grid_pipeline);
            pass.set_bind_group(
                OBJECT_BLOCK.slot.group,
                &self.object_bind_group,
                &[(GROUND_SLOT * self.object_stride) as u32],
            );
            pass.set_vertex_buffer(0, self.ground.vertex_buffer.slice(..));
            pass.set_index_buffer(
                self.ground.index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            pass.draw_indexed(0..self.ground.index_count, 0, 0..1);
            draw_calls += 1;

            // Overlay lines last, over both the solids and the grid. One vertex
            // buffer, one draw per (half, depth class) — grouped by pipeline, so
            // each overlay pipeline is still bound at most once per frame, and
            // ordered camera-free half first *within* each class, which is the
            // blend order the single buffer produced before `PERF-4` split it:
            // the gumball and the rubber band still paint over the model lines
            // they cross.
            if model_len + session_len > 0 {
                // The overlay slot: identity transform, white tint. Set
                // explicitly rather than inherited from the grid draw above, so
                // reordering the passes cannot silently tint — or, now that the
                // ground carries `-offset`, silently translate — every overlay.
                pass.set_bind_group(
                    OBJECT_BLOCK.slot.group,
                    &self.object_bind_group,
                    &[(OVERLAY_SLOT * self.object_stride) as u32],
                );
                pass.set_vertex_buffer(0, self.overlay_buffer.slice(..));
                // The four spans, in buffer order — the same arithmetic the
                // uploads above used, written once here so a range and its copy
                // cannot disagree.
                let model_tested_span = 0..model_tested;
                let model_on_top_span = model_tested..model_len;
                let session_tested_span = model_len..model_len + session_tested;
                let session_on_top_span = model_len + session_tested..model_len + session_len;
                if model_tested + session_tested > 0 {
                    pass.set_pipeline(&self.overlay_pipeline);
                    draw_calls += draw_span(&mut pass, model_tested_span);
                    draw_calls += draw_span(&mut pass, session_tested_span);
                }
                if model_on_top + session_on_top > 0 {
                    pass.set_pipeline(&self.overlay_on_top_pipeline);
                    draw_calls += draw_span(&mut pass, model_on_top_span);
                    draw_calls += draw_span(&mut pass, session_on_top_span);
                }
            }
        }

        self.frame_draw_calls = draw_calls;
        self.queue.submit(std::iter::once(encoder.finish()));
        // `Queue::present` is required: dropping a `SurfaceTexture` discards it.
        self.queue.present(frame);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderError {
    SurfaceLost,
    Validation,
}

impl core::fmt::Display for RenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SurfaceLost => write!(f, "surface lost"),
            Self::Validation => write!(f, "surface validation error"),
        }
    }
}

/// Draw one overlay span, if it holds anything.
///
/// An empty range is not a free draw call — it is a legal no-op the encoder
/// still records — and `PERF-4` took the frame from two spans to four, so the
/// emptiness test is written once here rather than at each of them.
fn draw_span(pass: &mut wgpu::RenderPass<'_>, span: core::ops::Range<u64>) -> u64 {
    if span.is_empty() {
        return 0;
    }
    pass.draw(span.start as u32..span.end as u32, 0..1);
    1
}

struct PipelineOptions {
    vertex_layout: wgpu::VertexBufferLayout<'static>,
    topology: wgpu::PrimitiveTopology,
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    cull_back: bool,
}

/// Vertex buffer layout for [`OVERLAY_VERTEX_LAYOUT`] — `geometry::LineVertex`,
/// read by `overlay.wgsl`.
///
/// It lives here rather than beside `vertex_layout` in `scene.rs` because only
/// the overlay pipelines consume it; nothing uploads a `LineVertex` as a mesh.
/// The *table* it is built from lives in `uniforms.rs` beside the mesh one, so
/// the split between these two files does not put half the declaration
/// somewhere `crate/tests/shaders.rs` cannot read (`TOOL-24`).
fn overlay_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; OVERLAY_VERTEX_LAYOUT.attributes.len()] =
        vertex_attributes(&OVERLAY_VERTEX_LAYOUT);
    wgpu::VertexBufferLayout {
        array_stride: OVERLAY_VERTEX_LAYOUT.stride,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

fn create_overlay_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aurora-overlay-lines"),
        size: capacity * LINE_VERTEX_SIZE,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The sky-gradient backdrop pipeline (TOOL-409).
///
/// Not a [`create_pipeline`] call because it inverts that helper's two fixed
/// premises: it binds **no vertex buffer** (the fullscreen triangle comes from
/// `@builtin(vertex_index)`) and it takes an **empty pipeline layout** rather
/// than the shared globals/object one — `background.wgsl` reads no uniform,
/// and a layout with no entries means no bind group has to be set before the
/// backdrop draws, which is what lets it be the first draw of the pass.
///
/// Depth state mirrors the pass's attachment (mandatory — the attachment is
/// always there) but neither tests nor writes: the backdrop must never occlude
/// anything, and everything drawn after it simply covers it.
fn create_background_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
    depth_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("aurora-background-shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shaders/background.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("aurora-background-layout"),
        bind_group_layouts: &[],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("aurora-background-pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

/// One bind group layout entry from the table's description of it
/// (`TOOL-411`). The WGSL-facing half of a resource binding is plain data in
/// `uniforms.rs` — invariant 1 keeps `wgpu` out of that module — so this is
/// the one place the two vocabularies meet, one arm per [`ResourceKind`].
fn resource_layout_entry(resource: &ResourceBinding) -> wgpu::BindGroupLayoutEntry {
    let ty = match resource.kind {
        ResourceKind::DepthTexture => wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        ResourceKind::ColorTexture => wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        ResourceKind::FilteringSampler => {
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)
        }
        // The shadow map's depth-comparison sampler (`TOOL-412`):
        // `textureSampleCompare`'s hardware PCF tap.
        ResourceKind::ComparisonSampler => {
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)
        }
    };
    wgpu::BindGroupLayoutEntry {
        binding: resource.slot.binding,
        // Every resource in the table feeds a fragment stage; a vertex-stage
        // consumer widens this when one exists.
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    }
}

/// The SSAO chain's size-dependent half (`TOOL-411`): the 1x prepass
/// depth/normal pair, the raw and blurred occlusion targets, and the three
/// bind groups that read them. Rebuilt whole on resize — the bind groups
/// reference the views, so neither half outlives the other.
///
/// **The prepass pair is the D12 room this row leaves**: `TOOL-412`'s shadow
/// receive and any later post-processing (outline modes, presentation
/// depth-of-field) read the same 1x depth/normal targets. Reuse
/// [`create_ao_resources`] — it is already sized with the surface — rather
/// than minting a second set.
struct AoResources {
    prepass_depth_view: wgpu::TextureView,
    prepass_normal_view: wgpu::TextureView,
    ao_raw_view: wgpu::TextureView,
    ao_map_view: wgpu::TextureView,
    /// Group for `ssao.wgsl`: the prepass pair.
    ssao_inputs: wgpu::BindGroup,
    /// Group for `ssao_blur.wgsl`: raw AO plus the bilinear sampler.
    blur_inputs: wgpu::BindGroup,
    /// Group for `mesh.wgsl`: the blurred map.
    mesh_ao: wgpu::BindGroup,
}

/// Build [`AoResources`] at the surface's size. The target-creation helper
/// the brief names: one call site owns formats, usage and dimensions, so a
/// later consumer of the prepass targets sizes with the surface by
/// construction.
fn create_ao_resources(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    ssao_inputs_layout: &wgpu::BindGroupLayout,
    blur_inputs_layout: &wgpu::BindGroupLayout,
    mesh_ao_layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> AoResources {
    let target = |label: &str, format: wgpu::TextureFormat| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                // 1x throughout: the whole chain is the brief's accepted
                // quality trade, and only the main pass multisamples.
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    let prepass_depth_view = target("aurora-ao-prepass-depth", DEPTH_FORMAT);
    let prepass_normal_view = target("aurora-ao-prepass-normal", AO_NORMAL_FORMAT);
    let ao_raw_view = target("aurora-ao-raw", AO_FORMAT);
    let ao_map_view = target("aurora-ao-map", AO_FORMAT);

    let ssao_inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("aurora-ssao-inputs"),
        layout: ssao_inputs_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: AO_PREPASS_DEPTH_BINDING.slot.binding,
                resource: wgpu::BindingResource::TextureView(&prepass_depth_view),
            },
            wgpu::BindGroupEntry {
                binding: AO_PREPASS_NORMAL_BINDING.slot.binding,
                resource: wgpu::BindingResource::TextureView(&prepass_normal_view),
            },
        ],
    });
    let blur_inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("aurora-ao-blur-inputs"),
        layout: blur_inputs_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: AO_RAW_BINDING.slot.binding,
                resource: wgpu::BindingResource::TextureView(&ao_raw_view),
            },
            wgpu::BindGroupEntry {
                binding: AO_SAMPLER_BINDING.slot.binding,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    let mesh_ao = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("aurora-mesh-ao"),
        layout: mesh_ao_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: AO_MAP_BINDING.slot.binding,
            resource: wgpu::BindingResource::TextureView(&ao_map_view),
        }],
    });

    AoResources {
        prepass_depth_view,
        prepass_normal_view,
        ao_raw_view,
        ao_map_view,
        ssao_inputs,
        blur_inputs,
        mesh_ao,
    }
}

/// A 1x fullscreen post pipeline (`TOOL-411`): no vertex buffer (the triangle
/// comes from `@builtin(vertex_index)`, `background.wgsl`'s construction), no
/// depth attachment, REPLACE blend. Not [`create_pipeline`] for the
/// background pipeline's reason, minus its depth state — the AO passes render
/// to bare colour targets, so their pipelines declare no depth at all.
fn create_fullscreen_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    source: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

/// The sun shadow map (`TOOL-412`): a fixed [`SHADOW_MAP_SIZE`]² depth
/// texture, 1x by design (the main pass's MSAA is untouched; this is its own
/// target). `RENDER_ATTACHMENT` to be drawn into by the shadow pass,
/// `TEXTURE_BINDING` to be read by `mesh.wgsl` in the same frame — the two
/// usages are in different passes, which is what makes one texture legal
/// for both.
fn create_shadow_map_view(device: &wgpu::Device) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurora-shadow-map"),
        size: wgpu::Extent3d {
            width: SHADOW_MAP_SIZE,
            height: SHADOW_MAP_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The shadow depth pass's pipeline (`TOOL-412`). Not [`create_pipeline`]:
/// that helper's contract is a colour target plus a depth attachment, and
/// this pass has no colour target at all — a depth-only pipeline, whose
/// fragment stage writes nothing (shadow.wgsl's `fs_main` exists only for
/// the clip-plane discard). The geometry premises are the mesh pipeline's
/// exactly: same vertex buffer, same back-face cull, `Less` depth — a
/// caster the camera pass would hide behind another is hidden here too.
fn create_shadow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("aurora-shadow-pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(vertex_layout())],
            compilation_options: Default::default(),
        },
        // No fragment targets: depth-only. The fragment entry point still
        // runs (its clip-plane discard is the section-cut correctness the
        // brief names); it simply writes to nothing.
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    sample_count: u32,
    options: PipelineOptions,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(options.vertex_layout.clone())],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: options.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: options.topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: if options.cull_back {
                Some(wgpu::Face::Back)
            } else {
                None
            },
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // `format` is a depth format, so both of these must be `Some`.
            // The grid keeps depth *testing* (Less) while disabling depth
            // writes, so solids occlude it but it never occludes them.
            depth_write_enabled: Some(options.depth_write),
            depth_compare: Some(options.depth_compare),
            stencil: wgpu::StencilState::default(),
            // Must stay zero for the line pipelines: WebGPU rejects a non-zero
            // depth bias on a non-triangle topology at pipeline creation.
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

fn create_depth_view(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    sample_count: u32,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurora-depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_msaa_view(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    sample_count: u32,
) -> Option<wgpu::TextureView> {
    if sample_count <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aurora-msaa-color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    Some(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

fn create_object_buffer(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    stride: u64,
    capacity: u64,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aurora-objects"),
        size: stride * capacity,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("aurora-object-bind-group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: OBJECT_BLOCK.slot.binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<ObjectData>() as u64),
            }),
        }],
    });
    (buffer, bind_group)
}
