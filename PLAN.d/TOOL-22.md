### TOOL-22 — the front door still hands out a name that identifies nobody (filed by `TOOL-21`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — implemented directly in that
session: the `AGENTS.md` quickstart now mints a session id and passes it to
`claim` explicitly, and invariant 1 carries D40's converse. Not claimable; the
brief below is kept as the record. The `claim`-side validation half lives on as
`TOOL-28`.*

**The evidence is one line, and it is in the file every session begins with.**
`AGENTS.md`'s claim quickstart reads `./scripts/task.sh claim <id> me`. `me` is
not a neutral placeholder here: the `task-coordination` skill's naming section
names it explicitly among the four to avoid — *"Avoid `opencode`, `agent`, `me`,
and anything suffixed `-1` / `-a`: those are exactly the names two agents pick
independently."* So the two documents an agent starts from contradict each other
on the one field that makes ownership work.

**Which of the two wins is not a coin toss, and that is the whole point.**
`AGENTS.md` is loaded unconditionally; the skill is loaded only when an agent
decides its description matches. The contradiction therefore resolves in favour
of the wrong file by default.

**`TOOL-21` widened the gap rather than causing it.** `AGENTS.md` does not
mention `AURORA_AGENT` anywhere, and now does not mention `task.sh session`
either, so the command that mints a session id is invisible from the front door.
An agent that reads `AGENTS.md` and skips the skill claims as `me` and files
`raised-by` rows as `me` — which is exactly the failure D33 was raised for, with
the six-name vocabulary discarded on top. `TOOL-21` could not fix it: `AGENTS.md`
was not in its `files` column.

**What done looks like.**

1. The quickstart mints instead of inventing:
   `export AURORA_AGENT="$(./scripts/task.sh session corona)"`, before `next`.
2. One line saying ownership keys on the **stem**, so a claim made by a previous
   session is still reachable — that is the property that makes the suffix safe
   to adopt, and an agent who does not know it will not adopt it.
3. No occurrence of `me` as an agent name survives.

**What it must not do.**

- **Do not restate the skill's naming section.** `AGENTS.md` pointing at the
  skill is deliberate. The counter-example is D18's reporting duty, which had to
  be moved *out* of a skill precisely because stating a rule in two places let
  both copies rot independently — copying the vocabulary back in would recreate
  that shape in the other direction.
- **Do not touch "Report the queue, every session".** It is about `ideas.tsv`
  and not about names, and it is load-bearing for D18.
- **Do not widen into a general `AGENTS.md` edit.** This row is the first to
  declare that file; it settles that `AGENTS.md` is nameable at all, which
  `PLAN.md` under D32 deliberately is not. Keeping the first claim narrow is what
  makes the second one safe.

