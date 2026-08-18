### TOOL-429 -- Record the presentation/headless rendering programme in PLAN.md: Phase 8 + D101 (high viewport ambition; three.js-shape rejected; SLAM repo external, D91 direction; headless honed here)

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered, and claimed by the filing session itself: the PLAN.md
amendment is a shared-file edit, which TOOL-247 puts under claim
discipline -- this row IS that claim, and the programme rows
(TOOL-430..435) ride its finishing commit as path-disjoint new filings.

**The evidence.** The user set the long-term rendering scope on 2026-08-18
(this session, following glacier.20260817-194528-0c0's "three.js rendering
gap" Q&A): HIGH viewport ambition, snapshot + named views + materials +
environment tiers, a native headless renderer, and a separate real-time
SLAM repo consuming Aurora downstream. No citeable record of that scope
exists: PLAN.md's phase list stops at Phase 7, the decision log at D99,
and the look chain TOOL-409..416 was filed without the long-term frame --
so the next session that asks "should Aurora render like three.js" starts
the litigation over from zero.

**What done looks like.** PLAN.md carries, in one commit with the six
programme rows: (1) a `### Phase 8 -- Presentation rendering + headless
service` section under `## Features`, stating the tiers in board order
(the live look chain TOOL-409..416, then TOOL-430 snapshot / TOOL-431
named views, then TOOL-432 materials / TOOL-434 environment, TOOL-433
native headless, TOOL-435 SLAM contract) with the render-queue
composition (430 x 431) named; (2) a decision-log entry **D101**
recording the scope: high ambition on the existing pass architecture;
the three.js shape (general-purpose JS-driven scene graph) rejected on
invariant 6, permanently; the SLAM repo external with D91's dependency
direction (external repo -> this repo); headless honed in-repo because
wgpu-native is a cargo-only dependency (D22-clean, unlike D91's browser
driver). (3) The `Last updated:` line bumped. Nothing else in PLAN.md
moves.

**What it must not do.** No source edits -- this claim owns PLAN.md only.
"You are here" stays count-free (D41). The section does not restate the
rows' briefs (D42: the brief is the design record; the phase section is
orientation and pointers). It does not reorder or re-scope the live look
chain (TOOL-411 is mid-programme; its briefs stand). PLAN.md's append
posture is what TOOL-328 exempted from overlap ordering -- keep the edit
append-shaped: new section, new table row, no rewrites of neighbouring
prose.

**The extension it leaves room for (D12).** Phase 8 is the named home for
the follow-on presentation rows already visible from here: the batch
render queue (430's and 431's shared extension), the display-modes
rename `PLAN.d/1.4.md` reserves, and the build rows TOOL-435's accepted
contract will file. Each lands as a row under this phase rather than a
re-litigation of scope.
