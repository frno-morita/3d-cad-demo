### TOOL-224 -- First-run orientation hint over the seeded scene: the seed STAYS (D44 -- the starter scene is content the host gate and visual baselines read), but on first launch the list is not empty so the ObjectPanel empty-state copy is never seen. A dismissible one-line hint naming the three demo shapes and pointing at the command line, dismissed on first command submitted, dismissal persisted in the document store so a restored boot never shows it (eval panel 2026-08-14, usability T-N2) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The seed scene is load-bearing (objects.rs:70-81, D44: content, host-gate constants, visual/perf baselines; conditional on boot-not-restore). First launch therefore shows three unexplained boxes and a 'Type a command' prompt; the ObjectPanel empty-state onboarding copy (ObjectPanel.svelte:261-263) is never seen precisely because the list is NOT empty. The viewport hint line (Viewport.svelte:547-556) does the heavy lifting today.

**What done looks like.** A dismissible one-line first-run hint over the viewport names the three demo shapes and points at the command line ('Type a command -- try Line'); dismissed on first command submitted or explicit dismiss; dismissal persisted (document store or localStorage -- claimer picks, says which) so a restored boot never re-shows it.

**What it must not do.** The seed STAYS (D44). No multi-step tour, no modal onboarding -- one line, dismissible.

**The extension it leaves room for (D12).** The dismissal-persistence seam is the same one any future what's-new or hint surface needs.
