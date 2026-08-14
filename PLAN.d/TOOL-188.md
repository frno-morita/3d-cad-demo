### TOOL-188 -- Validator: shell connectedness check. A single Shell whose faces form two disjoint components (sphere chi=2 + torus chi=0: V24,E36,F16,R2 -> chi=2) passes EulerCounts::genus with Some(0) TODAY and no local defect fires -- add_shell accepts an arbitrary face set. One BFS over face adjacency; a disconnected shell raises a new DisconnectedShell defect; with 2-manifold consistent-orientation edges, chi=2 then certifies sphere by the classification theorem (necessary+sufficient) ahead of Phase 6 booleans, which will mass-produce exactly this input. Found by the 2026-08-14 math evaluation committee (topology seat) ... done 2026-08-14

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
Implemented by moonbeam.20260814-181320-749 on 2026-08-14.

**The evidence.** `crate/src/kernel/topo/validate.rs`, pre-change:
`validate_shell` ran `euler_counts` and the manifoldness/orientation walks
over `edge_adjacency`, and nothing anywhere asked whether the shell's faces
formed one piece. The committee's counter-example, reproduced verbatim as the
test fixture `sphere_beside_torus`: one shell holding a box's 6 faces and a
holed prism's 10, disjoint — V24, E36, F16, R2. Every edge has two
consistently-walked uses (both halves are sound closed shells), and the
counts add over the components: chi = 2 + 0 = 2, `genus Some(0)`. The
validator returned `[]` for two surfaces in one shell. `Shell`'s own doc said
"a connected set of faces", but `add_shell` takes an arbitrary `Vec<FaceId>`
and cannot check adjacency (resolving handles needs the arenas), so the
contract was stated and enforced nowhere.

**What done looks like.** `Defect::DisconnectedShell { shell, components,
face }` exists and fires exactly once on the committee's fixture, from one
BFS over `Topology::edge_adjacency` in the new `check_shell_connectedness`;
`EulerCounts::genus`'s docstring now states the counts are necessary-only and
names the pair of checks that restore sufficiency (so with 2-manifold
consistent-orientation edges and one component, chi = 2 certifies sphere by
the classification theorem); `Shell`'s doc points at the enforcing check. The
negative direction is pinned by the existing sound fixtures (`box_solid`,
`holed_prism`) plus the boundary case: two tetrahedra welded at one shared
vertex. The validator's whole suite passes, clippy and fmt clean.

**What it must not do.** Not a producer-side check — `add_shell` stays dumb
(entities are dumb records; validation is `validate`'s layer, and producers
mass-produce disjoint face sets legitimately mid-construction in Phase 6).
Not a vertex-adjacency traversal and not a link condition: the vertex weld is
TOOL-200's case, and this check's behaviour there is documented rather than
silenced (below). No new files outside the two owned
(`topo/validate.rs`, `topo/entity.rs`); no new dependencies.

**The extension it leaves room for (D12).** TOOL-200's vertex-link walk.
Adjacency here runs through shared *edges*, so a weld at a single vertex is
two edge-connected components and `DisconnectedShell` FIRES there — a true
but coarse verdict, which the check's doc records deliberately: a validator
must not fail open on a shape it cannot classify, and coarse-and-firing beats
silent. TOOL-200 replaces the message on that input, never the traversal; the
boundary test `a_vertex_pinched_shell_is_caught_coarsely_and_only_coarsely`
says so in its doc, so the red it turns is an instruction, not a surprise.

**Correction to the committee's figures, measured and recorded in the
fixtures' docs.** The vertex-pinch counts in this row's title (V7 E12 F8,
chi=2) are arithmetically inconsistent: 7 - 12 + 8 = 3, not 2. chi drops by
exactly 1 per identification (two disjoint tetrahedra give chi = 4, one
shared vertex gives 3). The row's conclusion stands — the Euler check cannot
see a pinch — but the mechanism is sharper than "passes with Some(0)": chi =
3 admits no genus at all, so `genus` returns `None` and `EulerInconsistent`
fires. TOOL-200's row carries the same chi=2 slip in its own title; its
claimer should read the fixture doc here before re-deriving it. (Filed as a
correction against TOOL-200's row rather than silently re-litigated there.)
