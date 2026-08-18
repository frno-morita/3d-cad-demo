### TOOL-510 -- Surface the TOOL-439 quarantine at the save boundary: save/snapshot report the per-element quarantine list the core computed (encode_checked + Document::validate_geometry already exist), so the warn reaches the user as a dialog rather than only a console log::warn

Filed by fjelllys.20260818-122421-82e on 2026-08-18 via `task.sh file` (TOOL-98).

**The evidence.** TOOL-439 landed the model half of the save-path quarantine:
`crate/src/persist/doc.rs#fn encode_checked` validates every referenced solid
and writes a red one as absent, reporting each quarantine through one
`log::warn!` line. A `log::warn!` is where a commit refusal used to go —
`crate-wasm/src/wasm_api/commands.rs:1210` calls that "went to log::warn! and
nowhere else" — and the panel's own word for this feature was a **dialog**. A
user whose wall went defective on Move sees nothing: the save "succeeds", the
geometry is silently missing on reopen, and the one line that could have told
them sits in a console they never open. The two calls the boundary needs
already exist — `persist::doc::encode_checked` and
`Document::validate_geometry` — so this row is the wiring, not the rule.

**What done looks like.** `App::save` / `App::snapshot_bytes` in
`crate-wasm/src/wasm_api/document.rs` re-run `Document::validate_geometry`
against the same `Topology` they are about to encode (one extra walk, the same
one `encode_checked` will run), and surface the list to the caller — the
element names and defect counts, so the chrome can put "N element(s) saved
without their geometry" in front of the user at save time. The quarantine
itself still happens in the core, exactly as TOOL-439 shipped it; this row
only makes the *report* cross the boundary.

**What it must not do.** Do not re-implement the validation rule in wasm
(invariant 6: the JS layer stays thin, the verdict is computed in Rust — this
row reads a list the core computed). Do not change `encode_checked`'s behaviour
or the wire format. Do not block the save: the quarantine posture TOOL-439
recorded is warn-and-keep, and the three-way keep/quarantine/abort dialog is a
*later* decision, not this row — this row makes "warn" reachable, which the
other two answers presuppose. The dep is TOOL-438 because both own
`wasm_api/document.rs`: TOOL-438 hydrates derived elements in `adopt_file`, the
load side of the same file, and lands first.

**The extension it leaves room for (D12).** The three-way dialog the panel's
word gestures at: once the list crosses the boundary, "abort the save" and
"quarantine" are both presentable without a second validation rule — the seam
is the report, which this row lands.
