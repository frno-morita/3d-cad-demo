### TOOL-400 -- Print the closure input size (nid) in status/roadmap/lint output headers: the 27G wedge was invisible because nid is never surfaced

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass's Churn & Review-Cost seat. Depends on TOOL-395 (same awk
regions).

**The evidence.** On 2026-08-17 a stale D75 workspace snapshot fed ~500 rows
(461 done + 41 live) into the board-order closure; three orphaned sorts grew
to 27G/20G/11G over ~3 HOURS before anyone noticed, because nothing in any
output names how many rows the graph walk actually processed. The live board
is 41 not-done rows; a stale snapshot is ~12x that, and the difference is
currently invisible without `ps`. One printf makes the NEXT stale snapshot
observable in the output itself.

**What done looks like.** `task.sh status`, `roadmap`, and `lint` each print
the graph input size in their header/summary line (rows read / not-done /
done-markers, e.g. `graph: 503 rows (42 live, 461 done)`). The numbers come
from the counts the awk already computes (nid/nnotdone), so this is additive
printf work only. Selftest fixtures that pin those headers are updated in
the same diff.

**What it must not do.** Must NOT change any machine-consumed field of the
roadmap dataset (TOOL-386's consumer contract): the count goes in a header
or comment line the derivation already treats as presentation, never in the
row schema. Must NOT add a refusal or threshold -- TOOL-395's cap owns
governance; this row is observability only.

**The extension it leaves room for (D12).** None named; a future
`--verbose` graph-stats flag is speculative. The simpler design wins.
