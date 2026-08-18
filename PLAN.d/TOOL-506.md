### TOOL-506 -- file.rs decode validates open shell roots: run validate_shell_root over every open shell the way validate_solid already runs per solid (TOOL-421) -- today a hostile file's sheet bodies enter unvalidated through the one path whose contract (PERSISTENCE.md 4.3 rule 3) is that no invariant-violating state enters the app by load

Filed by penumbra.20260818-075630-789 on 2026-08-18 via `task.sh file` (TOOL-98),
while landing TOOL-421 — the row that made the gap reachable.

**The evidence.** `crate/src/persist/file.rs#fn decode` runs
`validate_solid` over every solid before accepting a file and refuses on the
first defect (`LoadError::InvalidTopology`) — that loop is the §4.3 rule-3
contract in code. Since TOOL-421 the TOPO chunk also carries **open shell
roots** (the shell-root tail in `crate/src/persist/topo.rs`), and no solid
reaches them: a hostile file can claim any face set is an open shell — empty,
disconnected, three-uses-per-edge, self-crossing loops — and `decode` accepts
it without a single validator running. The validator exists and is exactly
shaped for the job (`crate/src/kernel/topo/validate.rs#fn validate_shell_root`,
same all-defects contract as `validate_solid`); nothing calls it on load.

**What done looks like.** `decode` walks the shells arena once and, for every
shell with `Shell::is_open()` true, refuses the file unless
`validate_shell_root` returns empty — the same shape as the solids loop
beside it, with a `LoadError` that names the shell (widening
`InvalidTopology` or a sibling variant, whichever `error.rs`'s owner prefers;
the variant choice is this row's one decision). A test decodes a tampered
tail claiming a defective open shell and asserts the refusal.

**What it must not do.** Do not validate closed shells outside their solids
(rootless closed shells are scratch by design — `Topology::remove_solid`'s
doc). Do not relax or duplicate any validator logic in persist — the call is
one loop and one error mapping. Do not touch `persist/topo.rs`'s codec
(TOOL-507 orders separately) or the model layer (TOOL-422's lane).

**The extension it leaves room for (D12).** TOOL-422's sheet elements load
through this same gate, so the loop lands once and every future producer of
shell roots (imported patches, explode pieces) is covered without a second
decision.
