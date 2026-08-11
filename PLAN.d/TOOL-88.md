### TOOL-88 — Refresh README.md to the state the repo actually shipped … done 2026-08-11

`README.md` has not been touched since `986c4ba`, the second commit in the
repo. 187 rows have gone `done` since. It is now the only document that
describes a version of Aurora that no longer exists, and one of its
instructions is actively harmful.

#### The evidence

Read against the tree as it stands:

1. **It tells contributors to run a banned command.** `README.md### Adding UI
   components` said, as its whole content, to run
   `pnpm dlx shadcn-svelte@latest add <component>`. `AGENTS.md` ("Never
   `npx`, `pnpm dlx`, or `npm install <pkg>`", D22) bans exactly that string
   as a hard rule, because `dlx` reads none of the three pnpm guards
   (`minimumReleaseAge`, `onlyBuiltDependencies`, lockfile pinning). The
   README is the first file a new contributor opens, so the repo currently
   documents the one action it forbids. This line is the reason the row is
   worth a session on its own.
2. **The architecture tree is wrong at the top level.** `README.md### Architecture`
   listed `geometry/`, `camera.rs`, `uniforms.rs`, `renderer.rs`, `scene.rs`
   and `wasm_api.rs`. The tree also holds `kernel/`, `model/`, `command/`,
   `persist/`, `cplane.rs`, `gumball.rs`, `pick.rs` and `snap.rs` — the
   substrate `PLAN.md`'s "You are here" calls the core of the project — none
   of which the README mentions.
3. **`wasm_api.rs` is a directory.** Since `TOOL-64` the boundary is
   `crate-wasm/src/wasm_api/` with eleven modules (`app`, `mirrors`, `view`,
   `draw`, `commands`, `pointer`, `gumball`, `objects`, `document`,
   `export`, `mod`). The README names a single file.
4. **The Svelte layer is stale too.** The same tree missed
   `src/lib/aurora/persistence.ts` and the `CommandLine`, `FileMenu`,
   `RecoveryPrompt` and `SnapBar` components.
5. **The scripts table is missing four entries.** `README.md### Scripts` lacked
   `test:core:quiet`, `lint:core`, `verify:supply-chain` and
   `build:wasm:dev`, all present in `package.json`. `test:core:quiet` is the
   one AGENTS.md tells agents to prefer mid-session.
6. **The feature description stops at orbit/pan/zoom.**
   `README.md### Viewport controls` documented three mouse inputs and a
   projection toggle. `PLAN.md` describes a working typed-first v0: six
   drawing commands, osnaps, Ortho/Planar, selection with a gumball,
   undo/redo, save/load/autosave with recovery, and export. The "early
   prototype under active design" status line in `README.md` understated the
   same thing.
7. **Parallel development is undocumented.** Nothing in the README mentions
   `scripts/task.sh`, the task board, or the workspace model, so a reader
   cannot tell how work is coordinated here.

#### What done looks like

`README.md` describes the repo as it is:

- The `pnpm dlx` line is gone, replaced by the actual supported route for
  adding a shadcn-svelte component, with a pointer to D22's rule so the next
  person does not reinstate it. If no offline route exists, the section says
  plainly that adding components requires the user's decision, and why —
  do not invent a command that was not verified to run.
- The architecture tree matches `ls crate/src` and `ls -R src/lib`, with
  `wasm_api/` shown as a directory. Per-file one-line descriptions stay
  short; the module map in `crate-wasm/src/wasm_api/mod.rs` is not duplicated.
- The scripts table matches `package.json`, and notes that
  `pnpm test:core:quiet` is the one to run mid-session.
- The feature list reflects the shipped v0, and the status line no longer
  says "early prototype".
- A short "Parallel development" section points at `AGENTS.md` and
  `scripts/task.sh` without restating the workflow — one link, not a copy.
- Every claim in the file was checked against the tree in this session.
  Nothing is asserted from `PLAN.md` alone: `PLAN.md` records intent at the
  time of writing, and this row exists because that drifts.

#### What it must not do

- **Own `README.md` and nothing else.** The row's `files` column is one
  file. `PLAN.md` and the session log are the standing finishing ritual and
  are not owned by this row; `AGENTS.md`, `package.json` and anything under
  `crate/` or `src/` are other rows' files. If the README cannot be made
  true without changing one of them — for example if a script named in the
  table is genuinely wrong — report it, file a row, do not edit.
- **Do not restate `AGENTS.md` or `PLAN.md`.** Those two are the durable
  rules and the living roadmap. A README that copies them becomes a third
  thing to keep in sync, which is how this row was created. Link, and keep
  the README to what a newcomer needs before they read either.
- **Do not tick or re-derive roadmap state.** No counts, no done-lists, no
  phase checklists in the README — D41 removed exactly those from `PLAN.md`
  after they went stale three times in two days, and a copy in the README
  would fail the same way faster. Point at `./scripts/task.sh status`.
- **No new dependency, no doc tooling.** Prose only.

#### The extension it leaves room for (D12)

Keep the structural facts (the tree, the scripts table) in their own
sections rather than woven through prose, so the eventual generated-from-
source version — the module map already lives in
`crate-wasm/src/wasm_api/mod.rs` — can replace one section without a rewrite.
That is a shape, not a build: write the prose by hand today, and do not add
a generator as part of this row.

#### What shipped (2026-08-11)

The rewrite went out as designed, and reading the tree turned up two errors
the filing session had not seen — both fixed in `README.md`, both worth
recording because they are the same failure mode as the seven above:

- **The `.npmrc` note was documenting a setting that does not work there.**
  The old README asserted `enable-pre-post-scripts=false` is set in
  `.npmrc`. `.npmrc` itself now carries a long note saying that key was DEAD
  in that file — pnpm 11 never read it, npm warned about it — and that it
  lives in `pnpm-workspace.yaml` as `enablePrePostScripts: false`. The
  README was repeating the broken arrangement as if it were the protection.
  It now has a `## Supply-chain hardening` section describing the three
  guards where they actually live, which is also where the `dlx` ban is
  argued rather than asserted.
- **The export surface is five formats, not three.** `PLAN.md` and
  `crate-wasm/src/wasm_api/mod.rs`'s own module table both say "glTF, OBJ, STL and
  DXF"; `crate-wasm/src/wasm_api/export.rs` also exports `export_ifc`. The README
  says five. `mod.rs`'s table is stale by one and belongs to whoever owns
  that file — not fixed here, and not worth a row on its own.

The `pnpm dlx` line is gone. No replacement command was invented: the CLI is
not in `devDependencies`, nothing offline was verified to work, so the
section says adding a component is a deliberate decision (add the CLI to
`devDependencies`, or vendor the source) and to ask first — which is what
the "done" condition above required when no offline route exists.
