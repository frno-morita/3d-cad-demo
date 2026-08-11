### TOOL-92 — the citation gate stops at PLAN.md, so source comments rot unseen — done 2026-08-11

Filed by `svalbard.20260811-190921-4f3` at the end of **TOOL-89**, which is the
evidence: TOOL-89 was a whole session spent repairing 38 doc comments that
pointed at `wasm_api.rs`, a path `TOOL-64` deleted **days** earlier. Nothing
told anyone. `TOOL-89`'s own brief names this row as the durable fix and
excludes it from that row's scope ("Room left (D12)").

**Evidence.**

1. `scripts/check_citations.sh#PLAN="${1:-$ROOT/PLAN.md}"` takes one plan file
   and, since D71, the `PLAN.d/*.md` briefs beside it
   (`scripts/check_citations.sh#The per-task briefs`). That is the whole input
   set. A `file#anchor` citation written in a **doc comment** is checked by
   nothing, on any target, in CI or out.
2. The class has now happened twice. Archived `IDEA-113` was the first;
   `IDEA-191` (promoted into TOOL-89) was the second, at 38 sites across 17
   files, and it went unnoticed for the whole gap between `TOOL-64` and
   2026-08-11 because a doc comment cannot fail a build.
3. It is *cheap* to catch: the anchor check already exists and is well tested
   (the script carries its own `case_` selftest). The missing part is the input
   set, not the checking.

**What done looks like.**

1. The anchor check runs over source comments as well as the plan files —
   `///`, `//!` and `//` text under `crate/src`, `crate-wasm/src`,
   `crate/tests` and `scripts/`. A comment citing `path/to/file.ext#anchor`
   whose file does not exist, or whose anchor does not appear in it verbatim,
   is a finding naming the citing file and its line.
2. **It starts green.** TOOL-89 landed first (that is the `deps` edge) and left
   `rg 'wasm_api\.rs'` returning only four deliberate historical mentions, so a
   red run on the first execution means the scan is wrong, not the tree.
3. A bare `path/to/file.rs` with no `#anchor` is checked for **file existence**
   at least. That is the form all 38 TOOL-89 sites took; an anchor-only checker
   would have caught none of them. Decide deliberately whether a bare path
   inside a comment must resolve, and write the decision in the script's header
   — most of this repo's prose names files without anchors.
4. New `case_` fixtures for each new form, failing before the change, as every
   previous row on this script did (`TOOL-15`, `TOOL-19`).
5. `pnpm lint:core` and `shellcheck` clean — `TOOL-30` fixed 19 SC2016 findings
   in this file and `done`'s shellcheck leg fires for a row that owns a
   `scripts/*.sh`.

**What it must not do.**

- **Do not edit source comments to make the gate pass.** TOOL-89 is the sweep;
  this row is the check. If a finding is real, report it — a new row fixes it.
  `files:` is `scripts/check_citations.sh` alone and must stay that way, both
  because 51 rows share paths with the source tree and because a checker that
  rewrites its own inputs proves nothing.
- **Do not flag the four historical mentions TOOL-89 kept**
  (`crate-wasm/src/wasm_api/mod.rs`, `crate/tests/registry_reachability.rs`
  three times). A past-tense sentence about a deleted file is the record of
  that deletion. If the scan cannot distinguish them, an explicit
  ignore-marker comment form is the answer — not deleting the history.
- **Do not extend the `frozen` (`file:line`) half into source.** Line-number
  citations in a comment two lines from the code they name are a different
  question, and D24's argument was about a 4,000-line plan file.

**Known debt this row will surface, and must decide about rather than fix
silently.** Assertion-message *strings* still carry the dead `crate/src/wasm_api`
prefix — four in `crate/tests/registry_reachability.rs` (lines around 494, 516,
1345, 1555) and six in `crate/tests/purity.rs`. TOOL-89 could not touch them:
they are code, not comments, and that row was doc-only by construction. A
comment-only scan will not see them, which is a defensible scope — say so in the
header. Widening to string literals means owning both test files, which is a
different row on a different lock.
