### TOOL-122 — Remove the hardcoded model pin from the evaluate agent

**Evidence.** `.opencode/agent/evaluate.md` frontmatter pinned
`model: anthropic/claude-fable-5` (the `model:` key, since removed).
The trigger: a session running on `moonshotai/Kimi-K3` opened the run-mode menu,
chose "Evaluation pass → General evaluation", and would have spawned a Fable
subagent — the pin silently overrides whatever model the user launched with.

Two findings decided the design (gathered 2026-08-13):

1. **The fix is deletion, not a plugin.** The official opencode agents docs
   (https://opencode.ai/docs/agents/, "Model") state: *"If you don't specify a
   model, primary agents use the model globally configured while subagents will
   use the model of the primary agent that invoked the subagent."* Removing the
   pin makes `evaluate` inherit the invoking session's model — exactly the
   requested behaviour, with zero new mechanism.

2. **The conditional-plugin alternative does not exist.** The plugin docs
   (https://opencode.ai/docs/plugins/) document this hook surface and no more:
   `event`, `command.executed`, `tool.execute.before/after`, `shell.env`,
   `permission.asked/replied`, `experimental.session.compacting`. There is no
   `chat.params` / `chat.messages` / spawn hook that exposes or mutates the
   subagent's model. `tool.execute.before` on the `task` tool fires *after* the
   subagent (and its model) are already resolved, so it cannot redirect the
   model either. The `chat.params`/`chat.headers` names in the
   customize-opencode skill's hook list are aspirational, not shipped in
   v1.18.16. So "make non-Claude sessions ask Kimi-K3 via a plugin" is not
   buildable today; inheritance is the only correct lever.

**Scope correction.** The original draft of this row also listed
`.opencode/command/ideas-pass.md`. That file's `model: anthropic/claude-fable-5`
(ideas-pass.md:5) is **D55-mandated** (PLAN.md:286): ideas-queue triage runs
*only* on a Fable-family model, and run-mode.md:56 deliberately widened the
gate to also admit `moonshotai/Kimi-K2.6` and Kimi 3. The pin there is the
enforcement mechanism for a recorded user decision, not an oversight. It is
**out of scope** and must not be touched.

**What done looks like.**

- `.opencode/agent/evaluate.md`: the `model: anthropic/claude-fable-5` line is
  removed, and the `description` no longer says "Fable-pinned". The subagent now
  inherits the invoking session's model.
- `.opencode/run-mode.md`: the menu/description text that names the evaluate
  agent as "Fable" or "Fable-pinned" is updated to describe model inheritance
  (evaluation runs on the session's own model).
- `.opencode/command/ideas-pass.md`: **unchanged** (D55).
- `opencode.json` / global config: **unchanged** — neither pins a model today,
  so inheritance is what makes the session's interactively-chosen model flow
  through. No config edit needed.

**What it must not do.** Do not touch `ideas-pass.md` (D55). Do not add a
dependency, a plugin, or a config `model:` — the whole point is that *no* pin
yields the correct behaviour. Do not change the evaluation methodology, the
permission block, or `mode: all` — only the model line and the prose that
describes it. Do not widen D55's gate or relitigate it.

**Verification.** `pnpm typecheck` is unaffected (no `.svelte`/`.ts` change).
There is no build artefact for a markdown agent frontmatter; correctness is by
inspection: `evaluate.md` frontmatter parses (still valid YAML, still has
`mode: all` and the permission block) and names no `model`. Confirm with
`rg -n "model:" .opencode/agent/evaluate.md` returning nothing.

**Extension (D12).** None forced. Inheritance is the conservative choice: it
removes a hardcoded value rather than adding a mechanism, and if opencode later
ships a documented model-selection hook, adopting it is additive, not a breaking
change. The ideas-pass D55 gate is the one place a deliberate pin remains, and
it is untouched.
