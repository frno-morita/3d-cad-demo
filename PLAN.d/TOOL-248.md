### TOOL-248 -- mint: fail or re-mint when a same-stem session already holds a live reservation -- two concurrent kimik3 sessions (2026-08-15) each believed they held IDEA-260: one filed a real row (landed 826b3ed), the other burned the number as never-filed, leaving a burn ref contradicting a live row until the user retracted it by hand. mint reserves on the board but the number is still free when a second same-stem session checks, so both proceed. Ownership keys on the stem (AGENTS.md), so a minted reservation should exclude a concurrent same-stem mint regardless of claim state. NOTE: this is INDEPENDENT of the quiet-tree rule -- both sessions were claimless/quiet and still collided, so TOOL-247's assertion cannot prevent it; the mint CAS itself must … done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Measured 2026-08-15. Two concurrent `kimik3` sessions each
believed they held IDEA-260. One minted it at 06:09:50Z and filed a real row
(`.aurora/ideas.d/IDEA-260.tsv`, a task_selftest prelude-guard idea, landed
in commit `826b3ed`). The other — this session — minted a reservation for
the *same number* and, finding no row filed under it in its own tree, burned
IDEA-260 at 06:46:14Z as "never filed." The result was a board burn ref
(`refs/aurora/burns/IDEA-260`) directly contradicting a live, legitimately
landed row, which stood until the user retracted the burn by hand
(`git push board :refs/aurora/burns/IDEA-260`). The mechanism gap: `mint`
reserves on the board, but the number is still *free* when a second
same-stem session checks, so both proceed — the reservation is not a hard
lock against a concurrent same-stem mint. AGENTS.md keys ownership on the
**stem** (everything before the first dot), so two `kimik3.*` sessions are
the same owner for claim purposes — and that is exactly why neither was
warned.

**What done looks like.** `mint` (task or idea) fails — or transparently
re-mints the next number — when a same-stem session already holds a live,
unexpired reservation, regardless of either session's claim state. A
same-stem concurrent mint can no longer produce two holders of one number.
A test or selftest leg exercises the collision: two same-stem mints, the
second is refused or re-numbered, and the board never carries two live
reservations for one id.

**What it must not do.** This is INDEPENDENT of the quiet-tree rule
(TOOL-247): both 2026-08-15 sessions were claimless/quiet and *still*
collided, so no amount of quiet-tree assertion prevents it — the mint CAS
itself must enforce the exclusion. Do not key the lock on anything but the
stem (claims already key on stem; widening to full session id re-opens the
race, narrowing to claim state misses the claimless case). Do not change
burn semantics — a legitimately burned, never-filed id still burns; this
row only stops two live holders of one number. Do not break the atomic
mint (TOOL-52: read-and-pick is how TOOL-33 double-landed) — the same-stem
check rides the same CAS, it is not a separate read-then-write.

**The extension it leaves room for (D12).** The same-stem reservation record
this row consults is the seam for a future "session registry" (which
sessions are live under a stem right now) — the orchestration stats work
already half-knows this from the claims/mine data. Named, not built: this
row fixes the mint race; a registry is its own row if the stats pass ever
needs it live.
