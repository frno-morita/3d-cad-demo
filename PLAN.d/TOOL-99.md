# TOOL-99: Update run-mode.md model eligibility — done 2026-08-12

## Problem

`run-mode.md` currently restricts the **Recurring ideas pass** and **Evaluation pass** to "Fable-family models only". The current agent (`moonshotai/Kimi-K2.6`) is capable of running both passes but is blocked by this wording. Per user request, the eligibility should be expanded to include `moonshotai/Kimi-K2.6` and `Kimi 3` alongside Fable-family models.

## Changes

Edit `.opencode/run-mode.md` in three places:

1. **Menu option 2** (line ~42): change `(D42/D55: user-ordered, Fable-family model only)` to `(D42/D55: user-ordered, Fable-family, moonshotai/Kimi-K2.6, or Kimi 3)`.

2. **Menu option 3** (line ~43): change `(Fable):` to `(Fable, moonshotai/Kimi-K2.6, or Kimi 3):`.

3. **Ideas-pass eligibility paragraph** (line ~55): change `D55 gates this pass to Fable-family models. If your system prompt names a Fable-family model, read` to `D55 gates this pass to Fable-family, moonshotai/Kimi-K2.6, and Kimi 3 models. If your system prompt names one of these models, read`.

4. **Evaluation-pass description** (line ~60): change `the analysis on the Fable-pinned agent:` to `the analysis on a Fable, moonshotai/Kimi-K2.6, or Kimi 3 agent:`.

## Done when

- [ ] `run-mode.md` lists all three model families as eligible
- [ ] `./scripts/task.sh lint` is clean
