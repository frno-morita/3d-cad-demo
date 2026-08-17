### TOOL-402 -- Trim the 11 remaining redundant dep edges named by lint's advisory (TOOL-343->TOOL-370, TOOL-393->386/388/389, TOOL-397->395/400, TOOL-398->389/392/395, TOOL-399->395/396) and delete the 10 stale overlap waivers TOOL-392's landing made dead (waivers lines 31-41: the overlap check ignores a pair with a DONE side since TOOL-96, so every waiver naming TOOL-392/388/389/395/396 matches nothing): pure row/waiver-file edits, no code; check each row's brief first in case an edge is deliberately kept for intent (TOOL-159's precedent)

Filed by keogram.20260817-145922-305 on 2026-08-17 via `task.sh file` (TOOL-98). ... done 2026-08-17

**The evidence.** `./scripts/task.sh lint` (2026-08-17, after TOOL-392 landed):
`redundant-edge advisory: 14 direct dep edge(s)` -- TOOL-392's own three were
trimmed in its session, leaving 11 across TOOL-343/393/397/398/399. The same
lint prints `stale waiver` for 11 lines in `.aurora/waivers` (lines 31-41):
each is an `overlap` waiver naming one of TOOL-392/388/389/395/396, all of
which are done, and since TOOL-96 the overlap check does not report a pair
with a DONE side -- so the waivers match nothing and the lint names them for
deletion. Neither class fails anything; both are noise every lint run reprints.

**What done looks like.** `task.sh lint` prints `0` redundant-edge advisory
entries (or only ones a brief here records as deliberately kept, per TOOL-159)
and 0 stale-waiver findings. Edits are confined to `.aurora/tasks.d/*.tsv`
dep columns and `.aurora/waivers` comment lines. For each trimmed row, the
brief was read first; an edge kept for intent stays and is named in this
brief instead.

**What it must not do.** No code, no brief rewrites, no re-deriving the dep
graph by hand (the lint's own transitive walk names the redundant edges;
deleting anything else is how ordering breaks). Do not touch idea-gap
findings (a triage pass's scope, not this row's).

**The extension it leaves room for (D12).** None -- the advisory is the
mechanism; this row is its periodic cleanup. Simpler design wins.
