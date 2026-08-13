### TOOL-140 -- Model-origin policy for DEM import: choose/validate model_origin so the imported window lands inside the D8 +/-1e4m model domain, refuse or re-anchor otherwise -- into_heightfield takes the origin but nothing checks the far-away-window case that silently degrades kernel tolerances

Filed by kimik3 on 2026-08-13 via `task.sh file` (TOOL-98), from a
user-ordered evaluation pass whose full findings are the session's report.

**The evidence.** `DemGrid::into_heightfield(model_origin, NodataFill)`
(`crate/src/persist/import/dem.rs#pub fn into_heightfield`) takes the model
origin as a
parameter, but no caller-side policy says what it should be -- georef
eastings/northings? the window's SW corner? the DEM origin? -- and the D8
+/-1e4 m model-domain convention (the model-space bullet in the module header
of `crate/src/model/georef.rs`) is not
enforced on solid coordinates. A far-away window silently degrades kernel
tolerances; F9d's brief does not name the choice.

**What done looks like.** A stated policy, enforced at the import boundary:
which `model_origin` an import uses (the document georef's eastings/northings
when one exists is the evaluation's recommendation -- the terrain then lands
where the survey says it is), and a loud refusal or re-anchor when the
resulting window would fall outside the D8 domain. The policy is recorded
where F9d reads it (PLAN.d/F9d.md or the code's own docs), and a test pins
the refusal with a synthetic far-origin grid.

**What it must not do.** Not a reprojection step and not a change to
`into_heightfield`'s signature -- the policy is the caller's, the function
already takes the origin. It must not silently clamp or recenter: a moved
terrain is a wrong terrain, and the failure the evaluation named is precisely
the silent one.

**The extension it leaves room for (D12).** If a later row adds tiled/LOD
terrain (multi-window imports), the per-window origin policy extends
naturally; a single-global-origin policy would not. Name the tiling case in
the policy doc, write the code for one window.
