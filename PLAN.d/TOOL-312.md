### TOOL-312 -- Face-level non-manifoldness seam: coincident-face detection via ±offset sidedness probes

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
