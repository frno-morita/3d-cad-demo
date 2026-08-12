### PERF-5 — coalesce the hover pointer move to one per animation frame … done 2026-08-12

Filed 2026-08-12 by `zenith.20260812-091845-d74` from the user-ordered
**performance** evaluation, alongside `PERF-3` (shipped in that session) and
`PERF-4`.

**Evidence.**

`src/lib/components/Viewport.svelte#function onPointerMove` calls
`aurora.pointerMove(x, y)` synchronously from **every** `pointermove` event on
the not-dragging branch. Pointer events are delivered at the input device's
sampling rate, not the display's — a 500–1000 Hz mouse produces many per frame,
and the browser coalesces only what the page has not already read.

The result of that call is `App::preview`
(`crate-wasm/src/wasm_api/pointer.rs#pub fn pointer_move`), and `preview` is
read **once per frame**, by `draw_preview` inside `rebuild_overlay`. Every event
beyond the first in a frame therefore does its whole `Snapper::snap` query and
has the answer overwritten before anything renders it.

What each of those discarded calls costs, measured native with the repo's
shipped profile, after `PERF-3`:

| boxes | `Snapper::snap` per move |
| --- | --- |
| 200 | 180 µs |
| 1000 | 946 µs |

The file's own comment says this path "stays cheap while merely hovering", and
that is true — `pointer_move` returns early outside
`session::Mode::AwaitingPoint`. The expensive case is precisely the other one:
**while a drawing command is asking for a point**, which is when the user is
drawing and when latency is most visible.

**What done looks like.**

1. On the hover branch, at most one `aurora.pointerMove` per
   `requestAnimationFrame`: store the latest position, schedule once, clear the
   handle when it fires. The **last** position in a frame is the one sent, never
   an earlier one.
2. **Clicks and drags are untouched.** `pointerClick`, `gumballDragTo`,
   `marquee*` and `clearPointer` keep firing on their own events — a click that
   waited for a frame is a click that feels late, and `App::click` re-acquires
   the point itself, so it does not depend on a pending hover call having landed.
3. **No stale call after the pointer leaves or a drag begins.** A scheduled
   frame callback that fires after `onPointerLeave`, after `clearPointer`, or
   after `dragMode` became truthy must not run — that is the failure this shape
   introduces, and it would paint a rubber band from a pointer that is gone.
   Cancel on those transitions.
4. The readout stays live: `pointerMove`'s return feeds
   `AuroraState.readout`, so the status bar updates at frame rate rather than at
   event rate, which is the intended and only visible change.
5. `pnpm build:wasm:dev` then `pnpm typecheck` (`IDEA-203`), and
   `pnpm test:core` green. **No Rust test can cover this** — the file is chrome
   and `Viewport.svelte` has no runner (testing conventions: there is
   deliberately no JS test runner) — so the correctness argument lives in the
   comment beside the scheduler, stating points 2 and 3 as the rules they are.

**What it must not do.**

- **Do not move the coalescing into Rust.** `pointer_move` is a
  `#[wasm_bindgen]` entry point; throttling there would still pay the JS→WASM
  crossing per event and would put frame scheduling on the wrong side of
  invariant 6, which says the JS layer is thin chrome — and scheduling the
  *chrome's own* event delivery is exactly what chrome is for.
- **Do not use `getCoalescedEvents`.** It answers a different question (the
  points between two delivered events) and would make the path do *more* work,
  not less.
- Do not change `devicePixels`, the drag branches, or anything in
  `crate-wasm/`. One file.

**Room left (D12).** The scheduler is the seam a future *interpolated* preview
would need — drawing the band at the frame's timestamp rather than at the last
event's — so keep the stored position and the scheduling in one small helper
rather than inlined in the handler.
