### TOOL-19 — a wrapped citation is invisible to the whole gate (filed by `TOOL-15` 2026-08-07, done 2026-08-08)

`TOOL-15` widened the line-citation *form* and left the *unit* alone. The unit is
a line, and prose wraps at 80 columns, so a citation whose closing backtick lands
on the next line is matched by nothing.

**Measured, with the script as it stands after `TOOL-15`.** A two-line fixture
carrying a wrapped comma-pair citation and a wrapped **broken** anchor prints
`0 anchored citation(s), 0 findings` and exits 0. Both halves are blind, not one:
the anchor is never resolved *and* never counted, and the frozen check never sees
the digits. Three live citations are in this state in `PLAN.md` today — in the
`crate/tests/purity.rs`, `crate/src/kernel/topo/topology.rs` and
`crate/src/camera.rs` references inside `## Phase 0 — Substrate` and
`## Parallel development (multi-agent)` — and **two of them were written by
`0.7b` on the same day**, which is the point: an author cannot see a line break as
significant, and reflowing a paragraph moves it.

*(Placeholders again, for the reason `TOOL-15`'s section gives: a real example
written out here would be a finding inside the section describing it.)*

**Why this is the second dimension of `TOOL-15`, not a new idea.** `TOOL-15`'s
hole was "the pattern ends too early on one line". This one is "the pattern
cannot reach the next line at all". A widened alternation does nothing for it,
and the failure is quieter — a comma citation at least still *counted* as prose,
whereas a wrapped one silently reduces the anchor total, so the headline number
the checker prints is itself understated.

**What done looks like.**

- A citation split across a newline is matched, in both halves: a wrapped
  `path#anchor` resolves or reports, and a wrapped `file.rs:A` or `file.rs:A,B`
  in a live section is a finding.
- The finding names the `FNR` of the **opening** line. A reader given the closing
  line cannot find the citation.
- A **failing** `case_` per wrapped form — wrapped anchor, wrapped line
  citation — because all of them exit 0 today, which is the same standard
  `TOOL-15` and `TOOL-2` were held to.
- The three live instances above resolve or are fixed by writing an anchor.

**What it must not do.** Do not let the anchor's `[^`]+` cross a backtick — that
is the rule which keeps a colon inside an anchor from reading as a line number,
and `crate/src/model/georef.rs#EPSG:25832` is the case asserting it. Do not
reflow `PLAN.md` to dodge the matcher; the citation is what is wrong, not the
paragraph. A joined continuation must **not** span a blank line or a `## `
heading, or the frozen/live boundary stops being decidable — that boundary is the
whole of D24's historical exemption. And do not touch `.github/workflows/ci.yml`:
the script is already wired in.

**Ordered before `TOOL-11` (D12), recorded in the graph rather than here** —
`TOOL-11` gained `TOOL-19` as a dep, exactly as it gained `TOOL-15`, because
`TOOL-11` makes this script the gate every task passes through and a blind spot
is cheaper to close before it becomes universal than after. **Room left:** the
join happens before matching, so `IDEA-80`'s second input (`ideas.tsv` rows cite
code and nothing checks them) still reaches the same two `scan_` functions and
still needs no new regex — a TSV row is one physical line, so it simply skips the
join.

**Widened 2026-08-07 by D32: also drop `"## Baseline: what exists today"` from
`FROZEN_SECTIONS`.** `TOOL-20` moves that section out of `PLAN.md` into
`BASELINE.md`, after which the entry in
`scripts/check_citations.sh#FROZEN_SECTIONS` names a heading that no longer
exists. This is folded in here rather than given to `TOOL-20` because
**`TOOL-15` and this row already share the file and `TOOL-20` should not become
a third declarer** of a script another agent is editing right now — the same
judgement D31 asks for, made in the direction that keeps the co-declarer count
down. The `TOOL-20` dep this row gained is an **ordering** constraint, not a
shared file: removing the entry *before* the section moves makes the baseline
section live and fires all five of its frozen line citations at once — two into
`crate-wasm/src/scene.rs`, one into `crate-wasm/src/renderer.rs` and two into
`crate/src/geometry/primitives.rs`. The reverse gap is harmless — an entry
matching no heading is inert, not a
finding — so there is no hurry between the two, only a direction. **Check the
selftest**: `scripts/check_citations.sh#frozen exemption ends at the next section`
uses a section heading in its fixture, so confirm it does not depend on the
removed entry specifically.

