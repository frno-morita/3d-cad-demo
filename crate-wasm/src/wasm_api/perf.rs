//! The browser-side performance probe (`TOOL-134`): frame time, draw calls and
//! buffer upload, measured where the kernel's `pnpm perf:core` probes cannot
//! see — on the GPU half of the frame.
//!
//! `TOOL-131`'s host probes answer "what does tessellation cost"; they cannot
//! answer "why is the 252 MB Stockholm tile slow", because the frame's cost
//! splits between tessellation (kernel, probe-able) and upload/draw (GPU,
//! invisible from the host). This module is the counter plumbing that makes
//! the second half answerable, and the `Aurora` export that hands it to the
//! chrome — where the `/perf` page prints it in `TOOL-133`'s record shape
//! (scale, ms/frame, draw calls, MB uploaded) so the two harnesses read as
//! one report.
//!
//! # What is measured where
//!
//! | counter | written by | read as |
//! | --- | --- | --- |
//! | frame time | the rAF closure in [`super::app`], timestamped by `Performance.now` | [`PerfProbe::frame_ms`], EMA + worst |
//! | draw calls, uniform/overlay upload bytes | [`Renderer::render`](crate::renderer::Renderer::render)'s own per-frame fields | [`PerfProbe::frame_draw_calls`], [`PerfProbe::frame_upload_bytes`] |
//! | mesh upload bytes/time | [`App::sync_scene`](super::draw::App::sync_scene), around the one line that uploads | [`PerfProbe::mesh_upload_*`], cumulative since the last reset |
//! | wasm heap | [`CountingAllocator`] (every alloc/free in the module) and `memory_size` | `wasmHeapBytes` (linear-memory footprint), `wasmHeapLiveBytes` / `wasmHeapPeakBytes` (live bytes now / worst since reset) |
//!
//! Nothing here crosses the JS/WASM boundary per frame (invariant 6): the
//! counters live in the `App`, the rAF loop updates them, and the chrome reads
//! them on demand — the `/perf` page polls a few times a second while a probe
//! runs, which is user-rate, not frame-rate.
//!
//! # Why counters, not GPU timestamps
//!
//! `wgpu`'s timestamp queries need the `TIMESTAMP_QUERY` feature, are not
//! portable across the adapters WebGPU exposes today, and a readback per frame
//! would stall the queue. The question this harness exists to answer — kernel
//! time or GPU-pipeline time — is answered by frame time + draw calls + upload
//! bytes, all of which are free to count. If a later probe needs per-pass GPU
//! timings, it is an additive change against these fields, not a redesign
//! (D12: a browser-side baseline `--check` and D46's deferred headless smoke
//! test both ride these counters).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use wasm_bindgen::prelude::*;
use wgpu::util::DeviceExt;

use super::app::Aurora;

/// Live heap bytes right now, maintained by [`CountingAllocator`].
///
/// `u64`, not `usize`: wasm32's `usize` tops out one byte short of the 4 GiB
/// linear-memory wall this counter exists to watch (`TOOL-500` — the 10k-box
/// build died *at* that wall), and the arithmetic here must not be the next
/// thing that overflows beside it.
static HEAP_LIVE: AtomicU64 = AtomicU64::new(0);

/// Worst [`HEAP_LIVE`] since the last [`Aurora::perf_reset`].
static HEAP_PEAK: AtomicU64 = AtomicU64::new(0);

