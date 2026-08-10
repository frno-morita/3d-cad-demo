### TOOL-52 — `task.sh` mints ids, so filings stop colliding (promoted from `IDEA-148`, 2026-08-08) … done 2026-08-09

**Evidence.** Ids in both TSVs are chosen by *reading the file*, so concurrent
filings collide: two sessions filed `TOOL-33` on 2026-08-08 — `show` printed
both rows interleaved, `claim` reached only the first, and the second was
unclaimable and invisible on the board until a later session repaired it by
hand. The same day `3.6` and `TOOL-28` raced over `TOOL-36/-37/-40` within
minutes before one side jumped to `TOOL-45`, and `TOOL-51` was minted mid-triage
and burned unused. `scripts/task.sh#cmd_session` already mints session tags
atomically (`mkdir`), so the substrate exists in the same file.

**What done looks like.** A subcommand reserves the next id in a numeric family
atomically (`TOOL-<n>`, `IDEA-<n>`): two concurrent mints never print the same
id, and the selftest pins that in the failing direction the way
`scripts/task_selftest.sh` pins exit codes. `lint`'s guarantees survive: a
minted-but-not-yet-filed `IDEA` id must not read as a GAP to the gapless check,
so reservations live where `lint` can see them and count as filling their slot
(and a reservation abandoned without a row is reported, not silently forgiven —
`TOOL-51`'s case, made visible). The two filing skills' sequences name the
command where they currently say "next free"; that is why this row owns both
SKILL.md files.

**Must not.** Phase ids (`3.9`, `F4c`) stay hand-chosen — they are semantic, not
sequential. Do not renumber anything existing, do not touch
`.aurora/ideas-archive.tsv` (read-only; its ids are lint's floor), and do not
gate `done`, `claim` or `lint` on the mint having been used — advisory tooling,
`TOOL-7`'s precedent. Minting is not claiming: the subcommand needs no claim,
exactly like `session`.

**D12 room.** Key the reservation store by family so a third id family is an
argument, not a rewrite.

**Shipped** as `mint <task|idea> [who]` (`scripts/task.sh#cmd_mint`): mkdir on
`.aurora/ids/<id>` is the allocation, so a lost race advances to the next
number instead of sharing one; the floor (`scripts/task.sh#next_free_number`)
scans both TSVs, the frozen archive, the whole of PLAN.md (a withdrawn id's
only trace — `TOOL-51` re-measured), completion markers and prior records,
over-counting on purpose because a burned number is free and a reissued one is
the defect. The records are gitignored scratch like claims: a fresh clone
forgets only numbers no committed file names, which collide with nothing.
The gapless guarantee landed as the brief demanded, in two halves: a
**same-day** record fills its slot and is listed in `lint`'s queue block
("unfiled reservation(s) from today"), so the mint-to-append window is never
red; an **older** unfiled record is reported — `idea-gap`, attributed to its
minter, under the filed ceiling, and a new waivable **`mint-stale`** where
that check cannot see (any `TOOL-<n>`, an `IDEA-<n>` beyond the ceiling).
One trap found and pinned in the selftest: the landed-scan
(`scripts/task.sh#scan_filed_sources`) must exclude `# lint-waive:` lines, or
waiving a burned id writes the id into ideas.tsv, the record reads as landed,
and the waiver that cleared the finding is reported stale. The family map is
one `case` arm (kind → prefix), the D12 seam the brief named.

