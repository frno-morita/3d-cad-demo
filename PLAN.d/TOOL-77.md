### TOOL-77 — the stats backfill recovers task attribution … done 2026-08-11

**Evidence.** 168 of 177 rows in `.aurora/stats.d/` carry `task '-'`: only
live cuts made after D76 record the session's claim, and the backfill
(`scripts/agent_stats.sh#--backfill`) has no claim metadata to read, so
per-task-type cost analysis — the exact question the 2026-08-11 stats
evaluation was asked — is impossible over 95 % of the corpus. The join key
exists on disk already: every `.aurora/done/<id>` marker carries `owner:`
(the claim's session id, stem + timestamp) and `finished:` (ISO time), and a
stats row carries its session id and time window, so a marker whose owner
stem and finish time fall inside a session's window attributes that session's
row.

**What done looks like.**

1. `agent_stats.sh --backfill --update` joins `.aurora/done/*` markers
   against session windows: same stem, `finished:` within the session's
   start/end (with a stated tolerance for the closing turns the cut cannot
   see), at most one session matching — and writes the task id into the
   row's `task` field.
2. Ambiguity stays honest: two candidate sessions for one marker, or none,
   leaves `-` — a row must never claim a task it did not provably run
   (the same "degrade, never guess" rule the script's header states).
3. A `finished-by:` line (takeover credit, IDEA-157) attributes to the
   finisher's session, not the abandoner's — the marker records both and the
   join must prefer the line that names who actually ran the gate.
4. The attribution is re-derivable: re-running `--backfill --update` on an
   already-attributed corpus is idempotent, and the row's `schema` field
   still reads 1 unless a new key is added (in which case bump per the
   header's own versioning note).
5. Selftest: a marker inside one session's window attributes it; two
   overlapping same-stem sessions leave `-`; a `finished-by:` marker credits
   the finisher; re-run changes nothing.

**Must not.** Never load-bearing (D77): nothing may start gating on the
`task` field. Do not write into `.aurora/done/` markers — the join reads
them. Do not touch live-cut behaviour; this is the backfill's gap. No new
storage: the row files are the output, as today.
