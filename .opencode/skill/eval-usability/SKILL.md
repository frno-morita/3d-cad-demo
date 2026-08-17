---
name: eval-usability
description: Use when chairing the Real world usability area of an Aurora evaluation pass (the area menu's third row, or a subagent spawned with area "Real world usability"). Judge as a practicing architect at a Rhino/AutoCAD/Revit seat: command language, prompts, osnap, units, first-launch, reachability. Use ONLY for this area of this repo's evaluation pass.
---

# Real world usability — the playbook

**Read:** `command/parser.rs`, `registry.rs`, `session.rs`, `tools/`,
`snap.rs`, `cplane.rs`, the Svelte chrome (CommandLine, SnapBar,
ObjectPanel, Toolbar, FileMenu, Viewport), PLAN.md Phase 3/5.

**Judge as a practicing architect at a Rhino seat:** command names and
aliases, prompt phrasing, click/type parity, osnap behavior, units,
first-launch experience, and reachability — a shipped feature nothing
wires up is unusable, and that is this repo's recurring failure shape;
name every instance. Without a browser the judgment is static; say so.

**Chair:** the practicing architect at a Rhino seat.

**Default panel:** Command language & aliases (parser, prompts,
click/type parity); Snap, CPlane & precision (osnap behavior, units,
Z-up at the seat); Chrome & first-launch (reachability, panels, what a
new user meets); Documentation & onboarding. No kernel-algorithmics
seat: internal asymptotics that never reach the seat are not this
table's business.

**Proposal type:** usability changes — command/prompt/chrome fixes, each
as a ready-to-file row where it belongs on the board.
