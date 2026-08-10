### TOOL-15 — the frozen check misses the form an agent actually writes (promoted from `IDEA-75`, done 2026-08-07)

`TOOL-14` migrated 125 citations to `file#anchor` and left a gate behind so the
migration would stick: **no live section may cite a line number.** The gate has a
hole, and it is not in an exotic corner — it is in the form an agent reaches for
the moment a citation covers **two** lines.

**Measured this pass, not inferred.** `scripts/check_citations.sh` prints
`305 anchored citation(s), 0 findings` and `no live section cites a line number`,
exits 0, and is green in CI. Meanwhile the live `SETUP-3` notes inside
`## Parallel development (multi-agent)` cite `crate/src/camera.rs` at its two
`cfg_attr` lines as a single comma-separated pair. That section is **not** one of
the four entries in `scripts/check_citations.sh#FROZEN_SECTIONS=`, so it is live,
and the citation is a D24 violation the gate scores as clean. `TOOL-12` measured
the same thing from the other side on 2026-08-07 and filed `IDEA-75`.

*(This section deliberately writes every example form with letter placeholders.
Spelling one out with real digits would plant a finding inside the section that
exists to describe it — which is the trap `TOOL-14`'s own section avoids by
writing `file:line`.)*

**Why it escapes.** The frozen matcher is
`scripts/check_citations.sh#cites a LINE NUMBER`, whose pattern requires the
closing backtick **immediately** after `NNN` or `NNN-NNN`. A comma-separated pair
puts a `,` there instead, so the match fails and no finding is emitted. The
adjacent bare-continuation matcher has the same shape and the same gap. Nothing
is wrong with the anchor half: it checks 305 citations and still does.

**What done looks like.**

- A **comma-separated** line list in a live section is a finding: the
  `file.rs:A,B` form, the `file.rs:A,B,C` form, and the mixed `file.rs:A-B,C`
  form. That is the minimum, and the first is the measured case.
- Each new accepted form gets a **failing** `case_` in
  `scripts/check_citations.sh#--selftest`. The harness already exists and already
  runs ten cases, so this is one line per form. Per `TOOL-2`'s lesson, a
  pass-only addition would accept a matcher that was never wired up.
- The ten existing cases still pass unchanged. In particular
  `an anchor may contain # and spaces` and
  `an opaque id anchor already validates (reserved GUID form)` are D12
  reservations asserted as tests — a widened pattern that swallows an anchor
  containing digits after a colon would break them, which is exactly what that
  case is there to catch.
- `PLAN.md`'s live sections come out clean afterwards. The `camera.rs` pair in the
  `SETUP-3` notes is the one known instance; **re-run and fix whatever else the
  widened pattern finds**, and fix each by writing an anchor, not by deleting the
  citation.

**What it must not do.** Do not weaken the anchor check to make the frozen check
easier — they are independent and the anchor half is not implicated. Do not touch
`.github/workflows/ci.yml`: `TOOL-14` already wired the script in, and `SETUP-3`
declares that file. Do not migrate `ideas.tsv` citations here; that is `IDEA-80`,
which is a second input to this script and a separate scope.

**Ownership is why this beat the rows above it.** `scripts/check_citations.sh` is
declared only by `TOOL-14`, which is **done**, so `deps: TOOL-14` satisfies the
overlap rule on arrival and the row is claimable immediately. Nearly every row
above `IDEA-75` in the queue is parked on a file whose only declarer is
unreachable (`SETUP-3`, wave 8 — that is `IDEA-79`, now `decide`) or is contested
by an available row.

**Ordered before `TOOL-11` (D12), and the graph now says so.** `TOOL-11` adds an
always-on citations leg to `done`'s gate, which makes this script the check every
task passes through. Closing a blind spot before it becomes universal is cheaper
than after, and it is the same ordering argument D29 used to put `0.7b` ahead of
`2.1`, so `TOOL-11` gained `TOOL-15` as a dep rather than the ordering living in
prose. **Room left:** the widened matcher is where `IDEA-80`'s second input
(`ideas.tsv` rows cite code and nothing checks them) will attach, so keep the
citation-form matching in one function rather than inline in the `PLAN.md` pass.

