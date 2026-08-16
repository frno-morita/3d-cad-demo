### TOOL-338 -- Filing-rate tripwire: when >N rows are filed from evaluation passes in one day without an intervening product commit, task.sh file prints a one-line advisory naming the count (35 rows vs 1 commit on 2026-08-16 was only visible because a panel counted by hand; advisory, never a gate) … done 2026-08-16

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Delivery & board integrity seat of the 2026-08-16 General evaluation panel.

**The evidence.** On 2026-08-16, four evaluation sessions filed ~35 board rows
(TOOL-286..325 plus amendments) against one product commit (TOOL-303). The
ratio was invisible until a panel member counted by hand from git log. The tool
that mints the rows is the tool that can count them. The delivery seat's
rationale: an evaluation day that produces only coordination commits is a
pattern worth a printed line at filing time — not a prohibition (D90's
attention economics say the user decides), just the count stated where the
filer can see it.

**What done looks like.** `task.sh file` counts rows filed today (or since the
last non-coordination commit) and, past a threshold N set in the script, prints
one advisory line naming the count and the last product commit. No refusal, no
gate, no new state file — the count is derived from the board and git log at
filing time. The threshold N is named in the script with its reasoning.

**What it must not do.** Advisory only — never refuse a filing (a gate here
would strand legitimate bursts, and the one-task rule already bounds claim
behaviour). Do not slow `file` measurably (the count must come from the
existing board files/log, not a history walk per invocation beyond what the
script already does). Do not count rows filed by claimed implementation work
the same way — the advisory targets evaluation/coordination bursts; if that
distinction is not cheaply derivable, say so in the brief and count all
filings.

**The extension it leaves room for (D12).** None — an advisory line; the
simpler design wins.
