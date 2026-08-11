### TOOL-65 — running-session guards on the sessions namespace (promotes IDEA-147) — done 2026-08-11

**Evidence.** IDEA-147 (2026-08-08, airglow): two agents ran concurrently under
stem `airglow` undetected, because `mine` and `claim`'s duplicate-stem warning
key on LIVE CLAIMS and the other session held none after releasing `F1` — a
whole session's F1 measurement was re-derived from scratch. Same gap, second
shape: a finishing session added a dep to `F1` ~6 minutes after another agent
claimed it, silently flipping a held row to blocked. D74 (Stage C, 2026-08-10)
built the substrate this row needs: every `session` mint is now advertised at
`refs/aurora/sessions/<session-id>` on the board, machine-visibly, beside the
claims the guards already read.

**What done looks like.**

1. `claim`'s duplicate-stem warning fires when a RUNNING session shares the
   claimer's stem even though it holds no claim — "running" per the namespace,
   today-scoped the way `live_sessions` already scopes (the id embeds its UTC
   date; no liveness protocol is being invented here).
2. `mine` (or `claims` — implementer's call, said in the output) can list
   today's sessions for a stem, so "is somebody else on my stem right now?"
   is answerable by tool rather than by incident.
3. Filing/editing a row whose deps change while ANOTHER live session claims a
   dependent... at minimum: `lint` or the filing sequence warns when a dep is
   added to a row a live claim holds (the F1 shape). If that is too wide,
   narrow honestly and say what was left out.
4. Selftest cases for each guard, in the existing box pattern (the sessions
   namespace already has fixture plumbing: `seed_ref`/`wipe_namespace`).

**Must not.** No liveness heartbeat, no session "end" event, no new namespace
— D74 deliberately shipped visibility only, and the day-scope rule (string
comparison on the id's own date, bash-3.2, no `date -d`) stands. Do not make
the warnings refusals: two sessions on one stem is already documented as
forbidden-but-recoverable, and a refusal would break the die-and-return
recovery `record_session` protects. An unreachable board keeps failing the
way D73 fixed: loudly, with no local guess.

**Room left.** Stage B (worktrees) multiplies concurrent sessions per machine;
these guards are what keep the stem rule observable at that scale.
