### TOOL-167 -- Suspended-claim state for question-parked claims (build ONLY when the parking leg shows claim-held parking over budget; audited 2026-08-14: trigger unstated, not exceeded) ... done 2026-08-14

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

**Trigger audit 2026-08-14 (sundog.20260814-181618-5c0) — not exceeded, and
unstated.** Measured on the committed stats corpus (353 rows), then
re-measured after a throwaway `stats --backfill --update` (326 rows
rewritten, reverted before commit; nothing landed): claim-held question time
is **133.9 h all-time, 101.0 h in the era-aligned week 2026-08-11..14** (121
rows), 164.5 h question total all-time — versus the 46.3 h figure recorded
at filing (316 rows, pre-backfill tails). That is **2.9× the filing figure
in one day**, almost entirely backfilled question tails the filing corpus
could not see plus today's sessions; growth in *incidents* is nil — the
flag list gained one 39-min session (skyglow.20260809-173254-234) since
filing, and the concentration worsened slightly (top-4 claims now hold ~64%
of all claim-held parking: TOOL-108 10h02m, TOOL-97 10h01m, TOOL-111 9h51m,
F1d 9h47m — versus the 61% recorded at filing).
**Two reasons the build still does not start.** (1) The trigger requires a
**stated weekly user-hour budget**, and none exists anywhere: no `decide`
row asks for it, no D-row names it, so 101.0 h/week has nothing to be
compared against — the row's own precondition is unmet before the numbers
are even read. (2) Even read as raw scale, the total is not **attributable
to resumable work**: ~54 h of the era-aligned week's claim-held parking is
the mass menu-park of 2026-08-12 (nine sessions parked 9.4-10.0 h each on
one overnight question), and menu parks are explicitly not resumable work
per D90 and the claim-aware end-of-run menu fix recorded today. The user-hours filter the
trigger names does not exist either — flagged rows sit two orders of
magnitude over the per-session threshold, so no per-session cut can compute
"resumable" from stats rows alone. Reading of the evidence: the trigger
fires when the user states the weekly budget AND a week shows claim-held
parking over it attributable to resumable sessions (today's reading says
the attributable number is small); TOOL-168's question-placement prose
remains the mitigation, and the mechanism stays unbuilt by design.