/// The module's global allocator: dlmalloc (what `System` is on
/// `wasm32-unknown-unknown`) behind two atomic counters.
///
/// **Why an allocator wrapper and not a `memory_size` sample per frame**
/// (`TOOL-500`): wasm linear memory only ever grows, so the page count is the
/// session's high-water and nothing else — it cannot fall when the model
/// shrinks, and a peak that happens *inside* one long JS task (the `/perf`
/// build probe holds the main thread for minutes; the 10k-box death happens
/// mid-task) is invisible to any frame-tick sample. The two counters here are
/// maintained by the allocation calls themselves, so `wasmHeapLiveBytes` is
/// exact at any read and `wasmHeapPeakBytes` catches a mid-task spike no
/// frame ever saw. Cost: two relaxed atomic ops per alloc/free on a
/// single-threaded target — noise beside dlmalloc's own bookkeeping.
///
/// The unconditional `#[global_allocator]` is safe *here* because this whole
/// module tree is `#[cfg(target_arch = "wasm32")]` (invariant 1's converse,
/// D40): no host build ever compiles it, so the host test binaries keep their
/// own allocator.
struct CountingAllocator;

/// Record `size` bytes appearing, and ratchet the peak.
fn note_alloc(size: usize) {
    let now = HEAP_LIVE.fetch_add(size as u64, Ordering::Relaxed) + size as u64;
    HEAP_PEAK.fetch_max(now, Ordering::Relaxed);
}

