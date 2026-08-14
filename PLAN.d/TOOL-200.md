### TOOL-200 -- Validator: detect vertex-pinched shells (two components joined at a single shared vertex -- V7,E12,F8, chi=2, genus Some(0)), which EulerCounts AND NonManifoldEdge both miss (every edge still has exactly two uses). Distinct from TOOL-188's connectedness gap; a weld-vertex manifoldness walk (link condition at vertices) catches it. 2026-08-14 math committee (numerics + topology seats) ... done 2026-08-14

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
Implemented by sunpillar.20260814-221305-613 on 2026-08-14.

**The evidence.** `crate/src/kernel/topo/validate.rs`, pre-change:
`validate_shell` ran `check_shell_connectedness` (TOOL-188), the
manifoldness/orientation walks over `edge_adjacency`, and `euler_counts` —
and nothing asked whether the faces meeting at a **vertex** form one cycle.
The committee's shape: two tetrahedra welded base-to-base at one shared arena
vertex (fixture `two_tetrahedra_welded_at_a_vertex`, inherited from TOOL-188).
Every edge keeps two consistently-walked uses (each tetra is sound alone), so
`NonManifoldEdge` and `InconsistentOrientation` are blind; and the counts
cannot see a pinch in principle — χ drops by exactly 1 per identification
(4 − 1 = 3 here, *not* the row's χ = 2: `7 − 12 + 8 = 3`, the correction
TOOL-188's brief records and this row's title repeats), so the formula reads
only the symptom (`genus None`) when it happens to land off-admissible, and
would read nothing at all had it landed on an admissible value. The
formula's premise is a connected 2-manifold; a vertex weld breaks that
premise at the vertex, which is exactly where no check looked.

**What done looks like.** `Defect::VertexPinchedShell { shell, vertex,
pieces }` exists and fires with `pieces: 2` on the committee fixture, from
`check_vertex_links` — one BFS per vertex over the partner relation the
same `Topology::edge_adjacency` map induces (two faces are neighbours at a
vertex when an edge ending there is used by both; edges with ≠ 2 uses pair
nothing, and any vertex such an edge touches is *skipped* rather than
double-diagnosed). The weld test is renamed
`a_vertex_pinched_shell_is_caught_at_the_vertex` and now expects four
defects in order: `DisconnectedShell` (coarse, still firing — the
traversal is never replaced, per TOOL-188's D12 note), the sharp
`VertexPinchedShell`, `UnnameableVertex` (6 faces > `FaceSet::MAX`), and
`EulerInconsistent` (χ = 3). The negative direction is pinned by
`a_sound_shell_satisfies_the_link_condition_at_every_valence` (box corner
valence 3, pyramid apex valence 5 — one cycle each, so the pinch is "two
cycles", never "more than three faces": the old `NonGenericVertex`
conflation, deliberately not repeated). `EulerCounts::genus`'s docstring
now names all three sufficiency legs beside `DisconnectedShell`; the
module doc's check table gains the link-condition row, and its "not
checked" section states the remaining gap — non-manifoldness **at a
face** (two solids sharing one face, material both sides), which needs
exact sidedness and is Phase 6's. 1890 tests pass, clippy/fmt/wasm clippy
clean.

**What it must not do.** Not a producer-side check — `add_shell` stays
dumb. No change to `check_shell_connectedness`'s traversal (both defects
firing on the weld is the recorded design, not noise). No geometric
sidedness test — the check is purely combinatorial, which is exactly why
it can run where `shell_contains_point` cannot. No new files (the row owns
`topo/validate.rs` alone) and no new dependencies.

**The extension it leaves room for (D12).** The face-sidedness
manifoldness check is the named remaining gap, and the module doc now
says so with its precondition (exact inside/outside, Phase 6) — the
variant and the per-vertex walk need no change to accommodate it. The
same walk's partner relation (faces paired through shared edges at a
vertex) is also the data a Phase 6 boolean's local repair at weld
vertices will need; it is computed per check here and can be hoisted
when a second consumer exists — building that cache now would be the
extension itself, not room for it.
