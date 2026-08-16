### TOOL-328 -- Overlap lint leg: a PLAN.md-only overlap between two decision-entry rows orders nothing (TOOL-300 blocked behind TOOL-288 on one file, two disjoint append-only sections) -- exempt D-entry appends or order by anchor, not path ... done 2026-08-16

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Delivery & board integrity seat of the 2026-08-16 General evaluation panel.

**The evidence.** TOOL-300's row carries dep TOOL-288; PLAN.d/TOOL-300.md:3-4
gives the reason: "Depends on TOOL-288 because both touch PLAN.md (the lint
overlap leg ordered it)." The overlap is one file, two disjoint append-only
sections (300 promotes IDEA-234 into a D-entry + a pins-file header sentence;
288 adds a paper-frame D-entry) — the leg sees paths, not sections, and
manufactured a semantically empty edge. Measured consequence: `status` showed
TOOL-300 `blocked waiting on: TOOL-288`, and TOOL-316 (wgpu wasm64 watch)
blocked behind 300 — one false edge idling two rows behind a decision row that
is itself available. This is the second measured instance of the class (the
pathspec era's D45/D54/D56/D59 history is the first); every D-entry row touches
PLAN.md, so the leg will keep minting phantom deps until it sees sections.

**What done looks like.** The overlap leg in scripts/task.sh no longer raises a
finding for a pair of rows whose ONLY shared file is PLAN.md when both rows'
PLAN.md edits are append-only (new `###` sections / D-log entries) — e.g. by
exempting PLAN.md appends, or by ordering on the brief's named anchor rather
than the path. A regression test (or the leg's existing selftest shape) covers
the TOOL-300/288 shape: two rows, PLAN.md-only overlap, no dep required. Real
PLAN.md section edits (two rows rewriting the SAME existing section) must still
order.

**What it must not do.** Do not weaken the leg for any other file — the
path-overlap rule is the board's one real protection against two agents in one
file. Do not hand-delete the TOOL-300->288 edge as part of this row; the
delivery seat's ranking is: do TOOL-288 first (unblocks honestly), split
300a/300b as fallback, hand-delete never. If the leg change lands while
300->288 still exists, the edge stays until its owner removes it — this row
stops the leg minting NEW phantom edges; it does not rewrite history.

**The extension it leaves room for (D12).** None — a lint-rule narrowing; the
simpler design wins.
