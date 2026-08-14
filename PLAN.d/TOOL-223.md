### TOOL-223 -- Typed one-shot osnap overrides at point prompts: end/mid/cen/near answered at a point prompt arm that SnapKind for the NEXT PICK ONLY -- the highest-frequency typed input in Rhino after coordinates. The acquisition layer is built for it: SnapKindSet is per-acquisition (acquire.rs:241), SnapKind covers End/Mid/Center/Quadrant/Perpendicular/Tangent/Near (snap.rs:222-246), and the keyword-answer path (session.rs:978-988) already resolves typed words at prompts. Without it the persistent SnapBar toggles are the only route and every precise pick is a mouse-precision exercise the command language exists to replace (eval panel 2026-08-14, usability T3) ... done 2026-08-14

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** In practice, typed one-shot snaps (end/mid/cen/near for the next pick only) are the highest-frequency typed input in Rhino after coordinates. Aurora's SnapKind covers End/Mid/Center/Quadrant/Perpendicular/Tangent/Near (snap.rs:222-246); SnapKindSet is per-acquisition (acquire.rs:241; tests set it per-run at 1395-1397); the keyword-answer path resolves typed words at prompts (session.rs:978-988). Today the persistent SnapBar toggles are the ONLY route, so every precise pick is a mouse-precision exercise the command language exists to replace.

**What done looks like.** At any point prompt, answering `end`/`mid`/`cen`/`near` (and the documented set) arms exactly that SnapKind for the next pick only, then the persistent set resumes; the prompt acknowledges the armed override. Tests pin the one-shot semantics (armed, consumed, restored).

**What it must not do.** Does not change the persistent SnapBar set or its chrome. Does not alter the snap-outranks-Ortho precedence (acquire.rs:29-39). One-shot only -- a `!`-sticky or toggle-in-prompt form is a later, separate decision.

**The extension it leaves room for (D12).** The per-pick arming mechanism is the seam for typed filters generally (a future `.x`/`.xy` point filter family, Rhino's own next tier).
