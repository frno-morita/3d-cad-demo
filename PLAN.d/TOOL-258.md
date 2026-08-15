### TOOL-258 -- task_selftest: a lint-chunks-style guard rejecting expect_* calls in the prelude above the assertion definitions (helpers defined at lines 796-914, prelude runs ~650 lines before them) -- two such checks ran inert since TOOL-107 shipped chunks, one unpassable by construction (TOOL-174); 'command not found' with NO counter increment is invisible unless somebody reads transcript noise (IDEA-260, triaged 2026-08-15) ... done 2026-08-15

Filed by solstice.20260815-081515-fec on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `scripts/task_selftest.sh` defines its `expect_*`
assertion helpers at lines 796-914, but the prelude runs ~650 lines of
straight-line code before them — and any `expect_*` called there fails
`command not found` with NO pass/fail counter increment, so the check
silently never ran. TOOL-174 found two such checks (the sandbox-rewrite
assertions, documented at lines 150-157), inert since TOOL-107 shipped the
chunks — one of them unpassable by construction. Today only the
deferred-assertions pattern (lines 926-944, moved below the definitions by
hand) prevents a repeat, and only transcript noise, which nobody reads, says
anything when it fails. IDEA-260 (triaged 2026-08-15).

**What done looks like.** A guard in the same style as `--lint-chunks` (a
grep over the script, run in the selftest's own lint path): any `expect_*`
call in the prelude region above the helper definitions is rejected, naming
the line. The guard has a non-vacuity proof — a deliberately planted prelude
`expect_` call in a fixture makes it fail red — and the existing deferred
assertions (lines 942-944) keep passing under it.

**What it must not do.** Do not move the helper definitions above the
prelude: the prelude's sandbox setup is what the helpers' own fixtures rely
on, and reordering ~650 lines of straight-line code to fix a lintable class
is the wrong trade. Do not turn this into a general shell linter; the class
is one pattern (`expect_` above line 796) in one file. Do not touch the
OUT-matcher or pipe-buffer shapes (TOOL-172/174's pinned work).

**The extension it leaves room for (D12).** None named — the guard is one
grep in one file, and the simpler design wins. If a second assertion-family
helper family appears, the pattern extends by one alternation; nothing is
reserved.
