### TOOL-59 — the evaluation pass gains an Innovation area (user-ordered 2026-08-09) — done 2026-08-09

**Evidence.** User order, given through the run-mode menu's custom answer on
2026-08-09: add an evaluation sub-routine for **Innovation**, where the agent
sits as an industry-leading architect of kernels for architectural 3D
modelling/rendering software (and the software around them) and returns
actionable ideas for making Aurora genuinely ground-breaking — each one
**substantial enough to warrant a task row or a roadmap entry**, never small
polish. The evaluation pass today has four fixed areas
(`.opencode/agent/evaluate.md#Area choice`, mirrored in
`.opencode/run-mode.md` and `.opencode/command/evaluate.md`), none of which is
forward-looking: all four judge what exists.

**What done looks like.** Both area menus (agent step 2, run-mode evaluation
flow) list `Innovation` as row 5; the `/evaluate` command's "four fixed rows"
wording follows; the agent gains an Innovation playbook in step 3 (what to
read, the chair to sit in, the size floor: task-row-or-roadmap material only,
three to six proposals argued beat a dozen sketches, D-numbers are prior art
that must be named when a closed decision is re-opened) and an
Innovation-specific report shape in step 4 (Findings become Proposals, each
carrying idea / competitor behaviour beaten / architectural fit incl. the
invariants and D12's named extension point / first shippable slice as a
ready-to-file row / cost incl. the dep rules); the agent frontmatter
description and run-mode's option-3 blurb name the new area; the
end-of-evaluation "Do now" rule says what Do-now means after an Innovation
pass (file accepted proposals as rows/roadmap entries — never build one in
that session). Config loads once at startup, so the area is live from the next
opencode session.

**Must not.** The evaluate agent stays read-only: proposals are text in the
report; filing them is a normal session's work under `task-proposal`, never
the evaluate agent's. No menu text moves into
`.opencode/plugins/run-mode-menu.ts` — the plugin injects only the trigger
message and stays menu-free by design. The Fable pin and the D22/no-new-deps
discipline are unchanged; an Innovation proposal that needs a dependency says
so and leaves the decision to the user. The area list stays open-ended (the
question tool's custom row), so a sixth area later is the same three-file
touch, not a schema change.

