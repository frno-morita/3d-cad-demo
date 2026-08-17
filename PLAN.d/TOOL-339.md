### TOOL-339 -- typecheck script: staleness guard on pkg/ vs crate-wasm/src mtime printing the IDEA-203 one-liner -- cold pnpm typecheck still prints phantom errors against a stale pkg/ (measured 36 on 2026-08-16, 23 on 2026-08-12); AGENTS.md documents the habit, the script should self-defend ... done 2026-08-17

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the General evaluation chair (P5), 2026-08-16.

**The evidence.** `svelte-check` reads the GENERATED pkg/*.d.ts, so a hand-run
`pnpm typecheck` compares the chrome against whatever WASM surface was last
built. Measured twice: 23 phantom errors on 2026-08-12 (IDEA-203's record) and
36 on 2026-08-16 (the General evaluation chair, fresh pass) — all naming methods
that exist in Rust. AGENTS.md documents the habit ("pnpm build:wasm:dev before
that typecheck, every time") and `task.sh done` handles it internally, but the
hand-run mid-session check still misleads and costs tokens weekly. A fresh
pkg/ costs ~10-14 s.

**What done looks like.** Running `pnpm typecheck` (or a `pretypecheck` hook)
with pkg/ missing or older than the newest crate-wasm/src source either builds
first or prints the IDEA-203 one-liner ("pkg/ is stale against crate-wasm/src;
run pnpm build:wasm:dev first — these errors are phantom, IDEA-203") and exits
non-zero BEFORE svelte-check emits its phantom list. A fresh pkg/ runs
svelte-check exactly as today.

**What it must not do.** Do not make the guard run the WASM build
unconditionally (~10-14 s on every typecheck is worse than the trap for agents
who just built). package.json only (plus whatever script file it references, if
any — keep it inside the repo's existing script conventions, no new
dependency). Do not touch `task.sh done`'s flow.

**The extension it leaves room for (D12).** None — a guard message; the simpler
design wins.
