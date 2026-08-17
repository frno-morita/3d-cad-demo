### TOOL-415 -- Solar study: pure solar-position module (date/time/lat/lon -> sun azimuth/altitude) driving light_dir via a Sun command + toolbox controls -- shadows sweep the day on the shadow-map row

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered 2026-08-17: offered "sun sliders" vs "true solar study", the
user chose the study. Deps: TOOL-412 (shadows are what make a sun position
readable), TOOL-413 (the panel the controls live in), TOOL-358 (commands.rs
owner).

**The evidence.** The sun is a hardcoded constant: `Globals::light_dir` is
uploaded once per frame from a fixed direction (its only consumer is
`crate-wasm/src/shaders/mesh.wgsl#fn fs_main`), no date, time or geographic
location exists anywhere in the repo, and no command mentions the sun. Architects run sun studies as a
core deliverable (shadow impact at equinox/solstice deadlines are planning
requirements in most jurisdictions); every incumbent (Revit, Rhino,
SketchUp) ships one.

**What done looks like.** A new pure module `crate/src/solar.rs` (named
here because the files column cannot list an uncreated path; the mod line
is the `crate/src/lib.rs` edit this row owns): NOAA/SPA-simplified solar
position -- inputs (year, month, day, hour-of-day UTC as f64, latitude,
longitude in degrees), outputs azimuth + altitude -- all f64 (invariant 2),
`&Tolerance` not needed (no tolerant comparison; it is closed-form
astronomy). Unit-tested against published ephemeris values (solar noon at
Stockholm 59.33N on both solstices and an equinox, tolerance <= 0.5 deg;
sunrise azimuth sanity; southern-hemisphere case so the formula is not
northern-hardcoded). Day-of-year/Julian arithmetic is written inline --
integer math, no chrono, no new dependency (D22). A `Sun` command
(commands.rs) sets date/time and location and reports the computed position
in a sentence; date/time/location are session-scoped context like the
CPlane (D38/D48 line: view state, not document state -- see D12 below), and
a `view.rs` setter maps (azimuth, altitude) to the render `light_dir`
(toward-the-light convention,
`crate-wasm/src/shaders/mesh.wgsl#light_dir: vec4<f32>`). The TOOL-413
panel gets
date + time-of-day controls (a scrub of time visibly swings shading now,
and shadows once TOOL-412 is in). A sun below the horizon clamps to a dim
horizontal rig rather than lighting from underground, and the report says
"below horizon".

**What it must not do.** Kernel purity (invariant 1): solar.rs names std
and glam only. No dependency additions of any kind (D22 -- the moment this
row wants an ephemeris crate it has left its scope). Do not store location
on `Document` in this row -- persistence is owned elsewhere
(`PERSISTENCE.md` discipline; see D12). Do not touch the shadow math
(TOOL-412 derives its frame from `light_dir` alone -- that contract is what
makes these two rows independent). Do not animate on a timer; "sweep the
day" is the user scrubbing the control (invariant 6: no per-frame JS, and
no Rust-side clock either).

**The extension it leaves room for (D12).** Site location as document state
(a Site's latitude belongs with the model the day sun studies are shared
between seats) -- the module's API takes location as an argument precisely
so where it is stored can change without touching the math. And a
shadow-study export (hourly shadow outlines on the site plan, a real
deliverable) would drive this same function over a time range; nothing is
built for it now.
