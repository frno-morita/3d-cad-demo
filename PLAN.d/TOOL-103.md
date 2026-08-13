### TOOL-103 — `board_resync` reads the board's blobs in one batch, not one process each … done 2026-08-13

Sized by the `task_selftest.sh` evaluation of 2026-08-12, which measured it while
accounting for the suite's process count.

**The evidence.** `board_resync` (`scripts/task.sh#board_resync`) walks three ref
namespaces — claims, ids, burns — and for each ref spawns its own
`git cat-file blob`, then two to four `sed`/`head`/`tr` processes to pull three
or four fields out of the result. Counted with a PATH shim on this repo:

- one `./scripts/task.sh status` spawns **109 git processes, 95 of them
  `cat-file blob`**, and takes **1.72–1.95 s**;
- the full selftest spawns **11,053 git processes** across 602 `task.sh`
  invocations — **18.4 git processes per invocation** — and its wall time is
  `user 48 s + sys 76 s`, i.e. dominated by process creation rather than work.

At ~2 ms per git process that is ~0.2 s of pure spawn cost on **every**
`task.sh` command, growing linearly with the number of live refs.

The fix is already written in the same file: `scripts/task.sh#cmd_events` reads
its blobs with a single `git cat-file --batch` and says why in its own comment.
The three resync loops predate it.

This is the latency half of a cost the repo has already priced. The
task-orchestration evaluation of 2026-08-12 measured `task.sh` at **20.5 % of
every assistant turn this repo has ever taken** (3,726 of 18,187) and attacked
the call *count*; nothing has yet attacked the per-call duration, and the two
multiply.

**What done looks like.**

1. `board_resync` issues **one** `cat-file --batch` per namespace at most — the
   ref list already comes from a single `for-each-ref`, so the object names are
   in hand — and parses the batch stream in one `awk` rather than a `sed` per
   field.
2. `./scripts/task.sh status` on the current board spawns an order of magnitude
   fewer git processes than the 109 measured above, and the wall time is
   reported before and after.
3. **Behaviour is bit-identical.** `status`, `next`, `claims`, `mine` and `lint`
   print byte-for-byte what they printed before the change, on the real board —
   that comparison is the acceptance test, and it is cheap to run.
4. The selftest stays green and keeps proving the field-sanitising the loops do
   today: `by`/`at` are allowlisted through `tr -cd`, and a burn `reason` may not
   smuggle a separator into lint's records — `TOOL-99`'s `evil,name;here` fixture
   is the case that must still pass.

**What it must not do.**

- **Do not weaken the sanitising to make the batch parse tidy.** Those `tr -cd`
  filters are what stop a board blob written by another agent from corrupting a
  record; the fields must come out of the batch stream with the same character
  classes they have today.
- Do not change what is fetched, when, or the retry/refusal behaviour around it
  (D73's "unreachable board refuses, never guesses"). This row is the read after
  the fetch, nothing else.
- Do not touch the claim, mint, land or sweep flows.
- Do not add a caching layer over the snapshot. The memoized entry-time snapshot
  is already deliberately re-read on every `--wait` attempt
  (`scripts/task.sh#run_verification`'s caller) because the answer changes as
  neighbours land; making the read cheap is the point, not making it rarer.

**The extension it leaves room for (D12).** A single-batch reader is also what a
board with hundreds of live refs needs — the cost today is linear in refs and the
namespaces only grow — so keep the parse in one function per namespace rather
than inlining it into `board_resync`'s body.
