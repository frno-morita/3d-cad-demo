### TOOL-279 -- Subtract: accept a tool breaking one host FACE wholly (a door filling a wall floor-to-head) -- TOOL-215 recessed the door's void 1 mm inside instead, because the tool meeting the host's base breaks the wall's four vertical edges (HostCut) and a dropped void kisses the base coplanar. The accepted family needs a face holed from its boundary, not only from its interior ... done 2026-08-15

Filed by fable.20260815-164442-c48 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/kernel/ops/subtract.rs`'s accepted family (its
module header, restated at `check_host_edges`, line ~1515): "every vertex of
the host is strictly outside the tool, and no edge of the host enters it" —
a tool meeting the host **only through face interiors**. TOOL-215 hit the
boundary twice, measured this session (2026-08-15, in `opening.rs`'s test
run): (1) a door void dropped 1 mm under the wall's base is met by the
wall's four vertical edges piercing the void's side faces →
`SubtractError::HostCut`; (2) a door void flush with the base →
`SubtractError::CoplanarFaces`. The only shape the op accepted for a door is
the void **recessed 1 mm inside the host** (`BASE_RECESS` in
`command/tools/opening.rs`), which leaves a millimetre step of wall at the
door's foot — invisible, and honest, but not a true floor-to-head opening.

**What done looks like.** `subtract` accepts a tool whose base lies *in* the
host's base plane and whose sides pass through the two large face interiors,
producing a valid holed solid (the wall's base face pierced from its own
boundary; the wall's vertical edges each trimmed at the void's side). The
assertion is geometric: a `Height=` reaching the host's base in
`opening.rs`'s gate mints and validates, where today it is refused. The
existing family (interior-only, window-shape) keeps its current behaviour
and its tests.

**What it must not do.** No 2D polygon boolean per face plane beyond the one
new case — the op's own header names that as the family boundary it
deliberately refuses, and this row widens the family by one named
configuration, not to the general problem. No relaxing of `HostCut` for a
host edge entering the tool's interior: a tool clipping a host *edge* (the
T-junction case) is a different, still-refused family. `validate_solid`
stays the gate on every result. This is `crate/src/kernel/ops`, not the
command layer: the tool's `BASE_RECESS` stays until the op accepts the true
shape, at which point `opening.rs` drops the recess (one constant and its
comment) with no other change.

**The extension it leaves room for (D12).** A door filling a wall
floor-to-head is the named one, and TOOL-216's `IfcDoor` filling is the
consumer that wants it — a scheduled door is floor-to-head by construction.
The seam is the one new family configuration (a host face holed from its
boundary), so a later row adding a second (a host edge trimmed by a tool
face, the pocket-to-notch case) is additive beside it rather than a rewrite.
