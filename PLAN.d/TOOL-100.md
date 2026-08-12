# TOOL-100: Enforce end-of-run question — done 2026-08-12

## Problem

The end-of-run menu (`exit / do fixes / something else`) is supposed to appear after **every** session, not just normal task runs. But agents routinely bypass it — especially after evaluation passes or when the user has typed a custom instruction. The sign-off line (`Done for now 🎉...`) gets emitted before the user chooses, which violates the rule that "a menu is open" = no sign-off.

## Specific gaps

1. After an **evaluation pass**, the report gets relayed, but the question sometimes gets skipped if the agent decides the user "probably wants to exit".
2. After **"Do now" work** (converting evaluation recommendations into board tasks), the agent signs off instead of asking.
3. When the user types a **custom answer** to the run-mode menu (e.g., "What were the most recently filed tasks?"), the agent answers the question but never returns to the menu flow to ask "Exit or continue?"
4. The sign-off emoji (`🎉`) is requested by the user, but the rule says it must be the **last action**. Presenting a question after it would make it not the last action.

## Changes

Rewrite the "End-of-run menus" section in `.opencode/run-mode.md` to:

1. State explicitly: **the question tool is the ONLY valid way to end a session**. No bare text report + sign-off is allowed.
2. Move the sign-off to a **branch inside the Exit option only** — it is not the default close.
3. Add a guard: if the agent has already signed off, it MUST NOT present a question after. (Conversely: if presenting a question, do not sign off.)
4. Clarify that the **"Do now" branch from evaluation passes leads to a normal task claim**, which itself ends with the normal-run menu — so the sign-off is deferred two menus deep.
5. Add a fallback: if the agent genuinely cannot present the question (tool failure, etc.), it must say "I should ask you to exit or continue, but I cannot. Please type `exit` or tell me what's next." — and NOT sign off.

## Done when

- [ ] `run-mode.md` says "the session ends with a question, never a bare sign-off"
- [ ] The sign-off line is moved inside the Exit branch description
- [ ] A bypass guard is added (no sign-off before a question, no question after a sign-off)
- [ ] `./scripts/task.sh lint` is clean
