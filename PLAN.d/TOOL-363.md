### TOOL-363 -- citations leg: a QUOTED historical anchor inside backticks (PLAN.d/TOOL-346.md:13 citing TOOL-359's since-repaired basename form draw.rs#fn outline as evidence) is parsed as a LIVE anchor and refuses done -- the prose form the leg itself prescribes (name the broken citation) is indistinguishable from the citation; teach the anchor leg to skip spans marked cite:unchecked in PLAN.d/SESSIONS.d prose, matching the comment leg's own escape, so an evidence quote stops being a finding

Filed by zodiacal.20260816-185550-64d on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Hit by TOOL-313's `done` on 2026-08-16
(`zodiacal.20260816-185550-64d`): `PLAN.d/TOOL-346.md` (the "Measured again"
paragraph of its evidence section) quotes — inside
backticks, as *evidence about the TOOL-346 defect class* — the basename-form
broken anchor that TOOL-359's brief carried before TOOL-306's commit repaired
it. The anchor leg read the backtick quote as a live citation and refused
`done` with `no such file 'draw.rs'`. The quote is exactly the prose form the
leg's own refusal message prescribes ("name the broken citation, say the
checker wants the path form") — so the prescribed evidence format and a live
finding are byte-identical, and the only escapes today are (a) never quote a
broken anchor, which blinds exactly the briefs that document anchor defects
(TOOL-346's entire subject), or (b) doctor the quote, which destroys the
evidence. TOOL-313's session repaired the instance with `cite:unchecked` in
the paragraph, which the *comment* leg already honours — but whether the
*anchor* leg honours it is untested, and the row exists because the anchor
leg's skip-set has never been stated. The reproduction is one fixture: a
PLAN.d brief whose prose quotes, in backticks, an anchor naming a file
nothing carries, marked and unmarked.

**What done looks like.** The anchor leg's handling of a *quoted* anchor is
stated in `scripts/check_citations.sh`'s header (or wherever its rules live),
and one of two outcomes holds, with a fixture either way: (1) a backtick
span in `PLAN.d/`/`SESSIONS.d/` prose carrying `cite:unchecked` in its
paragraph is skipped by the anchor leg, matching the comment leg's escape —
the recommended form, since the quote is evidence, not a citation; or (2)
quoting is ruled out by design and the refusal message stops prescribing it.
A selftest fixture proves the chosen arm: the TOOL-346 quote above passes
(arm 1) or the refusal text no longer asks for it (arm 2).

**What it must not do.** Do not weaken the anchor leg's tree-global scope
(TOOL-346 owns the ownership-scoping question — this row is the *parse*
question, disjoint from it). Do not touch the frozen leg's line-number
rules. Do not special-case `PLAN.d/TOOL-346.md` by name. The repair to
TOOL-346's brief is already landed (TOOL-313's commit); this row is the
checker rule, not the data.

**The extension it leaves room for (D12).** None named — the leg either
honours the marker or it does not; a third parse state is speculation.
