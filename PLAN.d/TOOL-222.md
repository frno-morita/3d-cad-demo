### TOOL-222 -- Commands command: a typeable listing of the registry's canonical names and aliases (Rhino ships CommandList/Help index; every seat types help eventually), so the 53-word vocabulary is discoverable from inside the product. The registry iterates cleanly (registry.rs:236-241); the work is one export and one display route. First-launch gap D6 is partly this (eval panel 2026-08-14, usability T2) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Rhino ships CommandList and the Help index; every seat types `help` eventually. Aurora's 53-command vocabulary is discoverable only by reading README; TOOL-205 makes idle-prompt completion live (the meta-fix) but a typeable listing is the other half -- completion helps when you know the first letter; a listing helps when you don't. The registry iterates cleanly (registry.rs:236-241); canonical names plus aliases are one export away.

**What done looks like.** `Commands` prints/lists the registry's canonical names (grouped or plain, claimer's choice, keeping the answer inside the existing prompt/message surface or a simple dropdown route -- no new furniture) with their aliases. Content comes from the live registry, never a hand-maintained list.

**What it must not do.** Not a searchable palette with new chrome (that is a bigger UX row; this is the typeable listing). No hand-maintained documentation table that drifts from the registry.

**The extension it leaves room for (D12).** The same registry-listing export feeds any future palette; alias display rides TOOL-212's table.

**A stale comment this row owns the file for (noted by flicker.20260815-151000-0c8 at TOOL-205's landing).** `src/lib/components/CommandLine.svelte`'s `commandNames` prop comment still says the list is "empty today... completing a command name needs the registry's list to cross from Rust, which is one future export" — TOOL-205 shipped that export (`Aurora::commandNames`) and the prop is live. Since this row already edits the file, fold the comment correction in: the dropdown's candidates now cross at startup via `state.svelte.ts`'s `commandNames`, read once on `attach` because registrations are startup-only.
