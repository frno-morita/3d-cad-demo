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

use wasm_bindgen::prelude::*;

use super::app::Aurora;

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
}
"#;

#[wasm_bindgen]
impl Aurora {
    /// Zero the perf counters. The `/perf` page resets before a measurement
    /// run so the numbers describe the run, not the session so far.
    #[wasm_bindgen(js_name = perfReset)]
    pub fn perf_reset(&self) {
        let mut app = self.inner.borrow_mut();
        app.perf = super::perf::PerfProbe::new();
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
        obj.into()
    }
}
