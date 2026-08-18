### TOOL-295 -- aurora-service run: replay typed command scripts over a document headlessly (creates crate-service/src/run.rs) ... done 2026-08-18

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

**What shipped (2026-08-18).** `crate-service/src/run.rs`: `run(request,
script)` replays the seat's typed language through the real
`Session`/`ToolRunner` (`Session::from_document` wiring, TOOL-290) over the
decoded document, one whitespace-split token per typed submission, `""`
spelling Enter, `#`/blank lines free. `aurora-service run doc.aurora
script.txt > out.aurora` writes the re-run document on stdout and the
per-line JSON report on stderr (exit 5 on a script refusal). Refusals name
the 1-based line: the seat's own (`Rejected`, commit `ToolError`) verbatim,
plus the driver's three — performed commands refused before they start
(`Session::script_runnable`, the one list the boundary's table is checked
against in session.rs's tests), pick-driven commands by their own tool
sentences, and a script ending mid-command cancelled, never committed.
Derived elements hydrate through `Document::regenerate_element` before the
replay (the format stores recipes, not derived solids — `Unhydrated`
refusal). Two findings became rows: the encoder writes a derived element's
solid its own decoder refuses (`DerivedGeometry`) — no parametric save
round-trips today, so the run refuses `Parametric=Yes` at the save
(`derived-not-savable`) until TOOL-437 lands; TOOL-438 is the seat-side
hydration mirror. The run's undo ring is its own (records never spill into
the loaded file's past), `next_feature` resumes off `head.next_feature`, and
identity/clock/lineage are carried, so runs are byte-deterministic.