// SAFETY: defers every allocation to `System` unchanged; the counters carry
// no allocation of their own, so there is no reentrancy.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc(layout);
        if !p.is_null() {
            note_alloc(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        System.dealloc(p, layout);
        HEAP_LIVE.fetch_sub(layout.size() as u64, Ordering::Relaxed);
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(layout);
        if !p.is_null() {
            note_alloc(layout.size());
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let q = System.realloc(p, layout, new_size);
        if !q.is_null() {
            if new_size >= layout.size() {
                note_alloc(new_size - layout.size());
            } else {
                HEAP_LIVE.fetch_sub((layout.size() - new_size) as u64, Ordering::Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static COUNTING_ALLOCATOR: CountingAllocator = CountingAllocator;

/// The wasm linear memory's byte size: `memory_size` pages × 64 KiB.
///
/// Monotone by construction (wasm memory never shrinks), so this single
/// number is both "footprint now" and "the session's high-water footprint" —
/// the same number the OS charges the tab for, which is what dies at the
/// 4 GiB wasm32 wall. In `u64` for the same one-byte-short reason as
/// [`HEAP_LIVE`].
fn linear_memory_bytes() -> u64 {
    (core::arch::wasm32::memory_size(0) as u64) * 65536
}

/// The counters one probe session accumulates, owned by `App` and reset by
/// [`Aurora::perf_reset`].
///
/// Frame-time samples are a short ring rather than an unbounded log: the page
/// reports a mean over the window and the worst frame in it, which is the
/// shape a human reads, and a ring of 240 is four seconds at 60 Hz — long
/// enough to span a stutter, short enough that an idle afternoon does not
/// average a measurement session into mush.
pub(super) struct PerfProbe {
    /// Ring of recent frame spans, milliseconds. `frame_pos` is the next write
    /// slot; `frame_len` is how many slots hold a real sample (≤ ring size).
    frame_ms_ring: [f64; Self::RING],
    frame_pos: usize,
    frame_len: usize,
    /// Worst frame seen since the last reset, milliseconds.
    pub(super) frame_ms_worst: f64,
    /// Frames counted since the last reset.
    pub(super) frames: u64,
    /// Draw calls and `write_buffer` bytes of the most recent frame — read
    /// from the renderer after `render` returns, so a skipped frame (transient
    /// surface state) reports zero, which is the truth.
    pub(super) frame_draw_calls: u64,
    pub(super) frame_upload_bytes: u64,
    /// Objects the frustum cull skipped in the most recent frame (`TOOL-148`)
    /// — the gain, measured against `frame_draw_calls` rather than asserted.
    pub(super) frame_objects_culled: u64,
    /// Mesh upload traffic since the last reset: bytes handed to
    /// `create_buffer_init` and the wall-clock span of [`App::sync_scene`]'s
    /// upload closure, summed across calls.
    pub(super) mesh_upload_bytes: u64,
    pub(super) mesh_upload_ms: f64,
    /// Terrain re-mesh cost since the last reset (`TOOL-146`): how many
    /// display meshes the camera-driven stride trigger re-tessellated, and
    /// the wall-clock span those re-reads took — the number the hysteresis
    /// band is tuned against, kept separate from `mesh_upload_*` because the
    /// band prices the tessellation, not the upload.
    pub(super) stride_remesh_count: u64,
    pub(super) stride_remesh_ms: f64,
    /// The amortised mesh queue's decisions (`TOOL-183`): how many uploads
    /// the drain has performed since the last reset, how many entries are
    /// waiting *now* (a level, not a total), and the charged bytes spent —
    /// the numbers the frame quantum is tuned against, so the constant is
    /// priced by what it produced rather than asserted from hope.
    pub(super) mesh_queue_uploaded: u64,
    pub(super) mesh_queue_pending: u64,
    pub(super) mesh_queue_bytes: u64,
}

impl PerfProbe {
    /// Frame-time ring capacity; see the struct docs for the size's reasoning.
    const RING: usize = 240;

    pub(super) fn new() -> Self {
        PerfProbe {
            frame_ms_ring: [0.0; Self::RING],
            frame_pos: 0,
            frame_len: 0,
            frame_ms_worst: 0.0,
            frames: 0,
            frame_draw_calls: 0,
            frame_upload_bytes: 0,
            frame_objects_culled: 0,
            mesh_upload_bytes: 0,
            mesh_upload_ms: 0.0,
            stride_remesh_count: 0,
            stride_remesh_ms: 0.0,
            mesh_queue_uploaded: 0,
            mesh_queue_pending: 0,
            mesh_queue_bytes: 0,
        }
    }

    /// Record one drawn frame's span.
    pub(super) fn record_frame(&mut self, span_ms: f64) {
        self.frame_ms_ring[self.frame_pos] = span_ms;
        self.frame_pos = (self.frame_pos + 1) % Self::RING;
        self.frame_len = (self.frame_len + 1).min(Self::RING);
        self.frame_ms_worst = self.frame_ms_worst.max(span_ms);
        self.frames += 1;
    }

    /// Mean frame span over the ring's valid samples, or `None` before the
    /// first frame.
    fn frame_ms_mean(&self) -> Option<f64> {
        if self.frame_len == 0 {
            return None;
        }
        let sum: f64 = self.frame_ms_ring[..self.frame_len].iter().sum();
        Some(sum / self.frame_len as f64)
    }
}

/// The snapshot's TypeScript shape. Hand-written because the builder returns
/// a plain object the generator knows nothing about, and pinned against that
/// builder by `crate/tests/purity.rs` — the two are one declaration in two
/// languages (`2.1a`).
#[wasm_bindgen(typescript_custom_section)]
const PERF_SNAPSHOT_TS: &str = r#"
/**
 * One snapshot of the browser-side perf counters (`TOOL-134`): what the GPU
 * half of the frame cost, read on demand by the `/perf` page.
 *
 * A plain value with no `free()` and nothing to keep alive. Frame-time
 * statistics cover the probe's sample ring (the last few seconds);
 * `frameDrawCalls`/`frameUploadBytes` describe the single most recent frame;
 * the `meshUpload*` totals accumulate since the last `perfReset()`.
 */
export interface PerfSnapshot {
    /** Frames drawn since the last `perfReset()`. */
    readonly frames: number;
    /** Mean frame span over the sample ring, ms; `NaN` before the first frame. */
    readonly frameMsMean: number;
    /** Worst frame span since the last `perfReset()`, ms. */
    readonly frameMsWorst: number;
    /** Draw calls in the most recent frame. */
    readonly frameDrawCalls: number;
    /** `queue.write_buffer` bytes in the most recent frame (uniforms + overlay). */
    readonly frameUploadBytes: number;
    /** Scene objects the frustum cull skipped in the most recent frame (`TOOL-148`). */
    readonly frameObjectsCulled: number;
    /** Mesh bytes handed to the GPU since the last `perfReset()`. */
    readonly meshUploadBytes: number;
    /** Wall-clock ms spent uploading meshes since the last `perfReset()`. */
    readonly meshUploadMs: number;
    /** Terrain display meshes the stride trigger re-tessellated (`TOOL-146`). */
    readonly strideRemeshCount: number;
    /** Wall-clock ms those re-tessellations took since the last `perfReset()`. */
    readonly strideRemeshMs: number;
    /** Uploads the amortised mesh queue's drain has performed (`TOOL-183`). */
    readonly meshQueueUploaded: number;
    /** Entries waiting in the mesh queue right now (a level, not a total). */
    readonly meshQueuePending: number;
    /** Charged bytes the drain has spent since the last `perfReset()`. */
    readonly meshQueueBytes: number;
    /**
     * The wasm linear memory's size in bytes (`TOOL-500`). Monotone: wasm
     * memory never shrinks, so this is simultaneously the footprint now and
     * the session's high-water — the number that hits the 4 GiB wasm32 wall.
     * `perfReset()` cannot lower it.
     */
    readonly wasmHeapBytes: number;
    /** Live heap bytes allocated right now (allocator-exact, falls on free). */
    readonly wasmHeapLiveBytes: number;
    /** Worst `wasmHeapLiveBytes` since the last `perfReset()`. */
    readonly wasmHeapPeakBytes: number;
}
"#;

/// The upload probe's result (`TOOL-240`), as a plain object — the same
/// `2.1a` shape [`PerfSnapshot`] takes, and pinned against its builder below
/// by `crate/tests/purity.rs` for the same reason: one declaration in two
/// languages, and a field the chrome reads as `undefined` is a blank row,
/// not an error. All three numbers are the probe's own: `createMs` and
/// `writeMs` are main-thread submission spans in milliseconds (each
/// understates the true upload wall — `create_buffer_init` returns before
/// the GPU copy completes), and `bytes` is the exact vertex-buffer count the
/// probe uploaded (the fixture's own `size_of_val`, not the request).
#[wasm_bindgen(typescript_custom_section)]
const UPLOAD_PROBE_RESULT_TS: &str = r#"
/**
 * One `uploadProbe` measurement (`TOOL-240`): the main-thread cost of one
 * `create_buffer_init` and one `write_buffer` of a `bytes`-sized mesh.
 *
 * A plain value with no `free()` and nothing to keep alive. Both spans are
 * CPU-submission milliseconds — each understates the true upload wall, which
 * the GPU-side completion would extend; the browser sees the main-thread
 * stall, which is what TOOL-243's gate and TOOL-178's budget constant price.
 */
export interface UploadProbeResult {
    /** Wall-clock ms of the `create_buffer_init` submission (the exact call every mesh upload makes). */
    readonly createMs: number;
    /** Wall-clock ms of the `write_buffer` submission into a resident buffer. */
    readonly writeMs: number;
    /** The exact vertex-buffer bytes uploaded (the fixture's own count, not the request). */
    readonly bytes: number;
}
"#;

#[wasm_bindgen]
impl Aurora {
    /// Zero the perf counters. The `/perf` page resets before a measurement
    /// run so the numbers describe the run, not the session so far.
    ///
    /// The heap counters follow the same rule as far as physics allows:
    /// `wasmHeapPeakBytes` restarts from the current live level, so a probe's
    /// peak is its own; `wasmHeapBytes` (linear memory) and
    /// `wasmHeapLiveBytes` (what is actually held) are levels, not tallies,
    /// and a reset that zeroed them would be a lie.
    #[wasm_bindgen(js_name = perfReset)]
    pub fn perf_reset(&self) {
        let mut app = self.inner.borrow_mut();
        app.perf = super::perf::PerfProbe::new();
        HEAP_PEAK.store(HEAP_LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
    }

    /// One snapshot of the counters, as a plain object the page prints.
    ///
    /// A single call returning one object, rather than a getter per field:
    /// the page polls this a few times a second, and one boundary crossing per
    /// poll is the whole cost (invariant 6 — the counters themselves never
    /// cross). The shape is [`PerfSnapshot`] (camelCase on the wire, like
    /// every plain object at this boundary).
    #[wasm_bindgen(js_name = perfSnapshot)]
    pub fn perf_snapshot(&self) -> JsValue {
        let app = self.inner.borrow();
        let perf = &app.perf;
        let obj = js_sys::Object::new();
        super::set_value(&obj, "frames", &JsValue::from_f64(perf.frames as f64));
        super::set_value(
            &obj,
            "frameMsMean",
            &JsValue::from_f64(perf.frame_ms_mean().unwrap_or(f64::NAN)),
        );
        super::set_value(
            &obj,
            "frameMsWorst",
            &JsValue::from_f64(perf.frame_ms_worst),
        );
        super::set_value(
            &obj,
            "frameDrawCalls",
            &JsValue::from_f64(perf.frame_draw_calls as f64),
        );
        super::set_value(
            &obj,
            "frameUploadBytes",
            &JsValue::from_f64(perf.frame_upload_bytes as f64),
        );
        super::set_value(
            &obj,
            "frameObjectsCulled",
            &JsValue::from_f64(perf.frame_objects_culled as f64),
        );
        super::set_value(
            &obj,
            "meshUploadBytes",
            &JsValue::from_f64(perf.mesh_upload_bytes as f64),
        );
        super::set_value(
            &obj,
            "meshUploadMs",
            &JsValue::from_f64(perf.mesh_upload_ms),
        );
        super::set_value(
            &obj,
            "strideRemeshCount",
            &JsValue::from_f64(perf.stride_remesh_count as f64),
        );
        super::set_value(
            &obj,
            "strideRemeshMs",
            &JsValue::from_f64(perf.stride_remesh_ms),
        );
        super::set_value(
            &obj,
            "meshQueueUploaded",
            &JsValue::from_f64(perf.mesh_queue_uploaded as f64),
        );
        super::set_value(
            &obj,
            "meshQueuePending",
            &JsValue::from_f64(perf.mesh_queue_pending as f64),
        );
        super::set_value(
            &obj,
            "meshQueueBytes",
            &JsValue::from_f64(perf.mesh_queue_bytes as f64),
        );
        super::set_value(
            &obj,
            "wasmHeapBytes",
            &JsValue::from_f64(linear_memory_bytes() as f64),
        );
        super::set_value(
            &obj,
            "wasmHeapLiveBytes",
            &JsValue::from_f64(HEAP_LIVE.load(Ordering::Relaxed) as f64),
        );
        super::set_value(
            &obj,
            "wasmHeapPeakBytes",
            &JsValue::from_f64(HEAP_PEAK.load(Ordering::Relaxed) as f64),
        );
        obj.into()
    }

    /// Time one `create_buffer_init` and one `write_buffer` of a `bytes`-sized
    /// mesh, on the main thread, and return both spans (milliseconds) with the
    /// exact byte count uploaded.
    ///
    /// **`TOOL-240`'s probe: the upload half of the stride re-mesh stall, priced
    /// in-browser.** The kernel probes (`pnpm perf:core`) measure tessellation;
    /// they cannot see this — the `create_buffer_init` a re-mesh pays to hand
    /// the GPU its new mesh, and the `write_buffer` a re-upload of the same
    /// shape pays. The Scale seat prices a 67 MB `create_buffer_init` at 10-20
    /// ms GPU + one main-thread memcpy from code reading alone; this is the
    /// number, measured where it actually happens. It feeds `TOOL-243`'s
    /// worker-vs-timeslice gate (if the upload is the dominant stall, a
    /// tessellating worker solves the wrong half) and `TOOL-178`'s TessCache
    /// budget constant (eviction cost = re-upload on next request).
    ///
    /// Called from the `/perf` page's upload probe at 64 / 128 / 256 MiB — the
    /// three sizes the brief names — and nowhere else. It is **not** in the
    /// rAF loop and crosses the boundary only on a user-driven probe click, so
    /// invariant 6 is unstrained.
    ///
    /// # What is timed, and what is deliberately not
    ///
    /// The `create_buffer_init` half is the **exact call** `GpuMesh::upload`
    /// and `GpuMesh::upload_grid` make at the top of every mesh upload
    /// (`scene.rs`'s two `create_buffer_init` sites) — a `VERTEX`-usage buffer
    /// over the mesh's own vertex bytes. The probe measures *the call*, not a
    /// synthetic stand-in's, so the number is the one a strided re-mesh pays.
    /// The fixture is a `cols × 2` [`GridMesh`](aurora::geometry::GridMesh) of
    /// pure `aurora::geometry` vertices at the asserted byte size, built here
    /// and dropped before this call returns, so the probe never prices its own
    /// scaffolding and the WASM heap peak stays one fixture tall (stated for
    /// the 16 GB machine the 8192² row OOM-killed, IDEA-250). The grid's
    /// shared index buffer is out of the count by design: it is one upload per
    /// *shape* (`TOOL-147`), already amortised, and the brief prices the
    /// vertex half.
    ///
    /// The `write_buffer` half writes the fixture's own vertex bytes into an
    /// already-resident buffer — the shape a re-upload of an unchanged-size
    /// mesh would take, measured alone so the two costs are never conflated.
    ///
    /// **The CPU-submit limit, stated where the number is read.** Both spans
    /// time the *main-thread submission* only — `create_buffer_init` returns
    /// before the GPU copy completes — so the printed number understates the
    /// true upload wall, exactly as `baseline_web.tsv`'s own header records
    /// for `mesh_upload_ms`. The browser cannot see the GPU-side completion
    /// without a timestamp query this probe deliberately does not add
    /// (`perf.rs`'s module header says why); the number here is the
    /// main-thread stall, which is what the two consumers price.
    ///
    /// The result is a plain object `{ createMs, writeMs, bytes }` (the
    /// [`UploadProbeResult`] shape above) — one boundary crossing, on the
    /// probe's own click, in the same shape the page's rows print so
    /// `baseline_web.tsv`'s eventual refresh is a copy (`TOOL-239`'s recorded
    /// seam), never a conversion.
    #[wasm_bindgen(js_name = uploadProbe)]
    pub fn upload_probe(&self, bytes: f64) -> JsValue {
        use aurora::geometry::{GridMesh, Vertex};
        use glam::Vec3;

        let mut app = self.inner.borrow_mut();
        let app = &mut *app;
        let performance = web_sys::window().and_then(|w| w.performance());
        let now = || performance.as_ref().map(web_sys::Performance::now);

        // Build the fixture OUTSIDE every timed span: the mesh construction is
        // the probe's scaffolding, never the number. One fixture, dropped at
        // the end of this call — the heap peak is its vertex buffer plus the
        // two GPU buffers below, ~1.1× the fixture, so a 256 MiB run peaks
        // under ~300 MiB, nowhere near the 10.7 GB RSS the 8192² row died at
        // (IDEA-250, on the 16 GB machine this probe ran on).
        //
        // The shape is `cols × 2` kept samples: two rows, so the grid's
        // triangulation is a real quad strip rather than the degenerate
        // `rows == 1` walk whose shared indices are empty. `cols` is what the
        // byte budget buys, halved for the second row, rounded down to a whole
        // vertex (36 B). `vertex_bytes` is the fixture's own `size_of_val`,
        // NOT the request — the number printed must be the one the GPU saw.
        let vertex_size = std::mem::size_of::<Vertex>();
        let cols = (bytes as usize / vertex_size / 2).max(1);
        let n = cols * 2;
        // Real extent in plan and a real up normal, so the upload is not a
        // degenerate buffer a driver could special-case: a `cols × 2` strip,
        // 10 cm between samples, facing up.
        let vertices: Vec<Vertex> = (0..n)
            .map(|i| {
                Vertex::new(
                    Vec3::new((i % cols) as f32 * 0.1, (i / cols) as f32 * 0.1, 0.0),
                    Vec3::new(0.0, 0.0, 1.0),
                    [0.62, 0.65, 0.68],
                )
            })
            .collect();
        let vertex_bytes = std::mem::size_of_val(vertices.as_slice());
        assert!(
            vertex_bytes >= bytes as usize * 9 / 10,
            "the fixture underfilled its request: {vertex_bytes} B for a {bytes} B target"
        );
        // `GridMesh::indices` is private and lazy, so no struct literal is
        // writable outside `geometry/` — a `Default` mutated field-by-field is
        // the construction this file may make, and the cache starts empty
        // exactly as `GridMesh::default()` leaves it.
        let mut grid = GridMesh::default();
        grid.vertices = vertices;
        grid.cols = cols;
        grid.rows = 2;
        grid.flipped = false;
        // The fixture discipline `bench.rs` states: a probe measuring a
        // broken fixture prints a confident wrong number. Asserted before any
        // span is timed.
        debug_assert_eq!(grid.vertices.len(), n, "the grid lost vertices");
        debug_assert_eq!(grid.triangle_count(), 2 * (cols - 1));
        debug_assert!(vertex_bytes > 0, "an empty fixture uploads nothing");

        // `create_buffer_init` of the mesh's vertex buffer — the exact call
        // `GpuMesh::upload` / `GpuMesh::upload_grid` make at the top of every
        // mesh upload (`scene.rs:262`, `scene.rs:314`). The probe measures
        // THE CALL, not a stand-in's, so the number is the one a strided
        // re-mesh pays; the buffer it creates is the measured artifact,
        // dropped with this call. `VERTEX` usage, exactly as the live path.
        let vertex_payload = bytemuck::cast_slice(&grid.vertices);
        let create_start = now();
        let created = app
            .renderer
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tool240-upload-probe-create"),
                contents: vertex_payload,
                usage: wgpu::BufferUsages::VERTEX,
            });
        let create_ms = match (create_start, now()) {
            (Some(a), Some(b)) => b - a,
            _ => f64::NAN,
        };

        // `write_buffer` into a fresh, already-resident buffer of the same
        // size — the re-upload-of-same-shape half, timed alone. The buffer is
        // created empty (its creation is not the number; the write is), the
        // fixture's vertex bytes are the payload, and the write is the span.
        // `COPY_DST` only: the buffer is a stand-in for the resident mesh a
        // real re-upload would target, never drawn.
        let staging = app.renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tool240-upload-probe-write"),
            size: vertex_bytes as u64,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let write_start = now();
        app.renderer
            .queue
            .write_buffer(&staging, 0, bytemuck::cast_slice(&grid.vertices));
        let write_ms = match (write_start, now()) {
            (Some(a), Some(b)) => b - a,
            _ => f64::NAN,
        };

        // The fixture, the measured vertex buffer and the staging buffer are
        // all dropped with this call, ending the probe's heap cost with the
        // measurement — GPU and WASM sides alike. Nothing the probe created
        // outlives it: a 256 MiB run returns to its pre-run footprint, so the
        // three sizes in sequence peak at ~1.1× one fixture, never the sum.
        drop(created);
        drop(staging);
        drop(grid);

        let obj = js_sys::Object::new();
        super::set_value(&obj, "createMs", &JsValue::from_f64(create_ms));
        super::set_value(&obj, "writeMs", &JsValue::from_f64(write_ms));
        super::set_value(&obj, "bytes", &JsValue::from_f64(vertex_bytes as f64));
        obj.into()
    }
}
