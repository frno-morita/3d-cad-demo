### TOOL-295 -- aurora-service run: replay typed command scripts over a document headlessly (creates crate-service/src/run.rs)

Filed by the 2026-08-16 Innovation evaluation pass (P2; the panel's linchpin —
kernel referee: "the driver exists and is host-tested today; the gap is a file
reader and a policy decision"). Deps: TOOL-115 (the service) + TOOL-289 (pure
registry) + TOOL-290 (session wiring).

**The evidence.** One new verb beside `validate`/`convert`: read a `.aurora`
plus a line-based script of typed command lines (`Line 0,0 10,0`,
`Wall Width=0.3 ...`, `Box Parametric=Yes Height=3`), drive the REAL `Session`
coroutine with typed `Answer`s, commit, validate, write the result or the typed
refusal. A script cannot produce a state the app cannot — there is only one
Session coroutine and it lives in the pure crate; THIS is the no-drift property
the moat seat called the one asset Autodesk cannot buy. The coroutine is
proved drivable with no boundary `App`: `ToolRunner::handle`/`answer`
(runner.rs:228-328), the scripted `Bench` (runner.rs:568-663), the host-running
doc-test (runner.rs:125-158). Pointer prompts are answered by coordinate
literals (`Answer::Point(DVec3)` is world-space f64, session.rs:285-297);
`FromPick` is REFUSED (the service's typed-refusal idiom) — pick-driven runs
(Door/Window host pick, opening.rs:31-38) stay seat-only. Session wiring comes
from TOOL-290's `from_document` (display unit/georef/CPlane — the silent
mis-scale hole). The registry comes from TOOL-289's pure constructor with the
fail-loud refusal policy. Beats: AutoCAD `.scr` replays KEYSTROKES, not
commands; RhinoScript/Grasshopper is a parallel object model that drifts from
the seat. This CREATES `crate-service/src/run.rs` (the files column names only
existing paths).

**What done looks like.** `aurora-service run doc.aurora script.txt [-o out.aurora]`
replays the script, writes the result document (or a typed refusal naming the
failing line), and a host test round-trips: script → run → validate → the
expected elements exist. The `<45`/negative-distance reserved input forms stay
reserved (scripts are precisely the consumer that may later redeem them — D12's
recorded reservations, session.rs:60-100).

**What it must not do.** No new command semantics — the script is the EXISTING
typed language, line per line; a line the seat refuses, the runner refuses. No
GUI/windowing dependency (invariant 6; the service stays GPU-free). No macro
recording feature — the script IS the command language; recording is a later,
separate idea.

**The extension it leaves room for (D12).** TOOL-296 (diff) and TOOL-297
(grammar) build on it; the moat seat's T4 (`produced_by` chunk recording the
script hash + grammar version in saved files — the compliance sentence no
competitor can sign) is the named follow-up once run exists.
