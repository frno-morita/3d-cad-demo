### TOOL-82 — the filing skills still send a burned id to the waiver file … done 2026-08-11

**Evidence.** Both skills that teach minting tell the filer that a number they
do not use goes stale "until someone waives it":

- `.opencode/skill/task-proposal/SKILL.md#Row format` — "A minted number
  you end up not filing burns: `lint` lists it in its queue block today and
  reports it as `mint-stale` from tomorrow until someone waives it".
- `.opencode/skill/idea-capture/SKILL.md#Format` — "a number still
  unfiled tomorrow is an attributed gap finding until someone waives it".

Since TOOL-80 (2026-08-11) that is the wrong instruction, and wrong in the
direction that hurts: a waiver written on the mint's own day matches no finding
and is itself `stale-waiver` red, so following this advice reproduces exactly
the shape TOOL-80 removed — the burn deferred to a later, uninvolved session
(measured eight times; TOOL-70/71/72 and the row TOOL-81 are the last
instance). The right instruction is one command, available the moment the burn
happens:

```sh
./scripts/task.sh mint burn <id> <who> -- <what could not be filed, and why>
```

`task.sh` itself already says this everywhere it can (the mint confirmation,
both findings, lint's exit help). The skills are the only readers left pointing
at the waiver file, and they are the documents a filer actually has open.

**What done looks like.** Both sentences name `mint burn` instead of waiving,
in one or two lines each — the burn is recordable on the day it happens, the
reason is required, and the number is never reused (TOOL-52) — and neither
skill grows a section about it. `.aurora/waivers` still exists for real
historical overlaps and is not mentioned here.

**Must not.** Do not touch `AGENTS.md` (no filing agent reads the burn rule
there, and it says nothing about waivers today), do not edit `.aurora/waivers`,
and do not add a burn step to the *sequence* blocks: burning is the exception,
and putting it beside `mint task` would read as a routine step. Verify the
edit with `Read`, never by re-loading the skill — the Skill tool serves a copy
cached at session start (IDEA-86), so a re-load shows the pre-edit text.
