### TOOL-395 -- ordered_rows: drop the Warshall closure (rank by dwv + direct dependent count), BFS in status, live-id compaction + pass/pair cap in lint

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass "is scripts/task.sh overly complicated?" (four-seat panel).

**The evidence.** cite:unchecked -- every line number in this section
quotes the PRE-CHANGE task.sh as the panel measured it on 2026-08-17; the
fix this row landed moved them, and freezing the quotes is the point of the
record (TOOL-346's exact case). On 2026-08-17 three orphaned `sort -t\t -k1,1` processes
grew to 27G/20G/11G resident on a 48 GB machine: the O(n^3) Warshall closure
in `ordered_rows` (`scripts/task.sh:590-600`, `reach[ii,jj]` pairs) ran
against a stale D75 workspace snapshot of ~500 rows (461 done markers + 41
live; the done filter sits INSIDE the loops, so loop bounds are `nid`, not
live count). The awk's parent shell died; the downstream sorts buffered a
pipe that never closed. Second same-shape instance the same day (selftest
awk, documented in AGENTS.md). The closure is written three times:
`:552-609` (ordered_rows/status/next), `:2088-2110` (cmd_roadmap, marked
"verbatim on purpose" at `:2075`), `:2654-2720` (cmd_lint, commented "nid is
a few dozen, so cubic is free" at `:2658`). No timeout, no row-count bound
anywhere. The panel's Algorithm seat verified: `ordered_rows`' `cnt` ranking
(:605-610) carries no information `dwv` (longest-path depth, already computed
O(n*e) at `:572-588`) plus a direct dependent count does not; board order is
a display heuristic, nothing reads it back as data. The cycle-bounded guard
idiom already exists at `:573` (`while (changed && passes < nnotdone)`).

**What done looks like.** cite:unchecked -- the `:NNN` quotes below name the
pre-change sites this row deleted (kept as written, TOOL-346). (1) `ordered_rows` contains no closure pass: rows
rank by direct-dependent count (reverse-live-graph in-degree, O(e)), then
existing iskind/`dwv`/natkey keys; the `2~` sort-key line is updated
accordingly. DONE-NOTE CORRECTION (menu.20260817-133412-064): the filing's
monotonicity claim ("direct count is monotone in transitive, so relative
order is preserved") is TRUE only on strict-DAG subgraphs and FALSE with
convergent fans -- the real board's witness is TOOL-343 (7 direct deps,
blocked, 0 transitive dependents): under transitive `cnt` it ranked behind
every not-done row that frees anything; under `dcnt` its 7 edges lift it
into the live band. The measured real-board diff is a WITHIN-WAVE re-ranking
of the not-done band (pins, waves, availability, claimability untouched; the
not-done/done partition identical), which the brief's clause "only display
order within a wave may shift" covers -- but the "preserved" sentence above
it was wrong as filed and is corrected here so the next agent does not
re-derive the witness. Every selftest fixture (strict DAGs: chains,
diamonds, fans) preserved its pinned order exactly; the suite passed
1446/1446 with no fixture edit, which is the empirical bound on the shift. (2) `cmd_status`'s "what claiming X frees" (:2091-2116) computes
dependents by per-source BFS over the live reverse graph (linear memory, one
visited-set per pass) -- no `reach[ii,jj]` array. (3) `cmd_lint` keeps
full-graph (done-inclusive) semantics for cycle truth, but the pass is
live-id compacted (loops over a compacted live-id list where semantics
allow) and bounded with the `:573` passes-cap idiom plus a reach-pair
ceiling; hitting the cap exits with a named error, never a hang. (4) Redundant
-edge advisory queries ((other,dep) in reach, `:2720`) are answered by
early-exit BFS from `other`, or by the bounded full closure -- the claimer
picks, and says which in the done note. (5) Selftest passes backgrounded with
a log; `task.sh status`, `next`, `lint`, `roadmap` all produce output on the
real board with no behaviour change except row order within a wave (which
nothing load-bearing reads). (6) `git grep -n 'reach\[' scripts/task.sh`
returns zero or one bounded site.

**What it must not do.** Must NOT change which graph lint closes over: cycle
detection and the redundant-edge advisory need done-inclusive edges (a cycle
through done history still makes a row unclaimable; filtering done rows out
would report it clean). Must NOT add an external `timeout(1)` wrapper --
absent on stock macOS, and the repo floor is bash 3.2; the bound lives inside
awk. Must NOT touch the roadmap dataset derivation (TOOL-386's consumer
contract) beyond the algorithm swap -- output schema unchanged. Must NOT
"fix" the roadmap copy's duplication here; TOOL-397 owns that, and this row's
diff should leave the copies textually mergeable. Must NOT change
claimability semantics: any row claimable before stays claimable after; only
display order within a wave may shift.

**The extension it leaves room for (D12).** The per-site algorithm split
(delete/BFS/bounded) is chosen so a future board of genuinely thousands of
rows needs no re-derivation: BFS-per-source is the shape any incremental
reachability index would slot into. No further extension named; the simpler
design wins on the rest.
