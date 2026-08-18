### TOOL-326 -- Gate the undo ring on retained heightfield bytes: History::push consults a PlatformBudget byte budget beside the 65-count cap, consuming History::heightfield_bytes() (history.rs:338, currently caller-less), dropping oldest distinct grids first with a typed notice when terrain history truncates … done 2026-08-18

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Performance & scale seat of the 2026-08-16 General evaluation panel.

**The evidence.** `History::push` (crate/src/command/history.rs:269-278) caps on
*count* only (`DEFAULT_CAPACITY = 64`, history.rs:219) — never bytes.
`History::heightfield_bytes()` (history.rs:338) is documented as "the measure,
not a gate" (history.rs:332-337) and a grep confirms **no caller exists outside
history.rs**. The exposed path: successive *distinct* terrain edits (re-imports,
rigid `try_transform`s — each rebuilds a grid, history.rs:205-210) accumulate up
to 65 x per-edit grid bytes with nothing summing them. At 2048^2 (32 MB/grid,
the D88-measured unit) that is ~2.1 GB worst-case; at 4096^2, 8.4 GB — against
a ~2-3.5 GB tab ceiling (crate/src/kernel/tess.rs:933-934). The TOOL-213 import
backstop (objects.rs:1108-1124) prices only ~2 undo records per import
(dem.rs:541-577), so it never sees an edit sequence. Reachable through ordinary
command use; when it fires the tab dies with no refusal sentence — the failure
mode TOOL-213's brief calls the whole point of refusing early.

**What done looks like.** `History::push` (or the command runner's record path)
consults a byte budget drawn from PlatformBudget (TOOL-317) beside the count
cap, consuming `heightfield_bytes()`. On overflow it drops the oldest *distinct*
grids first (post-TOOL-242 the grids are Arc-shared; dropping one record's Arc
may free nothing — the accounting must follow distinct grids), and surfaces a
typed notice when terrain history is truncated so the user learns undo depth
shrank. A host test drives the ring past the budget with synthetic grids and
asserts both the eviction order and the notice.

**What it must not do.** The budget constant must come from TOOL-317's
PlatformBudget, not a fifth scattered constant — that is the dep. Do not change
the 65-count cap semantics for non-terrain records; the byte gate is additive.
Do not re-price the import backstop (TOOL-337 owns the prose re-derivation;
TOOL-318 owns the multi-Site sum). Undo must remain snapshot-clean (invariant
7) — eviction drops whole records, never partially shared state.

**The extension it leaves room for (D12).** PlatformBudget's constructor set
(wasm32_default today; from_address_space recorded, TOOL-315) is the named
extension — a memory64 budget should re-derive this gate's ceiling with no
edit here.
