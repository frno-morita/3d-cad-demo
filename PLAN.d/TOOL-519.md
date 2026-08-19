### TOOL-519 -- WGSL uniformity gate (TOOL-515) models the browser validator, but the model and implementation share assumptions, so each repair verifies green against the SAME incomplete model that produced it; the browser then finds the next position the class occupies (TOOL-516 call-site, TOOL-518 callee-early-exit, both user-reported black viewports 2026-08-19). Enumerate the FULL space of where a derivative-needing call can sit in non-uniform control flow (call-site if/switch, callee body reached in uniform flow, early-exit return/discard contaminating the rest of a block, short-circuit && and || desugared to nested ifs, loop break-if, nested combinations) and write one failing-then-passing fixture per position in crate-wasm/tests/shaders.rs, so the gate models the whole class instead of chasing it one browser crash at a time. Investigate cross-checking against Tint/Dawn uniformity analysis if a host-runnable validator exists (the model-vs-oracle trap: our gate is a hand model of the browser validator and a shared assumption makes both green while the browser rejects)

Filed by glimmer.20260819-090715-66a on 2026-08-19 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
