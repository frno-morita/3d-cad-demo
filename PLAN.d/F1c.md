### F1c — the `dump` dev command PERSISTENCE.md promises (promoted from `IDEA-152`, 2026-08-09)

**Evidence.** PERSISTENCE.md §4.1 justifies the binary container with
"debuggability is recovered instead by a `dump` dev command that prints a
decoded snapshot" — and `crate/src/persist/` contains no such command, module
or helper (checked 2026-08-09). With `F1`–`F6` shipped, the only way to
inspect an `.aurora` that will not open is a hex editor, and every future
refusal report (`FeatureCounterBehind`, a solid failing validation) names an
entity nobody can look at. `IDEA-152` parked this on the F4–F7 chain's
wholesale ownership of `crate/src/persist`; that chain is done through `F6`,
so a dep on `F4a` orders the row cleanly (transitively vs `F7` and every done
persist row).

**What done looks like.** A pure `dump` module in `crate/src/persist` taking
bytes and returning a human-readable `String` — head fields, per-chunk
id/length/checksum status, and a decoded document summary (levels, elements,
curves, feature counter) — plus a thin `crate/examples/dump.rs` wrapper
(`cargo run --example dump <file>`) so it runs outside tests. A refusal
prints the typed error AND everything decodable before the refusal point,
never a panic: the whole value is output on files that do NOT load. Host
tests cover a round-tripped document and the fixture refusals; `cargo test`
stays the runner.

**Must not.** No new deps, no serde (P2 stands), no wasm export — dev tool,
not app surface (the app's refusal path stays F2's typed errors). Do not
touch `crate/src/persist/export/` (F4a's area) beyond `mod.rs` registration.
`crate/examples/` is a NEW path: `task.sh commit` drops untracked files and
reports them (`TOOL-58`'s subject), so expect to name it in your report.

**D12 room.** §7's future chunks (op-log, thumbnails) arrive as new arms in
the per-chunk walk printing unknown-chunk lines; nothing else is reserved.

