### TOOL-361 -- Filing-time self-resolution check: when an ideas row's named defect is fixed in the same session that filed it, the filer's own done (or a lint leg) names the still-open row it resolves -- TOOL-284 shipped in TOOL-277's commit 8fe53d4 yet read available until a no-change claim retired it (IDEA-275)

Filed by aurora.20260816-183751-a33 on 2026-08-16 via `task.sh file` (TOOL-98),
promoting IDEA-275 in the 2026-08-16 ideas pass.

**The evidence.** Measured 2026-08-16: `daybreak.20260816-061020-c4c` filed
TOOL-284 (pointer.rs arm) and then shipped the fix itself inside TOOL-277's
landing (commit 8fe53d4). The row sat on the board reading as available
work until `noctilucent.20260816-070546-db3` claimed it and retired it with
a no-change done — cost: one claim, one gate run, one board round-trip for
zero code. `.aurora/done/` takes one marker file per id, so the retiring
marker was free; what was missing was anything that TOLD the filer its own
landing had resolved its own row. IDEA-275's narrower form (a same-session
`.aurora/done/` marker for the idea id) was rejected in triage: done markers
are for board rows, and an idea's promotion-to-row is the mechanic that
already exists.

**What done looks like.** At `done` (or `finish`) time, when the completing
session's id matches the `raised-by` of an open ideas row whose text names a
file the landing touched, the tool prints a one-line advisory naming the row
("IDEA-<n> is open and names a file this landing touched — if this landing
resolves it, flip the row with the reason"). The claimer decides; nothing is
auto-flipped. One selftest or fixture case pins the advisory firing and its
silence on an unrelated landing.

**What it must not do.** Never flip a row automatically — the filer is the
only judge of "resolved", and a silent auto-close would write history the
filer never made. Advisory only, one line, never a refusal: done's gate
stays exactly as strict as today. Do not scan idea text semantically —
file-name overlap plus same-stem authorship is the whole heuristic; false
negatives are free (the row is triaged later), false positives cost one
printed line.

**The extension it leaves room for (D12).** The same same-author check is
where a "you filed a row this session that your own landing completes" note
for TASK rows would attach if the measured class recurs there; build the
ideas-row advisory, not the general case.
