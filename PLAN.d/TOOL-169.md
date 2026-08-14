### TOOL-169 -- Panel/committee flow for the Performance, Future-proofing, Architect-usability, Orchestration and Innovation evaluation areas: evaluate returns a diagnosis brief + area-appropriate panel angles, the invoking session asks the multiple:true picker and convenes general members in parallel, mirroring Board-refinement and Stats-analysis (areas keep distinct member rosters -- e.g. no usability seat on the Performance panel) ... done 2026-08-14

Filed by alpenglow on 2026-08-14 via `task.sh file` (TOOL-98), on a direct
user order in the run-mode menu answer: the Board-refinement and
Stats-analysis panel passes "worked very well to have a committee argue from
different perspectives" -- extend the same flow to the other five areas,
each with a committee appropriate to it.

**The evidence.** Before this change, `.opencode/run-mode.md` step 3 carried
the panel flow as two area-specific exceptions ("Board refinement / product
roadmap area -- this area is a panel, not a single report", "Orchestration
stats analysis area -- the same panel flow"), while step 3's opening told
the session to ask the `evaluate` subagent "to return the full report" for
every other area. `.opencode/agent/evaluate.md` step 4 shaped Verdict /
Findings / Risks / Recommendations for General, Performance, Usability,
Orchestration-pipeline and Innovation, with "Board refinement area only" and
"Orchestration stats analysis area only" bullets exempting those two. So the
identical deliberation machinery existed twice by exception and five areas
returned single-author reports the user had seen improve under committee
challenge. Also noted while editing: `.opencode/command/evaluate.md` said
"the six fixed rows" for a seven-row area menu (drift from when row 7 was
added).

**What done looks like.** All seven areas run the same flow: `evaluate`
chairs the area and returns a structured brief (diagnosis, proposals,
recommended panel of three to five angles); the invoking session relays it,
asks the `multiple: true` picker over angles + proposals, convenes one
`general` subagent per chosen angle in parallel, and synthesises. Each area
names its chair and its default panel roster in `evaluate.md`'s per-area
playbook, composed for the area (Performance seats kernel-algorithmics,
renderer/boundary, scale/memory, measurement -- and no usability seat;
Usability seats command-language, snap/CPlane, chrome/first-launch,
docs/onboarding -- and no kernel-algorithmics seat; Innovation, General,
Board-refinement and Stats keep/name their own). The stats area's
pricing-premise question survives as the only area-specific addition.
`command/evaluate.md` says seven rows and "chair that area's panel".

**What it must not do.** Touch no Rust, no scripts, no `plugins/` -- the
flow is instructions only, and the run-mode-menu plugin injects the trigger
regardless. Keep the `evaluate` agent single-chair: panel members are
`general` subagents so several deliberate at once. Keep the read-only
discipline for every member (no claims, no edits, no filings). Keep the
Innovation area's five-part proposal shape and size floor, the Board
refinement proposal taxonomy, and the stats area's tooling/ritual/habit
classification -- the change generalises the deliberation, not the
proposals. Do not pin a model (TOOL-122 inheritance stands).

**The extension it leaves room for (D12).** Not applicable in the
breaking-change sense: this is prompt/documentation flow, no interface
freezes. The generic shape is itself the future-proofing -- an eighth area
added later writes one playbook bullet (chair, reads, default roster,
proposal type) and inherits the whole flow, which is exactly how
Stats-analysis was absorbed when it arrived.
