### TOOL-521 -- Param typed verb (creates command/tools/param.rs): claims registry.rs's RESERVED_TOKENS 'Param' entry the day the model exists (TOOL-448's recorded fallback) -- add/set/list over Document::add_param/set_param/params, one undo record each, ParamError relayed; SCRIPT_RUNNABLE + boundary registration; the RecipeEditTool pattern. Runs INSIDE the Explode arc's commands.rs chain (TOOL-508 relay before this feature row, TOOL-419's x-token twin ahead of it) and before TOOL-297's grammar freeze (297 amended to dep on this row) -- the committee's recorded order: the freeze ships able to spell the whole RecipeEdit/Param family

Filed by keogram.20260819-200238-c18 on 2026-08-19 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-449 landed the model this verb edits:
`Document::add_param` / `Document::set_param` / `Document::params` /
`Document::param_display` over `crate/src/model/document.rs`'s
`params: BTreeMap<String, ParamValue>`, with `ParamError`
(Duplicate/Unknown/InvalidValue) the refusal vocabulary. What does not exist
is the *typed command* spelling it: the 2026-08-18 committee's comp-design
seat recorded "grammar v1 must be able to spell the RecipeEdit/Param verb
family before the freeze, **or version-reserve their spellings via
RESERVED_TOKENS**", TOOL-448 took the fallback half (registry.rs's
`RESERVED_TOKENS` holds `Param` — "reserved for the document-parameter verbs
(TOOL-449)", its doc comment stating the claim is "removing this line the day
the model exists"), and the model now exists. Every other document mutation
is already a typed command (`SetProperty`, `Levels`, `RecipeEdit`); the param
add/set/list is the one the committee named and the only one still unspellable.

**What done looks like.** A new tool, `crate/src/command/tools/param.rs`
(`ParamTool`), spelling the three sub-verbs over the model TOOL-449 landed —
the `RecipeEditTool` pattern (TOOL-448): one-shot and options-driven
(`begin` → `Step::Commit`), so the runner's one-undo-record rule applies
structurally. `Param add Name=Width Value=0.3` (a length in the display unit,
stored in metres, D8; the kind read off the value's unit suffix — `0.3` a
length, `45deg` an angle, `3` a number, `true`/`false` a boolean, quoted a
text), `Param set Name=Width Value=0.45`, `Param list` echoing
`Document::param_display`'s `name = value` rows in ascending name order.
Refusals relay `ParamError` whole through the tool's error channel
(`Duplicate`/`Unknown`/`InvalidValue`), exactly as `RecipeEdit` relays
`RegenError`. The tool removes the `Param` entry from `RESERVED_TOKENS`
(claiming the token, the doc comment's own words), registers at the boundary
(`command_registry`, the registry-reachability gate green), and joins
`session.rs`'s `SCRIPT_RUNNABLE` so a headless script may drive it. The
committee's order is preserved structurally: this row runs inside the Explode
arc's `commands.rs` chain (after TOOL-508's relay and TOOL-419's x-token
twin, before TOOL-420's curves extension) and TOOL-297's grammar freeze deps
on it — the freeze ships able to spell the whole RecipeEdit/Param family.

**What it must not do.** No expression parsing — a `Value=` is a literal
scalar (v1 params may NOT reference params, TOOL-449's construction), and
TOOL-450's expression field on recipe slots is where `$name` references and
arithmetic arrive, gated and acyclic, its own row. No `Param remove` — the
model has no `remove_param` (TOOL-449 shipped add/set/list only; a remove is
a new model door with an orphaning question TOOL-450's bindings must answer
first, and inventing the door here pre-empts that row). No schema or wire
work — the store and its codec are TOOL-449's, done. No edit to
`RESERVED_TOKENS` beyond removing the one line this row claims.

**The extension it leaves room for (D12).** Named and on the board: (1)
TOOL-450 — the expression field turns `Value=` from a literal into an expr
slot (accepting `$name` and `+ - * /` is backwards-compatible, withdrawing
the literal form is not), and this row's literal-first parser is the floor
that grammar extends; (2) TOOL-483 — option sets are named valuations over
this store, a `Param option A` sub-verb beside these three, additive in the
same tool; (3) TOOL-297 — the grammar freeze this row feeds, the schema
gaining the `Param` spelling from the registry the day it lands. The row
leaves room by keeping the sub-verb surface open (a fourth sub-verb is one
more arm) and by claiming rather than withdrawing the reserved token — the
reservation did its job exactly once, which is what a reservation is for.
