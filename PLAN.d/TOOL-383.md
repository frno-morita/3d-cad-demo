### TOOL-383 -- Record the agent duty to remove its own /tmp and opencode-temp scratch files before reporting (one line in AGENTS.md's finishing ritual); opencode.json keeps no blanket allow so rm still prompts -- this is the duty, not a permission … done 2026-08-17 (`zephyr.20260817-082328-ad4`)

Filed by zephyr.20260817-080419-200 on 2026-08-17 via `task.sh file` (TOOL-98).
Raised at the user's direction during TOOL-382.

**The evidence.** A session that writes scratch files outside the repo
(`sed -n '…' PLAN.md > /tmp/block.md`, `cp PLAN.md /tmp/PLAN.bak`, extraction
staging under the opencode temp dir) leaves them behind when it ends — nothing
reclaims them. The repo's own `/tmp` on 2026-08-17 held a pile of prior
sessions' leavings (`selftest-run1..5.log`, `f9a-perf/`, `scratch321/`,
`oldblock.txt`, `NDEV1582.md.bak`, …) that no agent owned and no ritual swept.
TOOL-382 staged four block-extraction files and a backup there and only
removed them when the user asked. The permission shape the user wants is
already in force: `opencode.json` grants no blanket `allow` for `rm` or for
`/tmp`, so the delete still prompts for manual acceptance. What is missing is
the *duty* — the rule that an agent must clean up its own scratch — written
where every session reads it. `AGENTS.md`'s finishing ritual ("Finish: commit,
land, report") and the D75 workspace-sweep note cover the *workspace* but say
nothing about scratch outside it.

**What done looks like.** One line in `AGENTS.md`, in the finishing ritual
(beside the workspace-sweep note under "Finish: commit, land, report"), to the
effect of: remove every scratch file your session wrote outside the repo
(under `/tmp` or the opencode temp dir) before you report — `task.sh sync`
reclaims the workspace, but scratch outside it is yours. The line states the
duty only; it does not change `opencode.json`, which keeps no blanket `rm` /
external-directory `allow`, so the deletion still prompts the user to accept.

**What it must not do.** Do not add an `allow` rule for `rm`, `/tmp/**`, or
the opencode temp dir to `opencode.json` — the user explicitly wants the
manual-accept prompt kept. Do not widen this into a sweeper script, a lint
leg, or a CI check: it is a one-line behavioural duty, not tooling. Touch only
`AGENTS.md`. Do not retro-clean other sessions' `/tmp` files — an agent
removes only its own.

**The extension it leaves room for (D12).** None — a one-line behavioural
rule, reversible by deleting the line. If a measured need for an automated
sweeper ever appears it arrives as its own row with its evidence; this line
does not pre-empt it.
