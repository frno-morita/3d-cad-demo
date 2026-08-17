### TOOL-397 -- Merge the closure copies into one guarded shared awk helper (awk_overlap_fns precedent at :629); adjudicate the roadmap copy's verbatim-on-purpose intent (:2075) in the brief

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass. Depends on TOOL-395 (the algorithm fix) -- deduping first
would freeze the unbounded algorithm into a shared library.

**The evidence.** cite:unchecked -- line numbers quote the 2026-08-17 panel measurement, kept as written (TOOL-346). The closure logic lives at `scripts/task.sh:552-609`
(ordered_rows/status/next), `:2088-2110` (cmd_roadmap -- its comment at
`:2075` says it is the ordered_rows pass "verbatim" so the read-only dataset
cannot drift from board order), and `:2654-2720` (cmd_lint). The 2026-08-17
wedge was a COPY-DIVERGENCE bug: the live-row restriction the header documents
(`:453`) existed in one copy's intent and not in the loop bounds of the
others. The panel split on the count: Protocol/Selftest seats measured three
copies; the Churn seat measured two, calling the roadmap copy an INTENTIONAL
duplicate whose dedupe creates exactly the coupling the `:2075` comment
exists to prevent (the read-only dataset must not change behaviour when
board-ordering logic is touched). The `awk_overlap_fns`/`awk_xref_fns`
heredoc-helper pattern already exists (`:629`, `:3308`) and is the precedent
for one-copy-of-the-rule. The panel's Protocol seat also named a higher
ceiling: pure awk programs (no shell state) may move to `scripts/awk/*.awk`
resolved `$ROOT`-relative, which survives D75 worktrees via the existing
`BASH_SOURCE` derivation at `:41` (the chair's TOOL-255 path concern was
refuted: that machinery solves cross-tree string equality, not sibling
resolution).

**What done looks like.** cite:unchecked -- remaining `:NNN` quotes name the 2026-08-17 measurement sites (TOOL-346). Exactly ONE awk implementation of the board-graph
reachability/ordering kernel exists, carrying TOOL-395's guard, called from
every site that needs it; the claimer has adjudicated the roadmap question in
this brief before touching code: either (a) the roadmap copy joins the shared
helper and the `:2075` comment is updated to name it, or (b) the copy stays,
its comment is sharpened to say WHY divergence is load-bearing for the
dataset contract, and lint or a selftest leg asserts the two stay textually
in sync. Choice recorded here; (a) is the panel majority's lean, (b) is the
Churn seat's dissent. If the in-monolith heredoc proves awkward (per-call
END-block framing differs), the `scripts/awk/reach.awk` extraction is the
approved fallback -- and the selftest `cp` boxes (`task_selftest.sh:1107` et
al., ~28 SCRIPT_UNDER_TEST sites) are updated to stage the awk dir beside the
script copy.

**What it must not do.** Must NOT start before TOOL-395 lands (the dep edge
enforces it). Must NOT extract shell-state-bearing code -- the shared-state
coupling ($ROOT/$TASKS_D/$DONE/$PINS, ROWS_CACHE, claim table) is what makes
the full P3 split a bad trade, and it stays monolithic. Must NOT change any
output schema. Must NOT leave three near-copies that can diverge again: the
end state is one implementation or one implementation plus one guarded
intentional copy.

**The extension it leaves room for (D12).** If `scripts/awk/` is chosen, it
becomes the home for TOOL-399's lint.awk and any future pure-awk extraction;
choose the layout with that second tenant named.
