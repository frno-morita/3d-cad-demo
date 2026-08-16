### TOOL-298 -- Convert 32 D24-frozen line-number citations in PLAN.d/TOOL-286..296.md to file#anchor form -- third recurrence of the IDEA-256 class; citations leg is RED on the integration tip and every done gate, including the wave-0 head rows' own, fails on these briefs until converted

Filed by panel on 2026-08-16 via `task.sh file` (TOOL-98).

**The evidence.** `./scripts/check_citations.sh` on the integration tip
prints 32 `frozen` findings, all in the Innovation pass's briefs
(2026-08-16, commit 54f9af3): TOOL-286 (2), 287 (5), 288 (3), 289 (3),
290 (1), 291 (9), 292 (1), 293 (3), 294 (4), 296 (1). This is the third
recurrence of the IDEA-256 class: TOOL-205..211's 21 findings forced 9
completions on 2026-08-14; TOOL-254/256/257's 4 forced 5 on 2026-08-15.
Every wave-0 head row's own brief (289, 291, 292, 288) is on the list, so
the first session to finish any of them hits a red citations leg whose
findings live in briefs it does not own -- fix 32 lines in ten files, or
become FORCED row #20.

**What done looks like.** `./scripts/check_citations.sh` prints 0 findings;
the ten briefs carry the same content with `file#anchor` citations (D24:
cite the enclosing item (file-path-plus-anchor, e.g. `crate/src/persist/wire.rs#fn put_arena`) -- or the file alone when
the target is a module header; two locations want two anchors, not one
citation carrying two line numbers). `task.sh done` passes all four legs.

**What it must not do.** Touch ONLY the citation form. Do not re-scope,
re-argue or edit the design content of the ten briefs -- the panel
corrections recorded in the 2026-08-16 innovation session log (TOOL-294's
single-feature slice, PersistentName diff keying, the wall-shaped QTO
defect) are load-bearing and this row exists to preserve them, not
re-litigate them. Do not touch `scripts/check_citations.sh` -- fix the
citation, not the checker. Do not touch PLAN.d/TOOL-295.md or 297.md
(they are not on the findings list).

**The extension it leaves room for (D12).** None -- this is a mechanical
conversion. The systemic fix that closes the class at filing time is
TOOL-299, a separate row; this row owes it nothing.
