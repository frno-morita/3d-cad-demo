### TOOL-337 -- Re-derive retained_import_bytes's grid term on the post-TOOL-242 model: dem.rs:541-577's 'grid x3 (clone per push)' prose still cites D88's pre-Arc clone measurement; restate in distinct-grids terms and assert the x3 still bounds the import's own + next record (comment-accurate, not code-changing)

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Performance & scale seat of the 2026-08-16 General evaluation panel.

**The evidence.** `retained_import_bytes` (crate/src/persist/import/dem.rs:541-577)
prices "grid x3 — the elevation `Vec<f64>` plus ~2 undo records", citing D88's
"32 MB/push" clone measurement. TOOL-242 (landed 2026-08-15) put the elevation
grid behind an `Arc` in the snapshot (crate/src/command/history.rs:195-219), so
an unchanged grid costs zero per push and a distinct one costs one grid — the
x3 is now a coincidence of "1 working + ~2 distinct", not "1 + 2 clones". The
arithmetic happens to land the same for the import case; the reasoning does not
generalise to the edit-sequence case (the hole TOOL-326's byte gate closes).
The 2026-08-16 General evaluation's chair repeated the stale model in its
diagnosis one day after it stopped being true — the comment is actively
teaching the wrong model.

**What done looks like.** The prose at dem.rs:541-577 is restated in
distinct-grids terms (post-Arc accounting), asserts that x3 still bounds the
import's own grid plus its next record with the reasoning stated, and names
TOOL-326's ring gate as the owner of the cumulative-edit case. Comment and any
doc-test prose only; the formula's behaviour is unchanged (the panel verified
it still bounds correctly for the import path).

**What it must not do.** Do not change the formula's numbers or the backstop's
refusal threshold — this is comment accuracy, verified against the code, not a
re-pricing (a re-pricing would be its own row with measurement). The budget
constants' eventual home is TOOL-317's PlatformBudget (the dep): write the
prose so the constant's move does not stale it again.

**The extension it leaves room for (D12).** PlatformBudget's from_address_space
constructor (TOOL-315) is the named extension — the prose should point at the
budget type as the source of truth, not restate a number.
