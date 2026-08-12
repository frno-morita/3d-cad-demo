### TOOL-113 — Retire two stale doc comments that describe the pre-PERF-4 overlay key shape

**Evidence.**
`PERF-4` split the overlay key from one key over five producers into two keys (one for three producers, one for two). Two doc comments still describe the old shape:
- `crate/src/model/document.rs:662` cites `App::overlay_key`, a function that no longer exists, as the motivating consumer of `document_revision`
- `crate/src/geometry/overlay.rs:120` opens `OverlayKey` with "Everything the five overlay producers read"

Neither file is `PERF-4`-owned, and neither is an anchored citation `check_citations.sh` gates, so the done gate cannot see them.

**What done looks like.**
- `document.rs:662` replaces the `App::overlay_key` reference with the actual consumer(s) of `document_revision` today (or removes the clause if none matches)
- `overlay.rs:120` replaces "five" with the correct count and names the split (e.g. "The three primary overlay producers read")

**What it must not do.**
- Change the `OverlayKey` implementation, the split logic, or any runtime behaviour
- Re-introduce the old single-key shape

**Extension it leaves room for.**
None.
