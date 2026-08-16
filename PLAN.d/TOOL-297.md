### TOOL-297 -- Machine-readable command grammar: registry to JSON schema, served by aurora-service

Filed by the 2026-08-16 Innovation evaluation pass (P6). Deps: TOOL-295 (run —
the grammar's execution endpoint) + TOOL-296 (shares the service bin).

**The evidence.** The registry's spec table already IS a grammar:
`CommandSpec` exposes `name`/`aliases`/`options` (registry.rs:55-97),
`Registry::iter` (registry.rs:404) walks them, and `alias_plan`/`RESERVED_TOKENS`
are already pure. What this exports is the structural fact underneath: the
grammar an agent consumes and the UI a human drives are one parser and one
state machine (the no-drift property — Retrofitting it onto a UI-first command
layer is a re-platforming, which is why no incumbent can announce it).
Combined with TOOL-295, "text a wall into existence" is a curl call. The NAMED
COST, priced by the chair and the moat seat: the grammar becomes the THIRD
frozen compatibility surface (after container format and CLI flags/report
shapes) — frozen at ~30 commands is the cheapest it will ever be, and the moat
seat's T3 (frozen-surface index with a lint leg, currently unfilled) is the
fence-building companion.

**What done looks like.** `aurora-service grammar` (or equivalent) emits the
registry as versioned JSON schema (command names, aliases, option tables,
reserved tokens); the boundary's `Commands` output can be machine-shaped from
the same source; a test pins that the schema and the registry cannot drift
(schema generated FROM the registry, never maintained beside it).

**What it must not do.** Do not hand-maintain a schema file — generated or it
drifts. Do not freeze beyond the registry's actual content (option semantics
stay in the specs, not duplicated into the schema). Do not version-promise
input forms that are still reserved (`<45`, negative distance — D12's
reservations stay reserved).

**The extension it leaves room for (D12).** The grammar is what an LLM tool-
call surface, a future REPL, and the T4 provenance chunk's "grammar version"
field all reference.
