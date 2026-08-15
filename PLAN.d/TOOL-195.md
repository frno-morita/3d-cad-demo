### TOOL-195 -- Contour chains at Stockholm scale: measure arena/undo/persist cost of a 1 m-interval family over an 8192 sq tile (O(10^3-10^4) chains per level family, each minted a separate DrawnCurve today; generational arenas snapshot wholesale per invariant 7) and pick the minting strategy -- one multi-chain curve, or a chunked set -- before 'Contour 1' runs on the full tile. 2026-08-14 math committee (topology seat)

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
Measured and decided by corona.20260815-125459-d41 on 2026-08-15; the probe
is `crate/examples/perf/contourscale.rs` (`cargo run --release --example
perf-contourscale`), registered in `crate/Cargo.toml`.

**The evidence.** `crate-wasm/src/wasm_api/commands.rs#fn place_contour`
mints **one `DrawnCurve` per chain** — `contour_heightfield` returns
`Vec<ContourChain>`, and the command loops `Document::add_curve` over it.
Three costs scale with *chain count* rather than corner count, and nothing
had priced them at the family's real size:

- **the arena** (`crate/src/model/document.rs` — `curves: Arena<DrawnCurve>`,
  invariant 7): one slot per chain;
- **the undo ring** (`crate/src/command/history.rs#fn push`): a record
  clones the whole `Document` wholesale — `TOOL-242` put an `Arc` over the
  heightfield grid, but **no such sharing exists over the curve arena**, so
  every later command's record re-clones every contour curve;
- **the file** (`crate/src/persist/doc.rs#fn put_drawn_curve` /
  `take_drawn_curve`): every curve's corners are written out and, on load,
  **re-validated through `Polyline::new`** — per-curve O(corners) work with
  a per-curve fixed cost.

**The measurements** (`perf-contourscale`, 2026-08-15, this machine).
Fixture: the 8192 m Stockholm tile at stride 8 (1024×1024 samples — `N` in
the probe says why the literal 8192² march is not buildable on this host:
three earlyoom kills at 7.7/8.7/3.5 GB RSS), plane-wave relief, 1 m family
decimated to 16 of 63 levels: **76,971 chains, 2,257,799 corners, 29.3
corners/chain**. The two strategies minted over the SAME corners:

| row | per-chain (today) | chunked (64-corner packs) |
| --- | --- | --- |
| curves | 76,971 | 35,279 |
| mint whole family | 10.5 ms | 21.3 ms |
| `History::push` clone | 2.61 ms | 3.14 ms |
| persist encode (52.5 / 52.0 MB) | 270 ms | 263 ms |
| persist decode | 211 ms | 196 ms |

The anomalous sign — *fewer* curves cloning and encoding **slower** — is
the measurement, not a typo, and it is the decision's whole point: the
costs are **dominated by the corners**, which both strategies hold
identically. Per-curve overheads are real but small: a `DrawnCurve` is 32
bytes (`size_of` checked), a slot's `Vec` header 24, the codec's per-curve
fixed bytes ~10, `Polyline::new`'s per-curve setup ~140 ns (0.5 µs/curve
measured over 10⁵ curves). At the brief's O(10³–10⁴) chains that is
≤ 1 MB and ≤ 5 ms once — noise beside the corner payload's ~52 MB and
~250 ms encode. The chunked rows' small deficits are allocator geometry
(the 64-corner chunks' `Vec`s are capacity-rounded and more numerous per
corner) plus run-to-run noise; either way the strategies land within ~20%
everywhere, i.e. **there is no cost argument for changing the mint**.

(For the full-tile reading: chain and corner counts scale with the grid,
the per-curve slopes do not — even at 10⁵ chains the per-curve overhead is
~5 MB / ~50 ms of one-off load, still beside the point, and still not a
reason to break the chain semantics below.)

**What done looks like.** This section, the probe, and the pick:

**Keep one `DrawnCurve` per chain — change nothing.** The measurement was
run to choose between "one multi-chain curve" and "a chunked set"; it
answers that neither buys anything the document can feel, because the
costs live in the corners, not the curve count. And both alternatives pay
a real semantic price the per-chain mint does not:

- A contour is **one level, one chain**, and two landed producers read
  exactly that seam: `TOOL-175`'s index-contour offset and `TOOL-262`'s
  label both take a *chain* (`ContourChain::level`, `contour_level` in
  `command/tools/contour_label.rs` — one level, readable off any corner).
  A multi-chain curve or a chunk of concatenated chains **breaks the
  level read** (a chunk carries several levels' corners) and the ring
  test (`closed` is per chain), so both producers would need chain
  boundaries re-derived — a second answer to the question `contour.rs`
  already answers once.
- Picking (`TOOL-262`'s click-to-label) names a curve; a chunk names a
  bundle of unrelated contour pieces.

**What it must not do.** Do not mint one curve per level, or a
fixed-corner chunked set, or a new "multi-chain" `DrawnCurve` variant for
contours: the measurements above say the savings are noise and the seam
break is real. Do not change `Arena` or the ring for this: wholesale
clone is invariant 7's undo design, and 2.6 ms/record at 10⁵ curves is
not where a tab's time goes. Do not read this as licence to ignore curve
*payload*: the 52 MB / 250 ms-encode family is the corners' own weight,
and a contour-simplification (Douglas–Peucker with its own tolerance
story) or columnar corner storage are *different* rows if anyone wants
those numbers down.

**The extension it leaves room for (D12).** If a real DEM at 1 m ever
shows curve counts where the per-curve overhead *does* matter (10⁶
curves: ~50 MB of `Vec` headers, ~0.5 s of load validation), the honest
fix is **shared corner storage inside `Polyline` or a chunked arena
clone**, which keeps the one-chain-one-curve seam intact — it changes
representation, not semantics. The probe stays in the tree so that
re-measurement is one command, and `N`/the stride comment say how to run
it closer to the literal tile when a bigger host is available.
