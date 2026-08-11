### TOOL-14 — citations name symbols, not line numbers (D24, promoted from `IDEA-26`, done 2026-08-06)

**What landed.** All **125** line-number citations in `PLAN.md`'s live sections
became `file#anchor` — 111 anchored, 14 reduced to a bare file path — the four
historical sections kept their 119, and `scripts/check_citations.sh` gates both
halves in CI. The migration is described here rather than only in the session log
because the *convention* is the durable part: anyone adding a citation needs this
section, not the story of the sweep.

**The form.** `` `crate/src/kernel/tol.rs#pub fn near_zero` `` — a repo-relative
path, `#`, then a literal that must appear in that file. Split on the **first**
`#`, so an anchor may contain anything but a backtick, including `#`, spaces and
parentheses (`` `crate-wasm/src/wasm_api/view.rs#[wasm_bindgen(js_name = setProjection)]` ``
is a valid citation, and is checked). This example used to be `camera.rs`'s
`cfg_attr` line, which `0.7b` deleted — and the gate reported it as an `anchor`
finding the moment it did, which is the convention working: an anchor that names a
deleted item fails loudly instead of rotting.

Choosing an anchor, in the order to try:

1. **The enclosing declaration** — `pub fn near_zero`, `struct Element`,
   `enum Projection`, `pub mod validate`, `fn fs_main`. Include `pub` when the
   source does; it usually makes the anchor unique.
2. **A doc comment's item, not the comment.** A `///` block documents the thing
   *below* it, so cite that. Anchoring the comment's wording means a reword breaks
   the citation for no semantic reason.
3. **A module header (`//!`) has nothing to name: cite the file alone**, with no
   `#`. A file-only citation cannot rot except by rename or deletion, which is
   caught. This replaced 14 citations that would otherwise have needed
   quote-a-phrase anchors, and it is the rule that kept the fragile class out.
4. **A shell function** (`scripts/task.sh#cmd_lint()`), a **CI step name**
   (`.github/workflows/ci.yml#Build the WASM package`), a **`PLAN.md` heading**, or
   a **distinctive line of a config or comment block** when the target is genuinely
   prose — `.aurora/tasks.d/README.md#A leaf task unblocks nothing`.

**Do not cite a line number in a live section, and do not write a bare `` `:<line>` ``
continuation.** Both are findings. The bare form was 9 of the old citations and is
worse than it looks: it inherits a file from surrounding prose, so nothing —
machine or human — can resolve it after an edit moves the two apart.

**Why the historical sections are exempt.** `## Session log`, `## Decision log`,
`## Goal` and `## Baseline: what exists today` keep their line numbers. A dated
entry is a claim about what was true on that date; rewriting it would falsify the
record, which is the same reason `.aurora/tasks.tsv` waives three overlap findings
instead of adding retroactive dependency edges to done tasks. **The anchor check
still runs there** — an anchor claims something exists *now*, wherever it is
written — but the line-number rule does not.

**What the checker does not check, deliberately.** A bare filename in prose
(`` `renderer.rs` `` with no anchor) carries no location claim, so it is ignored;
verifying every backticked filename would flag `pkg/*.d.ts`, an external crate's
path, and every hypothetical file a design section discusses. If you want a
citation checked, give it an anchor. One consequence, found while writing D24 and
recorded in the script: prose that *illustrates* the syntax must use a
placeholder without a file extension, because a plausible example is
indistinguishable from a citation and fails.

**Evidence the exercise was worth more than a tidy-up: 9 live citations pointed at
the wrong code entirely, and 4 more resolved to the wrong file.** None of it was
visible to a bounds check — every one of them was in bounds — and it was found only
by resolving all 125 by hand. The table of what each one claimed versus what was
actually at that line is in the **2026-08-06 session-log entry for `TOOL-14`**,
because it necessarily quotes the old `file:line` form and this section may not
(the checker flags it, correctly: a durable convention section and a dated finding
are different things, and the gate now enforces that separation).

Two consequences worth keeping here. **The sharpest instance sits inside `TOOL-9`'s
own section** — whose subject is instructions hiding in other sections — and it
pointed at the wrong place. And **two of the stale ones are the pair `2.1`'s design
section is about**: the "dense uniform-slot mapping" that is the task's stated
reason for existing. **Every citation now carries a full repo-relative path**,
because the ambiguous ones (`mod.rs` matches seven files) had silently resolved to
`model/mod.rs` when three of them meant `kernel/topo/mod.rs`; the migration
reproduced that error on its first pass and it was caught by reading the diff. That
is the one defect class the migration itself can introduce.

**A prose correction fell out of it.** The `2.1` section said per-object uniforms
are written at `(i + 1) * object_stride`; `GATE` added two leading slots, so it is
`(i + FIRST_OBJECT_SLOT) * object_stride` — as the same section says four
paragraphs later. Fixed, because the anchor now points at the line that
contradicted it.

**Non-vacuity, and where the selftest lives.** Ten fixture cases run the real code
path via `scripts/check_citations.sh#--selftest`: a resolving anchor passes; a
renamed item, a missing file, a live line number, and a bare continuation each
fail; the same line number in the session log passes; the exemption ends at the
next `## `; a broken anchor in a frozen section still fails; an anchor containing
`#` and spaces passes; and an opaque id anchor validates, which is D24's reserved
GUID form asserted rather than promised. **The fixtures found a real bug
immediately** — `grep` exits 1 on a document with no anchors, and under
`set -o pipefail` that aborted the script *before* findings printed, so every
line-number finding was reported as a silent `exit 1`. It lives inside the checker
rather than in `scripts/task_selftest.sh` because that file is declared by
`TOOL-8`, `TOOL-9`, `TOOL-11` and `TOOL-13`, and `TOOL-14` owns only this script
and `ci.yml`; a check whose fixtures cannot be added is a check nobody can prove.

**Why GUID anchors were refused, since it will be proposed again.** Recorded in
full in D24. The short version is ownership: **87 of the 113 live-zone citations
sit in files owned by 18 rows that are not done**, and a stable-id scheme has to
write a marker *into* the cited file — 23 foreign files, against zero for the
symbol form. It also survives refactors that invalidate the claim it supports
(in-bounds rot with a nicer key) and orphans silently when the citing prose is
deleted. Reserved, not blocked: the anchor is opaque, so the form works unchanged
in a file you own.

**Room left (D12).** Two extensions this deliberately does not build: existence
checking for bare filenames (would need an ignore list for globs and external
crates — the reason it is out of scope, not an oversight), and reporting an
anchor's occurrence count so a citation can be *required* to be unique. Both are
additive to a checker whose contract is "the anchor is a literal that appears in
the file", so neither needs the form to change.

