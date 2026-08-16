### TOOL-312 -- Face-level non-manifoldness seam: coincident-face detection via ±offset sidedness probes -- done 2026-08-16 (`halcyon.20260816-193929-c9a`)

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Topology &
validity seat, T-C).

**The evidence.** The face-level non-manifold deferral at validate.rs:104-114
(two solids sharing one face is "Phase 6's") describes the WRONG obstacle: it
says the check needs the on-face sidedness test of `shell_contains_point`,
which is vertex-sampled and refusal-limited. But coincident-face detection
between two shells does not need point-in-shell AT the face at all. It needs
(i) detection that two faces are geometrically coincident (a plane/coincidence
test the geometry layer answers exactly for planes), and (ii) a ONE-SIDED
sidedness probe: take any interior point of the shared face, step ≫ join along
the normal to each side, and ask point-in-shell of EACH adjoining shell at
those two offset points — offset precisely so the probe is outside its own
refusal band by construction. Material on both sides = both probes inside =
non-manifold. The deferral conflates "the existing predicate is refusal-limited
at the face" with "the question is unanswerable"; offsetting the probe point
off the face is exactly how you answer a question the on-face sampler must
refuse.

**What done looks like.** A `fn shells_share_face(...) -> Option<...>` seam
behind the same fail-closed discipline, with the corrected rationale replacing
validate.rs:104-114's reasoning. This row is the STATEMENT AND THE SEAM, not
the full Phase 6 intersection machinery: coincident-plane detection + the
offset probes + a test over two unit cubes sharing one face. If the claimer
judges two-solids-one-face unreachable until union lands, the row degrades
gracefully to the corrected doc rationale — the brief should say which was
chosen.

**What it must not do.** Must not build general face-face intersection (Phase
6). Depends on TOOL-306's stated sampler contract (a second caller of
point-in-shell needs the contract written first) and orders against TOOL-305's
validate.rs edit. Folded in from the 2026-08-16 math-soundness panel
(Topology & validity seat): state the slope precondition in this row's seam
contract — offset ≫ join escapes the refusal band only while the local
terrain slope stays ≪ 1 over the probe's lateral drift, because the band test
is 3D Euclidean distance to a sloped patch (validate.rs:950), so a steep face
eats a normal-offset probe at distance `d·cos θ`. At survey slopes this is
free; at a cliff it is the real constraint, and a probe into a heightfield
face must account for it.

**The extension it leaves room for (D12).** Phase 6 booleans: union's output is
exactly the mass-producer of shared-face configurations, and this seam is where
its validator hook lands.

**Which option was taken: the SEAM, in full, and no `Defect` variant.** The
brief offered a graceful degradation to the corrected doc rationale alone; it
was not needed. `crate/src/kernel/topo/validate.rs#fn shells_share_face` is
built, tested and public, returning the coincident face pair two shells lie on
opposite sides of. What is deliberately *absent* is the wiring: no defect
variant, and no call from `validate_solid`. That is not caution, it is
reachability — a solid is one outer shell plus its voids, so no Phase 0 op can
build two material shells at all, and a variant no producer can raise is a
diagnostic nobody can act on. The module header now says so in place of the
old deferral.

**What landed.**

- **The seam.** `shells_share_face(topo, a, b, tol) -> Option<(FaceId,
  FaceId)>` over three private helpers: `fn face_probe_seed` (an interior
  point of a face's trimmed region plus its unit normal — the outer ring's
  centroid, projected, and checked against `fn face_covers_point` rather than
  assumed, since a centroid need not be inside a non-convex ring), `fn
  face_carries_point` (the local coincidence certificate: the seed lies on the
  other trimmed face and the two normals are parallel — sign-insensitive,
  since two shells sharing a face have antiparallel outward normals), and `fn
  shells_on_opposite_sides` (the four probes). Fail-open exactly as `fn
  probe_vertices` is: `None` is both "no such pair" and "undetermined".
- **The verdict, as a truth table.** `a_plus != a_minus && b_plus != b_minus
  && a_plus != b_plus` — each shell on exactly one side of the shared face,
  and not the same one. The third clause is what keeps a void flush against
  its own solid's wall silent: both shells bound the *inward* side there.
- **The probe offset.** `PROBE_JOINS = 8.0`, in units of `tol.join()` — ~80 µm
  at the defaults. Its two-sided argument is in the constant's own comment:
  the band is exactly one join wide, so eight is clear of it by a factor no
  rounding at site scale can bridge, and every join past that is paid for in
  the depth of material the probe then needs to land in.
- **The corrected rationale.** The module header's manifoldness paragraph no
  longer says the face case "needs the sidedness test of `shell_contains_point`
  ... that check is Phase 6's". It states the mistake and the correction:
  nothing has to be asked *at* the face, and stepping the probe off it turns
  the question into two ordinary decided queries. What stays Phase 6's is
  named exactly — the *producer* (union) and the *area* half (face-face
  intersection).
- **Five tests.** Two unit cubes stacked on `z = 1`, found from either side
  with the exact face pair asserted (every wall of one cube is coplanar with a
  wall of the other, so the pair is what proves the trimmed half is doing the
  work); the offset probe decided at ±8 joins where the on-face sampler
  refuses, which is the correction itself as an assertion; a flush shaft void
  reported silent; a partial overlap found at a 0.25 m shift and missed at 0.5
  m, which pins the seam as **sound but incomplete** rather than "partial
  overlaps deferred"; and separated shells.
- **The slope precondition, measured rather than asserted.** The panel's fold
  -in was `d·cos θ`; the accurate form is `s·sin φ + d·cos φ` for a seed `s`
  from a fold of angle φ, degrading to the panel's number at the fold itself.
  Both the seam's contract and
  `crate/src/kernel/topo/carrier.rs#pub fn distance_to_point` now carry it,
  with the sharper half the panel did not name: the measurement is bound to
  the *seeded cell*, so it reports `d` and never sees the neighbour — the
  probe is **decided** where the real surface would have it refused.
  `crate/src/kernel/topo/carrier.rs#fn a_normal_offset_clears_the_measured_band_and_not_always_the_surface`
  exhibits the counterexample instead of deriving it: on a 10:1 cliff with the
  seed 1e-7 m short of the fold, a probe **8 joins** clear by the band's own
  arithmetic has surface **0.8 joins** away from it.

**Suite:** 2013 lib tests pass, 2 ignored; all four `check:core` legs green
(tests, host clippy `-D warnings`, `fmt --check`, wasm32 clippy).

**What the next agent must know.** The seam's caller does not exist yet and
that is the point — whoever builds Phase 6 union adds the `Defect` variant and
the traversal on top of this signature, and the face pair is already the
diagnostic such a variant wants. Two limits are contract, not oversight, and
both are written at the function: a shell thinner than eight joins normal to
the shared face reads as one-sided (a missed report, never a false one), and
an overlap the seed misses is unreported. Neither is fixable without the area
half.
