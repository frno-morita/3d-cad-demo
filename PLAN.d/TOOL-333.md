### TOOL-333 -- Surface-snap discoverability: name the place-on-terrain mode in the first-run hint or a SnapBar empty-state note -- the Surf toggle (state.svelte.ts:199) is deliberately off by default (snap.rs:419-426), so a user who wants to drape onto terrain may never learn the mode exists

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Architect-seat usability member of the 2026-08-16 General evaluation panel.
This is the only truthful residue of the evaluation's withdrawn P3 (the wiring
itself landed with TOOL-141/171 — verified end-to-end by two panel seats).

**The evidence.** SnapKind::Surface is fully wired (kernel crate/src/snap.rs:289,
boundary pointer.rs:1430-1445, chrome state.svelte.ts:199) but DEFAULT-off by
design (snap.rs:419-427: armed, it captures every free click over terrain). The
whole of its discoverability is a "Surf" label and a one-line tooltip. A user
who wants to drape a road onto terrain may never learn the mode exists — a
working-but-undiscoverable feature, the recoverable-but-real class the
usability panel ranked #3.

**What done looks like.** The place-on-terrain mode is NAMED where a first-hour
user will meet it: in the first-run hint (Viewport.svelte:548-563) when a Site
exists in the document, or as a SnapBar empty-state/contextual note — e.g. when
the document has terrain and Surface is off, the bar hints it once. Chrome
only; the default-off design decision stands untouched.

**What it must not do.** Do not arm Surface by default, and do not grey the
toggle (the panel judged both worse than the status quo). Do not add per-frame
JS/WASM traffic. Keep the hint dismissible and quiet — one note, not a tour.

**The extension it leaves room for (D12).** None — a discoverability note; the
simpler design wins.
