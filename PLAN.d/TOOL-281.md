### TOOL-281 -- Pin the di -> Distance unique prefix in Registry::alias_plan (TOOL-218 left it: registry.rs was not its file). One Prefix row + the gate asserts it; today di resolves Distance by unique prefix and a future D-word command steals it silently (D12). ... done 2026-08-15

Filed by equinox.20260815-203140-10f on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-218 shipped `Distance` registered with no alias: the
alias table (`Registry::alias_plan`, crate/src/command/registry.rs) was not in
that row's files, and its own brief said "alias decision rides TOOL-212's
table -- `di` is the Rhino form". Today `di` resolves `Distance` by unique
prefix alone (`Drape` and `Door` share only `d`), and TOOL-212's whole reason
for existing is that a relied-on unique prefix is a promise nobody pinned: a
future command starting `Di...` steals it with no error (registry.rs:250-278's
resolution order), the day after which `di` either breaks or goes ambiguous.

**What done looks like.** One `("di", "Distance", AliasPromise::Prefix)` row
in `alias_plan`, with the table's comment style. No edit to
crate/tests/registry_reachability.rs: its alias gate iterates
`Registry::alias_plan()` directly (registry_reachability.rs:2054), so the new
row is asserted the moment it exists. `cargo test -p aurora-kernel --test
registry_reachability` green.

**What it must not do.** Not an `Exact` alias: an alias once accepted cannot
be withdrawn (D12), and TOOL-218 did not teach `di` -- it shipped with the
prefix only, so pinning the prefix is the reversible direction. Do not pin
`dis` or longer forms: one taught token per command is the table's shape.

**The extension it leaves room for (D12).** The read-only query family
TOOL-218's brief names (Area/Radius/Angle) lands here the same way -- each
ships prefix-only, and its Rhino short form is pinned in this table by its own
row or this one's pattern.
