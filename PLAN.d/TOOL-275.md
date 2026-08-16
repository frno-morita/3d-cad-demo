### TOOL-275 -- Terrain refusals that cross as prompt.message read as records in the chrome: the importDem backstop refusal (objects.rs import_terrain_core Err arm) and a TerrainRefusal from the corners/Window= path (commands.rs place_import_terrain's Err arm) both end ImportTerrain Idle with the refusal sentence in message, so the chrome's fileNotice shows 'would retain ~X past the ceiling' in the muted record styling beside genuine import reports. The typed-path refusal is fine (prompt.error -> fileError, TOOL-220). Route these through the error channel too -- a refusal styling itself as a record is the same lie in the other direction (eval panel 2026-08-14, usability T-N1's other half) ... done 2026-08-16

Filed by shimmer.20260815-160132-062 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `App::settle` returned one `Option<String>` that
`Aurora::command_input` wrote into `PromptState::error`, while a completed
command's `Session::finish` clears the session's `message` — so a sentence a
finished command owed crossed as the *message* the session left behind (the
muted `fileNotice` record styling) and a refusal that ended the run read as a
record. `crate-wasm/src/wasm_api/commands.rs#fn place_import_terrain`'s memory
guard ("this import would retain ~X … past the ceiling") and
`crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core`'s backstop
("this terrain would retain ~X … and no decimation stride brings it under")
both returned that sentence as `Some(refusal)`, ending `ImportTerrain` `Idle`
with the refusal in `message` — the chrome's `#settleTerrainNotice` routed
`prompt.message` to `fileNotice`, styling the refusal beside genuine import
reports. The typed-path refusal (`All`/`Stride=`) already crossed
`prompt.error` (TOOL-220); these two did not.

**What done looks like.** `App::settle` returns a `Settled`
(`Silent`/`Refusal`/`Report`) so the channel is the type, not a convention.
`place_import_terrain` and `answer_import_terrain_window` return
`Result<Option<String>, String>` — `Ok(Some)` the import's report (the message
channel), `Err` a refusal (the error channel), `Ok(None)` the mid-flight
first-corner question. `Aurora::command_input` writes `Refusal` into
`prompt.error` (→ `fileError`) and `Report` into `prompt.message` (→
`fileNotice`). A refusal now reaches the destructive styling; a success report
keeps the record styling. `pnpm check:core` green, including the wasm32 clippy
leg — `wasm_api` is `#[cfg(target_arch = "wasm32")]`-gated, so host builds
compile none of it and the wasm32 leg is the only compile that reads this row.

**What it must not do.** No change to what any sentence *says* — only which
channel carries it. The `importDem` export's backstop was already a thrown JS
`Error` (→ `#reportFileError` → `fileError`); it needed no code change, only
the shared `Err` arm it funnels through. `pointer.rs` took one forced line
(`refusal.into_sentence()`): a click's sentence is always a refusal, so the
collapse is behaviour-preserving, and it is TOOL-272's file (done, not live),
not a conflict with any live claim.

**The extension it leaves room for (D12).** The `Settled` type is the room:
any future command whose late refusal must not read as a record routes through
`Settled::from_import`/`from_perform` the same way, and a report-bearing
performed command (today only listings) has `Settled::Report` already — no new
channel, no breaking change to `command_input`'s `PromptState` ABI.
