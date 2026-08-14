### TOOL-205 -- Export the registry's command names to the chrome and pass them to CommandLine's commandNames prop, making idle-prompt completion live for every registered command (Section, Offset, SiteLocation, Level, Units, Contour, ImportTerrain) -- one boundary getter over Registry plus one prop at the `<CommandLine>` mount in `src/lib/components/AppShell.svelte`; extend the TOOL-50/53 reachability gate so a performed command cannot ship dark to completion (eval panel 2026-08-14, usability T1)

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `src/lib/components/CommandLine.svelte` takes a
**The evidence.** `src/lib/components/CommandLine.svelte#commandNames` takes a
`commandNames` prop whose own comment says it is "empty today... completing a
command name needs the registry's list to cross from Rust, which is one future
export in wasm_api.rs" — the dropdown, keyboard navigation and scrolling have
existed since `1.11`. `src/lib/components/AppShell.svelte` mounts it
passing nothing (`<CommandLine bind:this={commandLine} />`). The registry
already enumerates (`crate/src/command/registry.rs#fn iter`). Every
typed-only command — Section, Offset, SiteLocation, Level, Units, Contour,
ImportTerrain, CPlane — is invisible to a click-first user today; the
usability seat of the 2026-08-14 eval panel measured this as the cheapest
first-session fix available.
passing nothing. The registry already enumerates
(`crate/src/command/registry.rs#impl Registry`). Every typed-only command — Section,
Offset, SiteLocation, Level, Units, Contour, ImportTerrain, CPlane — is
invisible to a click-first user today; the usability seat of the 2026-08-14
eval panel measured this as the cheapest first-session fix available.

**What done looks like.** Typing a letter at the idle prompt offers the
matching registered command names. `crate/tests/registry_reachability.rs`
gains a case asserting the boundary export lists every registered name, so a
future performed command cannot ship dark to completion (TOOL-50/53's gate,
extended one surface).

**What it must not do.** One getter over `Registry`, one prop — no per-command
button row, no completion of *arguments* (names only). The chrome stays thin
(invariant 6): the list crosses once at startup or on demand, never per frame.

**The extension it leaves room for (D12).** Argument/option completion is the
named extension; the export returning names (not a flat string) leaves room
for it without a breaking change.
