### TOOL-381 -- Discover the eval-* skills: the loader must actually see .opencode/skill/eval-*/SKILL.md, or TOOL-378's split ships playbooks no evaluate agent can load

Filed by twilight on 2026-08-17 via `task.sh file` (TOOL-98), in the same
session that shipped TOOL-378.

**The evidence.** TOOL-378 created eight skills at
`.opencode/skill/eval-*/SKILL.md` and taught `.opencode/agent/evaluate.md`
to say "load its skill now". But opencode's skill loader must be able to
find them: `opencode.json` currently carries no `skills.paths` entry, and
in the TOOL-378 session's own system context the available-skills list
named exactly the three pre-existing skills (idea-capture,
task-coordination, task-proposal) — i.e. whatever mechanism surfaced those
three must also surface the eight new ones, or `evaluate.md` instructs a
load that resolves to nothing. The split's entire mechanism is "load on
area choice"; an undiscoverable skill is the failure mode TOOL-61's
"verify with Read, never by re-loading" warning is the smaller cousin of.
First step is diagnosis, not assumption: read opencode's skill-resolution
docs (https://opencode.ai/config.json, the customize-opencode skill's
"Skills" section) and determine whether `.opencode/skill/` (singular) is
auto-scanned or must be named in `skills.paths`.

**What done looks like.** A fresh opencode session in this repo lists the
eight `eval-*` skills among its available skills (verifiable by the
session's own system context or a trivial probe), and the evaluate agent's
"load its skill now" instruction therefore resolves. If that requires an
explicit `skills.paths` entry in `opencode.json`, it is added and the
restart caveat recorded in the commit message; if the singular directory
is already auto-scanned, this row closes with the evidence and no config
change.

**What it must not do.** Must not rename the directory to fit a guessed
convention (TOOL-378 chose `.opencode/skill/` to match the three existing
skills). Must not move the playbooks back into the agent file as a
workaround — that reverts TOOL-378. Must not touch the playbook content;
this row is discovery plumbing only.

**The extension it leaves room for (D12).** None — loader wiring. If
opencode later auto-discovers, a `skills.paths` entry is harmless
duplication, not a breaking change.

---

**Resolution (twilight.20260817-072816-6a8, done 2026-08-17): no config
change needed.** Evidence, per the "close with the evidence" route above:

1. The three pre-existing skills (`idea-capture`, `task-coordination`,
   `task-proposal`) live at `.opencode/skill/<name>/SKILL.md` and WERE
   discovered by this session's loader — with NO `skills.paths` in any
   historical `opencode.json` (verified `git log -- opencode.json`: the key
   has never existed). So `.opencode/skill/` (singular) is auto-scanned.
2. The eight new `eval-*` skills sit at the IDENTICAL path pattern with the
   IDENTICAL required-frontmatter shape (`name:` == folder, `description:`
   present — verified for all eleven directories).
3. They were absent from THIS session's available-skills list only because
   the session started at 07:28 and TOOL-378 landed at 75745fe mid-session;
   the loader is startup-cached (customize-opencode skill: "loaded once when
   opencode starts and is not hot-reloaded"). The same caching is exactly
   what TOOL-61's "verify with Read, never by re-loading" warning records.

So the new skills are discoverable on the next opencode start, and adding
`skills.paths` would be the unverified workaround this row forbids. The one
thing this session cannot prove is the next start's live list — if a fresh
session does NOT list the eval-* skills, THAT is a real discovery failure
and this row should be re-opened with the fresh-session evidence.
