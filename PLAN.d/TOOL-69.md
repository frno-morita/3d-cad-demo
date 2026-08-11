### TOOL-69 — workspace access stops prompting: `external_directory` allow for the D75 worktree base (user-ordered 2026-08-11) … done 2026-08-11

**Evidence.** Every D75 session works in `../aurora-work/<id>` beside the
primary checkout (`scripts/task.sh#work_base` — `printf
'%s/aurora-work\n' "$(dirname "$prim")"`), which is OUTSIDE the opencode
project root, so the first file read, edit, or `workdir=` bash call there
trips opencode's external-directory permission prompt — once per session, for
a directory the session's own claim just created. The user ordered the prompt
gone for exactly this path on 2026-08-11: the workspace is scoped to the
agent's task; everything else should keep asking.

**What done looks like.** `opencode.json` carries

```json
"external_directory": {
  "~/fiddenordl/aurora-work/**": "allow"
}
```

inside the existing `permission` block. Validated against the published
schema (`https://opencode.ai/config.json`: `permission.external_directory` is
`PermissionRuleConfig` — a pattern→`ask|allow|deny` object; `~/` and globs
are the documented pattern forms). Every other external path keeps the
default ask — no `"*"` rule is added, so the fallback stays whatever opencode
ships.

**Boundaries.**

- Do not touch the D58 bash/git rules in the same file.
- Not the user's global `~/.config/opencode/opencode.json` — that file is
  theirs (it carries auth plugins), and the repo convention is that
  session-governing config is tracked (D58).
- No plugin: a `permission.ask` hook could scope the allow to the session's
  own claim, but all agents here are the user's own, the directory is
  task-scoped by construction, and static config is the documented shape.

**Known limits, stated on purpose.** The pattern hardcodes this machine's
layout (`~/fiddenordl/`); on any other layout it silently no-ops and the
prompt returns — fails safe toward asking. Config is read once at session
start (measured, `1.11`'s log), so the rule takes effect from the next
restart, never mid-session. If the layout ever varies per machine, the
portable form is a `permission.ask` plugin computing
`dirname(worktree)/aurora-work` — named here, deliberately not built.
