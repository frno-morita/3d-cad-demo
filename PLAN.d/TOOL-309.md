### TOOL-309 -- Strided heightfield: assert the vertex-is-a-measured-sample invariant beside the triangle-count pin

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (chair P4,
descoped by the Operations seat to the heightfield half only — the
crossing-band partition property is already pinned at intersect.rs:285-306).

**The evidence.** The `strided` heightfield mesh test asserts triangle-count
arithmetic (tess.rs:363-364 area) where the available INVARIANT is "every
displayed vertex is a measured sample". A count pin passes while a stride bug
INTERPOLATES vertices — the test asserts the shape of the output, not its
content, and the testing conventions (AGENTS.md: assert mathematical
invariants, not data shapes) name this exact failure mode.

**What done looks like.** A test asserting every vertex the strided mesh emits
equals a grid sample (to the f32 band): for k = 1, 8, 64 at a small grid,
collect the mesh vertices and assert each is bit-near one of the source
heightfield samples. Kept BESIDE the count pin (the count still guards index
arithmetic; the new assertion guards content).

**What it must not do.** Must not touch the strided tessellation itself — test
only. Must not duplicate TOOL-307's sagitta work (both own tess.rs; 307 is the
chord-budget half, this is the heightfield half — the dep edge orders them).

**The extension it leaves room for (D12).** None named — an assertion
strengthening, not a seam.
