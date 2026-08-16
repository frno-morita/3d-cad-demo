### TOOL-329 -- status/next: show the derived wave, not a stale hand-filed numeral -- TOOL-287 read 'wave 36' while available and misled an evaluation into proposing a pin against a false premise; flag or derive once the number differs from max(dep wave)+1 (TOOL-301's lint leg owns the flag; this is the display half) -- done 2026-08-16 (`twilight.20260816-191015-691`)

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Delivery & board integrity seat of the 2026-08-16 General evaluation panel.

**The evidence.** On 2026-08-16 `task.sh status` printed `TOOL-287  36
available` — its hand-filed wave numeral from when TOOL-268's cluster blocked
it. TOOL-268 landed that morning; the derived order already floated 287 to
available, but the printed 36 led the General evaluation's chair to diagnose
"sits at wave 36, blocked" and propose a user pin against a premise that was
already false. A numeral the board no longer uses should not be the numeral the
board prints. TOOL-301's lint leg owns flagging stale wave numerals as a
*lint* finding; this row is the display half — what `status`/`next` print.

**What done looks like.** `task.sh status` and `task.sh next` print each row's
DERIVED wave (max(dep waves)+1, or the hand-filed number when they agree), or
print the hand-filed number with a visible marker when it differs from the
derived one. No row's stored value changes; this is display-only.

**What it must not do.** Do not rewrite rows' wave columns (hand-editing waves
is exactly TOOL-300's banned class). Do not change the D70 derived-order sort —
it is already correct; this row only aligns the printed number with it. Keep
`lint`'s wave-check semantics untouched (TOOL-301 owns extending them).

**The extension it leaves room for (D12).** None — display alignment; the
simpler design wins.

**DONE 2026-08-16 (`twilight.20260816-191015-691`).** `status` (and `--full`)
print the wave as the derived numeral alone when the stored column agrees,
`stored -> derived` when it drifted (column widened 5→9 for the arrow); `next`
annotates each pick `<id> (wave N)` with the derived numeral alone; `show`
prints the same `wave:` correction. **Derived = longest-path depth over the
whole graph** (roots 0, done rows included, cycles bottom at 0 without
hanging) — deliberately TOOL-340's definition, not `file`'s one-step
max(stored dep)+1, so the number printed today survives the column deletion
unchanged (D12; the extension is TOOL-340, on the board, dep'd on this row).
Cross-checked against an independent python recursion: TOOL-287 = 93, and its
stored 38 shows the early hand-batched waves sit far BELOW true depth — the
arrow corrects both directions, and most historical rows show one until
TOOL-340 deletes the column. Computed in ONE awk Kahn walk cached per process
and primed in the parent shell before the print loops: the first cut recursed
in bash, memoizing inside $( ) subshells whose writes die with the subshell —
`status` did not finish in 120 s. A second scar worth keeping: two
apostrophes in an awk END-block comment silently split the single-quoted
program into program-plus-file-arguments (awk said only "line 48: END OF
FILE"); the comment block now warns. Selftest: drifted/inflated/understated/
agreeing fixtures, the cycle case, `next` annotation, and the TOOL-73 wave
regexes re-pointed (1404 checks green).
