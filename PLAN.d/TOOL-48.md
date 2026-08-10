### TOOL-48 — the wrong-owner warning cannot fire, because nothing tells an agent to pass its id (filed by `TOOL-40`, 2026-08-08) — done 2026-08-08

**The evidence, measured while shipping `TOOL-40` the same day.** `done` and
`release` now warn when the claim they are finishing belongs to another agent
(`scripts/task.sh#warn_foreign_claim`), and they resolve the caller from the
three sources `claim` uses: the argument, `AURORA_AGENT`, then the one session
recorded today. In this repo, on a normal day, **all three fail**. `AGENTS.md`
and the `task-coordination` skill both spell the commands `./scripts/task.sh
done <id>` and `./scripts/task.sh release <id>` — no caller — so there is no
argument. `AURORA_AGENT` is empty (`env` showed no `AURORA` variable at all
during `TOOL-40`, the fourth such measurement after D37's three). And
`.aurora/session/` held eight stems recorded that day, so the last resort
refuses to choose by design. Resolution therefore yields nothing, and
`TOOL-40`'s rule for nothing is to stay silent. The guard is real, tested and
unreachable by the recipe every agent actually types.

**What done looks like.** The two recipes in `AGENTS.md` name the caller —
`./scripts/task.sh done <id> <your session id>`, likewise `release` — with one
clause saying why: it is what lets the tool tell "my claim" from "the id I
mistyped", and it warns rather than refuses, so a deliberate stale-claim
takeover still works. The `claim` recipe already passes the id explicitly and is
the pattern to match, including D37's reason for passing it rather than
exporting it.

**What it must not do.**

- **`AGENTS.md` is the whole file set.** `scripts/task.sh` is not yours:
  `SETUP-3` queues on it, and the warning, its help text and `session`'s hint
  already shipped under `TOOL-40`.
- **Do not make the argument sound mandatory.** It is not, and it must not
  become so (`TOOL-40`: resolution failing is a reason to say nothing, never to
  block a completion). An agent that omits it gets today's behaviour.
- **Do not restate the warning's wording** — it belongs to `scripts/task.sh` and
  rewording it must not turn a document red.
- The `task-coordination` skill's command table has the same gap and is **not**
  in this row's files: it is owned by `TOOL-10`, `TOOL-21` and `TOOL-28`, all
  done, so a row taking it would need three overlap waivers for one line. Fold
  it into the next row that legitimately owns that file instead. `AGENTS.md` is
  the half that matters: it is the one file every session reads unconditionally.

**Shipped 2026-08-08 as `AGENTS.md#Finish the claim, and name yourself`**, a
subsection at the head of "Ending a session" (before the commit recipe, which
already begins "After `done`"), plus one forward clause on the claim paragraph
so the id is kept rather than re-minted at the end.

**The brief's premise was half wrong, in the direction that made it worse.**
`AGENTS.md` did not spell `./scripts/task.sh done <id>` with no caller — it did
not spell the command *at all*, naming `done` only in prose ("`done` it", "After
`done`"). So every agent's typed recipe came from the `task-coordination` skill,
which this row may not edit, and `AGENTS.md` had no line for a caller to be
absent from. The new subsection is therefore the file's first `done`/`release`
invocation, not an amendment to one.

**Written against the parser, not the prose.** `scripts/task.sh#cmd_done` takes
the caller as a bare word anywhere among its flags (a word starting with `-` is
still a usage error, so a mistyped flag cannot become an owner), and `release`
takes it second; `scripts/task.sh#warn_foreign_claim` returns silently on an
unresolved caller and on a matching stem. Hence the two claims the text makes —
"same position `claim` takes it" and "warns and never refuses" — and hence the
paragraph saying omission is allowed, which keeps the argument optional as the
brief requires. The recipe was then run as written: this row's own completion
was `done TOOL-48 pulsation.20260808-202905-ee4`, which warned about nothing
because the stems matched. `scripts/task.sh` and the skill's command table were
not touched.

