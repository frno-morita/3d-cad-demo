### TOOL-507 -- canonical_bodies: sheet-body arm -- open shell roots keyed by their Body name beside the solids walk (TOOL-421), else Document::diff's geometry leg silently omits every sheet TOOL-422 mints: absent from the map is no row at all, not Added/Removed, so a changed sheet reports nothing

Filed by penumbra.20260818-075630-789 on 2026-08-18 via `task.sh file` (TOOL-98),
while landing TOOL-421 — the row that minted the body kind this walk cannot see.

**The evidence.** `crate/src/persist/topo.rs#fn canonical_bodies` builds its
name→bytes map from the **solids** arena alone (the walk starts at each
solid's Body name and inlines its closure). An open shell root is a body too
since TOOL-421 — it carries `NameRole::Body` under its own feature
(`crate/src/kernel/topo/entity.rs`, `Shell::open`) — and the walk never
visits it. `CanonicalBodies::compare` reads a name absent from both sides as
*no row at all* (its doc: the report is total over names present on either
side), so a sheet body that changed, appeared or vanished between two saves
produces silence, not a delta — on exactly the comparison primitive
TOOL-292's pairing and TOOL-296's service report stand on.

**What done looks like.** `canonical_bodies` emits one entry per open shell
root, keyed by the shell's own Body name, holding the same handle-free
closure encoding a solid's shells get (the shell table minus the solid
wrapper), with the openness flag in the bytes so a sheet and a
one-shell solid can never read as one body. `AliasedName`/`Dangling` refusals
extend naturally (a shell name aliased against another shell — or a solid —
refuses the map). Tests: a lifted sheet round-trips through compare as
Unchanged/GeometryChanged/Added/Removed like any solid, and the
deletion-shift-immunity property holds for sheets.

**What it must not do.** Do not change the existing solid bytes — every
stored comparison downstream assumes them stable within a session (the form
is not a file format, but gratuitous movement costs every consumer a
recompute). Do not key on ShellId or arena position (TOOL-291's refuted
design). Document::diff's pairing layer stays TOOL-292's; the service driver
stays TOOL-296's.

**The extension it leaves room for (D12).** §7.2 content addressing hashes
these same bytes, so sheet bodies join the address space by this row alone;
multi-face sheets (imported patches) encode with the same shell table with
no further shape decision.
