### TOOL-409 -- Viewport look 1: sky-gradient background pass, filmic tone map + light-rig rebalance in mesh.wgsl, shaded-with-edges on by default -- retire the dark-void dev look (user-ordered 2026-08-17) done 2026-08-17

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered: the session was asked to make the viewport "look less ass"
(the user's own word, quoting their reviewers). This row is tier 1 of three
(TOOL-411 SSAO, TOOL-412 shadows follow); it is deliberately shader- and
constant-level work with no new render architecture.

**The evidence** (as filed; the anchors below were re-pointed at the shipped
spellings when this row's own change replaced the quoted lines). The whole
material model was
`crate-wasm/src/shaders/mesh.wgsl#fn fs_main`: one directional key, a
hemispheric ambient, a 0.18-weight Blinn-Phong dot, no tone mapping -- raw
linear straight out, under an "output linear here" comment whose successor
now says the sRGB format owns only
`crate-wasm/src/shaders/mesh.wgsl#the transfer-function encode (gamma)`.
The background was a flat near-black clear (r 0.043, g 0.047,
b 0.063) in the main pass, `crate-wasm/src/renderer.rs#aurora-main-pass`.
Edges were off by default -- the flag doc since flipped to
`crate-wasm/src/wasm_api/view.rs#face-boundary edges. On by default` -- so
solids read as untextured blobs; objects are `DEFAULT_COLOR` grey
(`crate/src/geometry/draw.rs#pub const DEFAULT_COLOR`). Evenly-lit grey prisms over a dark void is
the measured complaint.

**What done looks like.** Three observable changes, together:
1. The background is a vertical sky gradient (subtle: light horizon, dimmer
   zenith, in keeping with a CAD tool rather than a game). Implementation
   free: a fullscreen-triangle pass drawn before the mesh pass (new
   `background.wgsl` -- the files column owns the `crate-wasm/src/shaders`
   directory because the validator cannot name an uncreated file), or a
   per-pixel computation folded elsewhere. A new .wgsl is auto-discovered by
   `crate-wasm/tests/shaders.rs` (TOOL-18 pairing), so it must ship with the
   pipeline that uses it, and if it declares `Globals` the declaration must
   match `uniforms::Globals` byte-for-byte like the other three shaders.
2. `mesh.wgsl` output goes through a filmic-style tone map (ACES-fitted or
   similar single-function curve) with the rig rebalanced: slightly warm key,
   the existing cool sky term, specular kept modest. Constants get names, not
   inline literals.
3. Shaded-with-edges is the launch default: the flag documented at
   `crate-wasm/src/wasm_api/view.rs#face-boundary edges. On by default`
   flipped from off (init lives in `wasm_api/app.rs` state, and that doc
   line flipped with it), and the
   existing Toolbar toggle continues to reflect the real flag (it reads
   state; do not restyle the Toolbar here -- TOOL-371/372 own its current
   work).
Acceptance is comparative, not a vibe: the seeded scene at first paint reads
like SketchUp's shaded-with-edges rather than the current dark void, and
`pnpm check:core` is green including the WGSL-vs-Rust struct assertions.

**What it must not do.** No per-frame JS (invariant 6); no f64 at the GPU
(invariant 2 -- this row touches no kernel math at all). Do not grow
`Globals` without editing every WGSL declaration of it plus
`crate-wasm/tests/shaders.rs` in the same change (0.7a's rule; the test
asserts offsets and total size). Do not touch `overlay.wgsl` colours -- its
header says unlit UI by design, and selection/gumball colouring is not
lighting. `grid.wgsl` palette may shift to harmonize, but its analytic AA,
CPlane-frame behaviour and axis colouring (5.3) must not change. MSAA and the
TOOL-204 clip-plane discard stay exactly as they are.

**The extension it leaves room for (D12).** Real display modes
(`PLAN.d/1.4.md` names the rename when they land): the tone-map choice,
background colours and edges default become per-mode parameters. Keeping
them as named constants in one place is the room being left; building a
display-mode system now is explicitly out of scope.
