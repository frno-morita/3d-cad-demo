### TOOL-392 -- Progress indication for the long-running gates, TTY-gated and overhead-free when piped: selftest prints a chunk counter (N/14, names from its own @chunk manifest + per-chunk log tails, so 'stuck on chunk 4' is visible instead of a silent multi-minute wait); task.sh's test_totals gains a per-binary progress line (binary k/M as cargo's 'Compiling/Running' lines stream past -- done, check:core and a TOOL-385-piped test:core:quiet all inherit it); land/finish name their current step (commit/land/queue) since each is seconds, not minutes. User-ordered 2026-08-17: 'mostly for me as a user... so I can see the progress.' Hard rules: nothing on stderr/stdout when ! -t 1 (CI logs and OUT captures keep their exact current shape -- the selftest greps them), no spinner threads, no new deps (D22), no changing any printed line a test greps; selftest pins that piped output is byte-identical with the feature on ... done 2026-08-17

Filed by zephyr.20260817-113936-5b4 on 2026-08-17 via `task.sh file` (TOOL-98).
Raised at the user's direction, mid-TOOL-350: "Would it be hard to implement
so that selftest, pnpm test:core:quiet, finish, land etc show a progression
loader (like a loading bar or something summing up where it is)? It's mostly
for me as a user but would be nice to have so I can see the progress." — and
then, on being offered an idea row: "Not just idea, a real task."

**The evidence.** The four gates a user (or an agent) sits in front of give
no position signal at all:

- `scripts/task_selftest.sh` runs ~5-8 minutes as 14 chunks, up to 4 at once
  (selftest chunk manifest, `# @chunk` markers at scripts/task_selftest.sh:2196
  onward; per-chunk timings printed only at the END, e.g.
  `chunks: 1:38s 2:24s ...`). While it runs the log grows invisibly; the
  measured failure mode is AGENTS.md's own: a wedged fixture "burns the turn
  to the harness timeout with nothing captured", and a human watching a
  terminal cannot tell chunk 3-of-14 from a wedge.
- `cargo test --workspace` (behind `pnpm test:core`, `test:core:quiet`,
  `check:core`, and `done`) runs 13 test binaries serially, printing one
  `Running unittests ...` line per binary. The count of binaries is knowable
  in advance (`cargo test --no-run` / the manifest list), so a "binary k/13"
  line is derivable from the stream itself.
- `land`/`finish` are seconds each, not minutes — what they need is not a bar
  but their current step named as it starts (commit → land → queue block),
  which `finish`'s sequencer currently prints only per-command, not as a
  position ("step 2 of 3").

The repo ALREADY has the two consumable totals: the selftest knows its chunk
count statically (14 today, derived from its own manifest at line ~1390), and
`test_totals()` in scripts/task.sh (~line 4179) already parses every
`test result:` line — TOOL-385 exposes that parser as a subcommand, which is
why this row deps it: a progress line "binary k/M" and TOOL-385's final
TOTAL are the same stream read, and two parsers of one line-shape is the
exact duplication TOOL-385's brief refuses.

**What done looks like.**

1. **TTY-gated, always.** Every progress byte is emitted only when stderr/stdout
   is a terminal (`[[ -t 1 ]]` / `[[ -t 2 ]]` test at the emission point).
   Piped output — CI logs, `OUT="$(...)"` captures in the selftest itself,
   `2>&1 | tail` — is byte-identical to today. This is the hard rule the
   title carries, and the selftest pin (below) is what makes it stick: the
   suite greps captured output in ~100 places, so a leak fails loudly.
2. **Selftest chunk counter.** As each chunk starts/finishes, one stderr line:
   `[chunk k/14] <first-section-name> (running: 3)` — the chunk list and the
   per-chunk section names come from the suite's OWN `# @chunk` manifest, not
   a second copy. A stall is then diagnosable by inspection: the last printed
   chunk is the suspect. Cheap version is the whole ask: no ETA, no bar.
3. **Cargo binary counter in task.sh.** Where task.sh streams cargo test
   output (the done gate, and any TOOL-385 pipe), a `Running unittests` line
   bumps a k/M counter on stderr (M from a `cargo test --no-run`-free source:
   count of `Running` lines is k, and M can be the count of test targets from
   the workspace metadata or simply left as "binary k" if M proves fragile —
   the position, not the denominator, is the user's ask). One read of the
   stream, no re-run of cargo.
4. **finish/land step naming.** `finish` prints `== commit / land / queue ==`
   step headers as it enters each (it is a thin sequencer; the headers are
   three echo lines). `land`'s rebase-and-regate path already prints; name
   the attempts ("land attempt k/N").
5. **Selftest pins.** (a) A run with stdout piped (the suite's own mode)
   emits none of the new lines — grep the captured log for the progress
   prefix and find zero. (b) The chunk-counter logic emits `k/14`-shaped
   lines against a fixture manifest when forced on (an env override like
   `AURORA_PROGRESS=1` flips the TTY test for the test's benefit — the
   override is the test seam, documented in AGENTS.md).
6. AGENTS.md's Commands table notes the progress behaviour and the
   `AURORA_PROGRESS` override in one line each.

**What it must not do.**

- **No output-shape change when piped** — the selftest greps `OUT` captures
  and CI diffs logs; a single new byte in a captured stream reddens the
  suite. Everything new is TTY-only, and the default-off-when-piped property
  is itself pinned.
- **No new dependencies, no spinner/bar library** (D22) — bash built-ins and
  `\r`-erasure at most. No threads, no `tput` dependency (fall back silently
  when absent).
- **No second `test result:` parser** — the k/M counter reads the stream
  cargo is already producing; the TOTAL stays TOOL-385's `test_totals`.
- **Do not touch the done gate's semantics, the green cache (TOOL-102), or
  the selftest's chunk scheduler** — this annotates what runs, it reorders
  nothing. Do not slow the piped path measurably (the TTY test is one
  `[[ -t ]]` per emission point, never per line of cargo output in the hot
  path — hoist it).
- Respect the rows it deps on: TOOL-385 (the parser it reuses), TOOL-386
  (roadmap subcommand touching the same dispatch), TOOL-388 (mktemp cleanup
  in the same call sites), TOOL-389 (awk local-list hygiene — any awk this
  row adds declares its locals, which TOOL-389's lint will check).

**The extension it leaves room for (D12).** Once the TTY-gated emission
helper exists (`progress_enabled && printf ... >&2`), the same helper serves:
`done`'s four legs ("leg 2/4 clippy"), the land regate's cargo re-run, and a
future `check:core --progress` — each an additive call site, none a rewrite.
The `AURORA_PROGRESS` env seam is also the CI-debugging tool (force it on in
a CI log when a chunk wedges — the exact 2026-08-17 awk-wedge diagnosis AGENTS.md
describes would have printed its chunk). If a real loading BAR is ever wanted
(true percentage), the k/M counters already provide the numerator; the bar is
a rendering change at the same call sites.
