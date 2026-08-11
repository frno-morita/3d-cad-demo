### F1c — the `dump` dev command PERSISTENCE.md promises (promoted from `IDEA-152`, 2026-08-09) … done 2026-08-11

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


**Done note (2026-08-11, `keogram`).** `crate/src/persist/dump.rs#pub fn dump`
takes bytes and returns a `String` — no `Result`, because the whole value is
the output on files that do **not** open, and a refusal would throw away the
head and chunk table the reader came for. It walks the layers the loader walks
(magic, container version, frame table with each checksum's verdict, the
structural rules, `HEAD`, `DOC `, `TOPO`, the feature-counter cross-check, both
validators, `view`) reporting each instead of obeying it, so damage costs a
reader only what is *after* it; every layer is decoded by the code that
normally decodes it, and the verdict line re-runs `decode` so the report can
never disagree with the loader about whether the file opens.

One shared-code change made that possible without a second parser:
`crate/src/persist/chunk.rs#pub(super) fn scan_frame` now frames a chunk and
reports its two checksums, and `read_frame` is three lines on top turning a
mismatch into `LoadError::ChunkChecksum`. That is what lets the dump list the
chunks *after* a damaged one — the case a hex editor was previously the only
answer to.

`crate/examples/dump.rs` is the CLI (`cargo run --example dump -- <file>`), an
example rather than a `[[bin]]` so it never ships in a release build; a refused
document exits **0**, since printing why a file will not open is the job. Nine
host tests, including two panic sweeps (every prefix and every single-bit flip
of a real file, and every mutation of the `DOC `/`TOPO` payloads) and the
frozen `v1.aurora` fixture dumped in full — the shape of file this command
actually gets pointed at.
