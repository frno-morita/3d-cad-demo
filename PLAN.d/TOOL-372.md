### TOOL-372 -- Site toolbar group: Contour/Drape/ContourLabel/Section buttons with disabled-reason gating, the Transform-group pattern -- the terrain verbs are typed-only today and the TOOL-365 seed gives them a first-load subject (usability eval P6, user-ordered 2026-08-16)

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `Contour`, `Drape`, `ContourLabel`, `Section` are
registered, typed-only verbs — no click affordance
(`src/lib/components/Toolbar.svelte` has Draw/Modify/Transform groups only;
2026-08-16 usability evaluation, diagnosis 4). Since TOOL-365 the default
document opens with a terrain Site, so the group's subject exists on first
load; TOOL-374 adds the import-your-own route.

**What done looks like.** A fourth button group in the toolbar — the table
at the top of `Toolbar.svelte` is built to take one line per tool — with
disabled-with-reason gating exactly as the Transform group does it (no
terrain -> the NoTerrain sentence as the title).

**What it must not do.** No new commands, no Rust: these verbs exist. Do
not enable buttons the current selection/document cannot serve — the
honest-disable pattern is the point.

**The extension it leaves room for (D12).** SiteLocation and Level join the
group when their click flows exist; the group is the fixed home.
