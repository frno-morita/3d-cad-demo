### TOOL-260 -- run-mode autostart: the autostart fires only in the crash-recovery window and never in a clean morning start -- safeToDeliver misreads a RECENTLY-STOPPED newest session as a live resume, so 'opencode .' hours later lands inside RESUME_FRESH_MS and suppresses the menu ... done 2026-08-15

Filed by corona.20260815-file-autostart on 2026-08-15 via `task.sh file` (TOOL-98),
on a direct user order ("the autostart has stopped working -- file a task for
solving that"). Claimed and fixed in the same session by
corona.20260815-autostart; the claimless `file --land` route refused on two
live foreign claims (TOOL-245, TOOL-255), which is the guard working.

**The evidence.** The plugin is `.opencode/plugins/run-mode-menu.ts`. Its
`safeToDeliver()` gate suppresses the trigger whenever the project's newest
session is BOTH populated AND `time.updated` within `RESUME_FRESH_MS` (30 s).
TOOL-173 built that gate to catch a live `-s`/`--continue` resume, but a
session timestamp says nothing about a TUI being *attached*: every agent
session stamps `time.updated` on its closing turns, so any opencode process
started within 30 s of the previous one ending reads its newest session as a
live resume and stands the trigger down -- with NO toast, so to the user the
autostart simply does not happen. Measured in
`~/.local/share/opencode/log/opencode.log` on 2026-08-15: the trigger
delivered at 09:56:16Z (a start 40 min after the previous session ended), and
every start on 2026-08-15 between 10:02Z and 10:54Z (follow-up sessions,
agent startups within seconds-to-minutes of a predecessor's close) logged
"a populated session is displayed (resumed); run-mode trigger suppressed" --
run=29d7da99 (10:27:24Z) is the only recorded "delivered" after 09:56, i.e.
the only start that day whose predecessor had been dead for >30 s. TOOL-173's
own header comment documents the expected residue as the rare "fresh start
immediately after heavy activity", but under the multi-agent fleet that
residue is the DOMINANT case: back-to-back agent sessions are the normal day,
so the menu fires only in exactly the crash-recovery window the gate was
built to exclude. IDEA-248 already recorded that the API has no
displayed-session getter and no resume event; TOOL-173 proved
`client.session.list` + `client.session.messages` work -- the gap that
remains is that neither can distinguish "displayed" from "merely newest".
The fix (this task, landed): a third leg on the gate -- `client.session.status()`
reports `busy`/`retry` only while a processor is attached and working a
session, so a populated+recent newest session that sits `idle` (its process
exited) is safe again, while a live resume being processed still suppresses.

**What done looks like.** A fresh `opencode .` started minutes after a prior
session ended cleanly still gets the run-mode menu (toast + appended +
submitted trigger, effect-verified). A genuinely resumed `-s`/`--continue`
session still never receives the trigger (TOOL-173's behaviour is kept). The
fix tightens the proxy rather than weakening delivery: candidate signals the
fix considers, in order of preference -- (a) an idle/busy signal
(`session.status` evidence that the newest session is being actively
processed, which a resumed live session is and a stopped one is not), (b) a
recency floor shorter than 30 s combined with evidence the session is still
open, or (c) ANY signal the opencode API exposes that separates "displayed" from
"newest" (re-probe the API surface first; 1.18.13 is the measured binary and
TOOL-173 already read its bundle once). If the API genuinely cannot separate
the two cases, the brief accepts the narrowest honest degradation, said in
the closing report rather than worked around silently -- but a 30 s window
that fires on every back-to-back agent session is not that.

**What it must not do.** Touch only `.opencode/plugins/run-mode-menu.ts`;
`.opencode/run-mode.md` is out of scope except a comment that no longer
matches the code. Do not weaken the effect-verified delivery loop
(`attemptOnce` / phases 1-3) for the fresh case, do not drop the toast on
success or the warning toast on give-up, and do not suppress the menu when
the user TYPES "go"/"next" in any session -- run-mode.md's typed-trigger path
is intentional and stays. Detection must not depend on prompt text. Do not
widen the suppression: a heuristic that silences the fresh-start menu more
often than today is a regression by definition, whatever it fixes.

**The extension it leaves room for (D12).** None applies -- this is a
correctness fix to a detection proxy, not a design fork. If opencode later
exposes a session-resume/selected event or a displayed-session getter, the
gate should be replaced by it (the plugin's own header comment already says
so); leave that door exactly where TOOL-173 left it.
