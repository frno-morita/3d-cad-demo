### TOOL-228 -- IFC consumer smoke fixture: one committed document (two levels, wall, hosted opening, georef, psets) exported to .ifc in CI and validated against the IFC4 RV schema -- instance-count and attribute-arity assertions the test table at ifc.rs:1387-1525 already half-owns -- so a consultant-viewer-accepts-it is gated rather than anecdotal. The first run names which downstream viewer the user reads with, per ifc.rs:84-87s no-IFC2x3-until-a-consumer-is-named precedent (eval panel 2026-08-14, usability T-d)

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 'consultant's viewer accepts it' claim is currently anecdotal: the IFC test table (ifc.rs:1387-1525) asserts internal structure but nothing gates a whole-document export against the IFC4 Reference View shape. The no-IFC2x3 precedent (ifc.rs:84-87) already runs on 'until a real consumer is named' -- the same standard should gate the export's validity claim.

**What done looks like.** A committed fixture document (two levels, a wall, a hosted opening, georef, psets) exports to .ifc in CI; the test asserts instance counts and attribute arity per the IFC4 RV expectations the ifc.rs test table half-owns; the row's report names which downstream viewer (BIMvision/Solibri-class) the user reads the output with, recorded in PLAN.md.

**What it must not do.** Not a full STEP/EXPRESS schema validation suite (no such dependency enters the tree without a D22 decision); instance-count and attribute-arity assertions over our own emitted file, plus the named consumer's read, is the gate.

**The extension it leaves room for (D12).** The fixture is the base every later IFC feature (TOOL-216's fills, TOOL-227's layers) extends rather than re-derives.
