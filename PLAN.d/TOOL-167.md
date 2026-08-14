### TOOL-167 -- Suspended-claim state for question-parked claims (build ONLY when the parking leg shows claim-held parking over budget)

Filed by skyglow.20260814-065636-af9 on 2026-08-14 via `task.sh file` (TOOL-98).

**The evidence.** This row is a RECORDED UPGRADE PATH, deliberately not
available work: the panel's ritual seat measured claim-parking as a tail
event (4 claims hold 61% of all claim-held parking — TOOL-108 9.8 h, 4.1
8.4 h, 2.6 6.1 h, 3.10 4.1 h; median claimed session parks 0.1 min; zero
recorded blocks in 4 days) and rejected building the mechanism against that
evidence. The flat-rate premise (user, 2026-08-14) repriced the trigger
without strengthening the incident count: parked claims now cost the
scarcest resources (board throughput, user attention), so the build
decision must be **measured, not anecdotal**. The trigger, agreed by both
seats: build this when TOOL-163's parking leg shows claim-held parking
exceeding a stated weekly user-hour budget attributable to resumable work —
NOT "on the fifth incident" (the ritual seat considers that a
strengthening, not a concession). Until then TOOL-168's prose rules
(question placement off the claim) are the mitigation, and the rejected
alternative stays rejected: release-and-reclaim hands the morning fleet a
CAS race against the original agent's half-finished tree (release deletes
the board ref; the workspace keeps the work; re-claim can be lost).

**What done looks like (when triggered).** A `suspended` claim state in
`scripts/task.sh`: one ref namespace (`refs/aurora/suspended/<id>`,
mirroring the claims machinery at lines ~3183/3273/4690) plus a `cmd_claim`
check (~30 lines by the ritual seat's trace) — claimable-by-nobody while
suspended, resumable-by-owner with the workspace intact (D75 workspaces
persist). `claims` output lists suspended claims distinctly; `next` never
offers a suspended row to another agent; resume is one command. The
parking leg (TOOL-163) can then show suspension working: claim-held parking
transfers out of the claim's wall.

**What it must not do.** Never auto-suspend (the agent or the user names
the pause; an overnight question is indistinguishable from a long test run
without the naming); never let a suspended claim be stolen — the whole
point over release-and-reclaim is that the owner's workspace and board slot
survive the pause together; never build before the measured trigger fires —
a third claim vocabulary every future agent must learn needs evidence, not
elegance. Dep on TOOL-163 (the parking leg is the trigger's instrument).

**The extension it leaves room for (D12).** Suspension INTERVALS recorded
board-side (not row-side — the telemetry seat's D73 caution) would let the
report compute honest "active hold" vs "suspended hold" per claim; that is
the named extension, and it stays board-side for the same
two-sources-of-truth reason.
