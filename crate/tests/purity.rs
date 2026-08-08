//! Invariants 1 and 2 as tests (`TOOL-12`, `TOOL-23`).
//!
//! Two of `AGENTS.md`'s non-negotiable invariants are invisible to every other
//! gate in this repo, and they are invisible for the same reason: what each one
//! forbids is ordinary Rust that compiles clean on both targets. This file
//! checks both by reading the **source text**, because the source text is the
//! only place either violation can be seen at all.
//!
//! | Invariant | The rule checked here | Detector |
//! | --- | --- | --- |
//! | 1, purity split | no module outside `BOUNDARY_MODULES` names `wgpu` / `wasm-bindgen` / `web-sys` | `no_pure_module_names_the_gpu_or_dom_stack` |
//! | 2, f64 kernel / f32 GPU | no `#[wasm_bindgen]`-exported signature names `f32` | `no_exported_signature_narrows_a_scalar_to_f32` |
//!
//! Neither is a check anyone forgot to run — **every available check is
//! structurally blind to them**:
//!
//! - On the host the GPU stack is not in the dependency graph at all (the
//!   `[target.'cfg(target_arch = "wasm32")'.dependencies]` block in
//!   `crate/Cargo.toml`), so `cargo test` compiles a
//!   `#[cfg_attr(target_arch = "wasm32", ...)]` attribute *out* and cannot see
//!   what it names.
//! - `cargo check --target wasm32-unknown-unknown` compiles it and it is
//!   perfectly legal there, so the wasm leg passes too.
//! - `clippy` and `fmt` have no opinion about which module imports what, and
//!   none at all about whether a parameter should have been wider.
//! - `pnpm typecheck` cannot help with invariant 2 either: a JavaScript `number`
//!   *is* an f64, so `wasm-bindgen` generates `number` for an `f32` parameter
//!   and for an `f64` one alike. The narrowing is invisible in TypeScript by
//!   construction.
//!
//! So all four legs of `scripts/task.sh done` pass on a file that contradicts
//! either invariant. That is the same shape as the `TOOL-6` shader typo: a green
//! gate over a broken rule.
//!
//! # Invariant 1: what is checked
//!
//! Every `*.rs` file under `crate/src`, minus `BOUNDARY_MODULES`, must not name
//! any of `FORBIDDEN` outside a comment — in **any** form: `use`, path-qualified
//! call, derive, or `cfg_attr` attribute. Comments are stripped first because
//! four modules legitimately *discuss* the boundary in prose (`geometry/mod.rs`,
//! `kernel/mod.rs`, `camera.rs` and `command/session.rs` all do), and a rule
//! that forbade describing the invariant would be self-defeating. String
//! literals are deliberately **not** stripped, so a `#[cfg(feature =
//! "wasm-bindgen")]` is still a finding.
//!
//! # `KNOWN` is empty, and that is the interesting part
//!
//! `TOOL-12` landed this detector over a tree that was already red: `camera.rs`
//! annotated `Projection` and `StandardView` with a `cfg_attr`-gated
//! `wasm_bindgen`, and fixing it changed an exported API, which `TOOL-12` was
//! not authorised to decide. `PLAN.md` offered two ways to ship a detector in
//! that state and this file took the second: **the violation was frozen in
//! `KNOWN`, asserted exactly, rather than the test being `#[ignore]`d.**
//!
//! That choice is why the entry is gone rather than still here. An `#[ignore]`d
//! test is not run by `cargo test`, so `done` and CI would have stayed green on
//! a file contradicting the invariant — the exact property `TOOL-12` existed to
//! end, preserved in a new file that looked like it fixed it. A frozen entry
//! instead kept the detector **live**, made the count movable only on purpose,
//! and — because the assertion runs in both directions — turned removing the
//! `cfg_attr` into a failure whose message said to delete the entry. `0.7b` did
//! exactly that under **D29**: the enums keep plain Rust definitions in
//! `camera.rs` and gained `wasm_bindgen` mirrors in `wasm_api.rs`, converting
//! with `From` both ways.
//!
//! So the list is retained at length zero rather than deleted with its
//! machinery. An empty `KNOWN` states that the invariant currently holds with no
//! exceptions, which is a stronger claim than a file that never had a way to
//! record one — and the next agent who must leave a violation in place has the
//! mechanism, and the rule that an entry names an owner, already written.
//!
//! `TOOL-23` needed none: it landed over a clean tree, and its check has no
//! exception list at all. If one is ever needed it should be a second `KNOWN`,
//! written to the rules above, and not a widening of the rule to accommodate it.
//!
//! # Invariant 2: what is checked, and what is deliberately not
//!
//! The unit is the **exported signature**: a `#[wasm_bindgen]` free function, a
//! `pub` method of a `#[wasm_bindgen] impl`, or a `pub` field of a
//! `#[wasm_bindgen] struct` (which generates a getter and a setter, so it is a
//! signature too). If one names `f32` — as a parameter, a return type, an
//! element of a slice, or on a continuation line of a signature that wrapped —
//! the test fails.
//!
//! **It is not a scan of the file for `f32`, and that is the whole design.**
//! `wasm_api.rs` holds `DEFAULT_COLOR: [f32; 4]` and a per-object `color` field
//! that are f32 because `ObjectData` uploads them to the GPU. Those are the
//! *correct* side of invariant 2 — f32 belongs at the GPU — and a blanket scan
//! that fired on them would be a gate that cries wolf about the thing the
//! invariant explicitly permits, which is how a gate gets deleted by the first
//! agent it annoys. Scoping to exported signatures excludes both **by
//! construction** rather than by exception: a private `const` and a private
//! field are not signatures, so they are never candidates.
//!
//! The evidence this exists at all is a duration, not an opinion.
//! `add_extrusion` took `&[f32]` from `0.7` (2026-08-05) until `0.7c` widened it
//! (2026-08-07). For those two days every automated gate was green while
//! `PLAN.md` called it the repo's one live breach of a non-negotiable invariant.
//! It was found by a human reading the file. That exact signature is a fixture
//! below, so the claim "this would have caught it" is measured rather than
//! asserted.
//!
//! What the check cannot see, stated so nobody assumes otherwise: an `f32`
//! reached through a type alias, or an export generated by a macro. Both would
//! need a resolver rather than a reader. A type alias to `f32` in an exported
//! signature is the realistic one; there is none today.
//!
//! # Why one file, and why invariant 1 is what makes invariant 2 complete
//!
//! `TOOL-23` had to choose between a second file under `crate/tests/` and a
//! second checker here, and record the choice rather than take it silently. It
//! took the second, for three reasons in ascending order of weight:
//!
//! 1. `crate/tests/` is declared by `SETUP-3`, so a new file there is a
//!    task-graph change and not a mid-session judgement call (D31).
//! 2. The two checks share the tree walk, the comment stripper and the
//!    identifier-boundary matching. A second file would fork `strip_comments`,
//!    and a comment lexer maintained twice drifts.
//! 3. **The scan is complete only because invariant 1 holds.** Invariant 2's
//!    check reads `BOUNDARY_MODULES` and nothing else, and that is sound
//!    precisely because the test above it proves no other module in `crate/src`
//!    may so much as *name* `wasm_bindgen` — so no other module can carry an
//!    export for this one to miss. The two checks are one argument, and putting
//!    them in one file is what keeps the second half from being read as an
//!    arbitrary allow-list.
//!
//! That third point is also the D12 answer for `SETUP-3`, which splits the crate
//! and may add a second module with exported signatures: both checks take their
//! file list from the single `BOUNDARY_MODULES` constant, so adding the new
//! boundary module there extends the export scan in the same edit — and the
//! completeness argument survives, because it depends on the constant being the
//! same one for both.
//!
//! No new dependencies: reading `src/**/*.rs` with `std::fs` and matching
//! strings is the whole job. `syn` would be a parser standing in for a grep —
//! and the export scanner below is deliberately a line scanner with brace
//! tracking, not a parser, for the same reason.

use std::path::{Path, PathBuf};

/// Root of the tree scanned. `CARGO_MANIFEST_DIR` rather than a relative path
/// so the test does not depend on the working directory `cargo test` chose.
const SRC_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// The modules invariant 1 names as the GPU/DOM boundary, relative to
/// `SRC_DIR`. These are the only files allowed to name the GPU stack, and all
/// three are `#[cfg(target_arch = "wasm32")]` in `lib.rs`.
///
/// **Read by both checks, in opposite directions**, which is why there is one
/// constant and not two. Invariant 1 *excludes* these files from its scan;
/// invariant 2 scans *only* these files, for exported signatures. The second is
/// complete because of the first — see the module header — so a module added
/// here gains the export scan in the same edit that exempts it from the purity
/// scan, and the two can never disagree about where the boundary is.
///
/// `SETUP-3` replaces this list with "the wasm crate" once the kernel is its own
/// package. It must **update** this test rather than delete it: a manifest
/// enforces the dependency half, but nothing in a manifest stops a `cfg_attr` on
/// a re-exported type or an `f32` in an exported signature, which are precisely
/// the two violations found here.
const BOUNDARY_MODULES: [&str; 3] = ["renderer.rs", "scene.rs", "wasm_api.rs"];

/// The names a pure module may not use. Both spellings of each crate are
/// listed: Rust code says `wasm_bindgen`, but a manifest key, a feature gate or
/// a `#[cfg(feature = "...")]` string says `wasm-bindgen`, and the hyphenated
/// form inside a string literal is exactly the case that survives comment
/// stripping.
const FORBIDDEN: [&str; 5] = ["wgpu", "wasm_bindgen", "wasm-bindgen", "web_sys", "web-sys"];

/// A violation that exists today, is not this row's to fix, and is asserted
/// **exactly** so that the total can only change on purpose.
struct KnownViolation {
    /// Path relative to `SRC_DIR`, with `/` separators.
    file: &'static str,
    /// The offending source line, trimmed. A literal rather than a line number
    /// (D24): `camera.rs` will shift lines and this must not go stale when it
    /// does.
    line: &'static str,
    /// How many times that line appears. Not "at least": a fifth copy is a new
    /// violation even though it is a familiar one.
    count: usize,
    /// Why it is here and who owns removing it.
    why: &'static str,
}

/// Every violation known to exist. **Empty since `0.7b` (D29, 2026-08-07)**,
/// which cleared the one entry this list shipped with — `camera.rs`'s two
/// `cfg_attr`-gated `wasm_bindgen` attributes — by mirroring `Projection` and
/// `StandardView` in `wasm_api.rs`.
///
/// **Adding a row here is a decision, not a workaround.** The point of the
/// list is that it is short and that every entry names an owner; a new entry
/// means someone chose to leave the invariant broken, and the review is the
/// `PLAN.md` note that has to accompany it. An empty list is the state to
/// return to, not a state to grow away from.
const KNOWN: [KnownViolation; 0] = [];

/// One line of one file that names something in `FORBIDDEN`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    /// Path relative to `SRC_DIR`, with `/` separators.
    file: String,
    /// 1-based, for a human reading the failure. Never used to *match* a known
    /// violation — see `KnownViolation::line`.
    line_number: usize,
    /// The source line, trimmed.
    text: String,
    /// Which names matched, in `FORBIDDEN` order.
    names: Vec<&'static str>,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{} names {} -- {}",
            self.file,
            self.line_number,
            self.names.join(", "),
            self.text
        )
    }
}

// ---------------------------------------------------------------------------
// Source scanning
// ---------------------------------------------------------------------------

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn find_from(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= haystack.len() || needle.len() > haystack.len() - from {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Which `FORBIDDEN` names a line contains, as whole identifiers.
///
/// The boundary is checked on the **left only**. `use_wgpu` is a field name and
/// not a dependency, so requiring a non-identifier byte before the match
/// suppresses it; but `wgpu_types` and `wasm_bindgen_futures` are real crates,
/// so requiring one *after* the match would let the two most likely siblings of
/// each forbidden name through. Missing those is the expensive error, and a
/// gate that reports a suspicious identifier is cheap to read.
fn names_in(line: &str) -> Vec<&'static str> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    for needle in FORBIDDEN {
        let mut at = 0;
        while let Some(pos) = find_from(bytes, needle.as_bytes(), at) {
            if pos == 0 || !is_ident_byte(bytes[pos - 1]) {
                found.push(needle);
                break;
            }
            at = pos + 1;
        }
    }
    found
}

/// What [`strip`] does with the *contents* of a string or character literal.
///
/// The two checks want opposite things, and both are deliberate:
///
/// * `Keep` — invariant 1's scan. A `#[cfg(feature = "wasm-bindgen")]` is a
///   dependency written inside a literal, so blanking literals would hide the
///   one form of the violation that survives comment stripping.
/// * `Blank` — invariant 2's scan, which counts braces to know where an `impl`
///   block ends. A `format!("dropping {}")` or a `'{'` would desynchronise that
///   count, and every item after it would be attributed to the wrong block.
///   Nothing about an exported signature can hide in a literal, so there is
///   nothing to lose.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Literals {
    Keep,
    Blank,
}

/// Replace every comment with spaces, preserving byte length and line breaks so
/// reported line numbers still point at the real line.
fn strip_comments(source: &str) -> String {
    strip(source, Literals::Keep)
}

/// [`strip_comments`], and literal contents blanked as well.
fn strip_comments_and_literals(source: &str) -> String {
    strip(source, Literals::Blank)
}

/// Replace every comment with spaces, preserving byte length and line breaks so
/// reported line numbers still point at the real line.
///
/// This is a comment lexer, not a Rust parser: it tracks string, raw string and
/// character literals only so far as is needed to know that a `//` inside
/// `"http://x"` does not start a comment. Whether their contents survive is the
/// caller's choice — see [`Literals`].
///
/// Where a construct is ambiguous the code resolves it toward **scanning more
/// text, not less** (a `'` that might be a lifetime is treated as a lifetime, so
/// what follows stays visible). That biases the gate toward a false positive,
/// which someone reads, over a false negative, which nobody sees.
fn strip(source: &str, literals: Literals) -> String {
    let src = source.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(src.len());
    let mut i = 0;

    // Blank out `src[i..end]`, keeping newlines so line numbering survives.
    fn blank(out: &mut Vec<u8>, src: &[u8], range: std::ops::Range<usize>) {
        for &b in &src[range] {
            out.push(if b == b'\n' { b'\n' } else { b' ' });
        }
    }

    // A literal: copied verbatim or blanked, per the caller's choice. Blanking
    // still preserves length and newlines, so a multi-line raw string does not
    // shift the line numbers of everything after it.
    fn emit(out: &mut Vec<u8>, src: &[u8], range: std::ops::Range<usize>, literals: Literals) {
        match literals {
            Literals::Keep => out.extend_from_slice(&src[range]),
            Literals::Blank => blank(out, src, range),
        }
    }

    while i < src.len() {
        // Line comment, including `///` and `//!`.
        if src[i] == b'/' && src.get(i + 1) == Some(&b'/') {
            let end = find_from(src, b"\n", i).unwrap_or(src.len());
            blank(&mut out, src, i..end);
            i = end;
            continue;
        }

        // Block comment. Rust nests them, so count depth rather than stopping
        // at the first `*/`.
        if src[i] == b'/' && src.get(i + 1) == Some(&b'*') {
            let start = i;
            let mut depth = 0usize;
            while i < src.len() {
                if src[i] == b'/' && src.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                } else if src[i] == b'*' && src.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            blank(&mut out, src, start..i);
            continue;
        }

        // Raw string: `r"..."`, `r#"..."#`, `br##"..."##`. Copied verbatim.
        if src[i] == b'r' || (src[i] == b'b' && src.get(i + 1) == Some(&b'r')) {
            let r = if src[i] == b'b' { i + 1 } else { i };
            let mut h = r + 1;
            while src.get(h) == Some(&b'#') {
                h += 1;
            }
            let hashes = h - (r + 1);
            let opens_raw = src.get(h) == Some(&b'"') && (i == 0 || !is_ident_byte(src[i - 1]));
            if opens_raw {
                let mut close = String::from("\"");
                close.push_str(&"#".repeat(hashes));
                let end =
                    find_from(src, close.as_bytes(), h + 1).map_or(src.len(), |p| p + close.len());
                emit(&mut out, src, i..end, literals);
                i = end;
                continue;
            }
        }

        // Ordinary string. `\"` does not end it.
        if src[i] == b'"' {
            let start = i;
            i += 1;
            while i < src.len() {
                match src[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            i = i.min(src.len());
            emit(&mut out, src, start..i, literals);
            continue;
        }

        // Character literal, distinguished from a lifetime. `'\n'` and `'a'`
        // are literals; `'a` in `Foo<'a>` is not. Anything unrecognised falls
        // through as a lifetime tick, which only ever exposes more text.
        if src[i] == b'\'' {
            let escaped = src.get(i + 1) == Some(&b'\\');
            let one_char = src.get(i + 2) == Some(&b'\'') && !escaped;
            if escaped {
                let start = i;
                i += 2; // the backslash and whatever it escapes
                while i < src.len() && src[i] != b'\'' {
                    i += 1;
                }
                i = (i + 1).min(src.len());
                emit(&mut out, src, start..i, literals);
                continue;
            }
            if one_char {
                emit(&mut out, src, i..i + 3, literals);
                i += 3;
                continue;
            }
        }

        out.push(src[i]);
        i += 1;
    }

    String::from_utf8(out).expect("blanking ASCII comment bytes preserves UTF-8")
}

/// Every `*.rs` file under `SRC_DIR`, as paths relative to it with `/`
/// separators, sorted so failures report in a stable order.
///
/// The tree is walked rather than listed, so a module added tomorrow is covered
/// without anyone remembering to add it here.
fn rust_sources() -> Vec<String> {
    let root = PathBuf::from(SRC_DIR);
    let mut stack = vec![root.clone()];
    let mut files = Vec::new();

    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries {
            let path = entry.expect("cannot read a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(relative(&root, &path));
            }
        }
    }

    files.sort();
    files
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .expect("every scanned path is under SRC_DIR")
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Scan the tree, skipping `allowed`. Taking the allow-list as a parameter is
/// what lets `emptying_the_allow_list_finds_the_gpu_modules` prove the scanner
/// can see anything at all.
fn scan(allowed: &[&str]) -> Vec<Finding> {
    let root = PathBuf::from(SRC_DIR);
    let mut findings = Vec::new();

    for file in rust_sources() {
        if allowed.contains(&file.as_str()) {
            continue;
        }
        let path = root.join(&file);
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));

        for (index, line) in strip_comments(&source).lines().enumerate() {
            let names = names_in(line);
            if !names.is_empty() {
                findings.push(Finding {
                    file: file.clone(),
                    line_number: index + 1,
                    // The stripped line, not the original: a comment on the same
                    // line as the code would otherwise reappear in the message
                    // and in `KNOWN`.
                    text: line.trim().to_string(),
                    names,
                });
            }
        }
    }

    findings.sort();
    findings
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn no_pure_module_names_the_gpu_or_dom_stack() {
    let findings = scan(&BOUNDARY_MODULES);

    // Every known violation must still be present, exactly as often as
    // recorded. Fewer means someone fixed it and this list is now lying about
    // the tree; more means the violation spread.
    let mut accounted = 0usize;
    for known in &KNOWN {
        let seen = findings
            .iter()
            .filter(|f| f.file == known.file && f.text == known.line)
            .count();
        accounted += seen;

        assert!(
            seen > 0,
            "`{}` no longer contains `{}`.\n\n\
             If that is because the violation was fixed: delete this entry from \
             `KNOWN` in crate/tests/purity.rs and the gate goes green with one \
             fewer exception. If the line merely moved or was reworded, update \
             the entry -- do not widen it.\n\n\
             Why it was recorded: {}",
            known.file,
            known.line,
            known.why
        );
        assert_eq!(
            seen, known.count,
            "`{}` contains `{}` {seen} times, but `KNOWN` records {}.\n\n\
             A new copy of a known violation is still a new violation. Do not \
             raise the count to make this pass unless the increase was a \
             deliberate, recorded decision.\n\n\
             Why it was recorded: {}",
            known.file, known.line, known.count, known.why
        );
    }

    let new: Vec<&Finding> = findings
        .iter()
        .filter(|f| !KNOWN.iter().any(|k| k.file == f.file && k.line == f.text))
        .collect();

    assert!(
        new.is_empty(),
        "invariant 1 violated -- {} pure module line(s) name the GPU or DOM stack:\n\n{}\n\n\
         Only {} may name {:?}. Everything else in crate/src is pure by \
         `AGENTS.md` invariant 1, and neither `cargo test` nor the wasm32 check \
         can see a target-gated reference: the host compiles it out and wasm32 \
         accepts it.\n\n\
         The fix is to move the type across the boundary -- \
         `command/session.rs` and its mirror in `wasm_api.rs` are the worked \
         example -- not to add an entry to `KNOWN`.",
        new.len(),
        new.iter()
            .map(|f| format!("  {f}"))
            .collect::<Vec<_>>()
            .join("\n"),
        BOUNDARY_MODULES.join(", "),
        FORBIDDEN,
    );

    // Anti-vacuity for `KNOWN` itself: the loop above proves each entry is
    // present, this proves nothing else was quietly swallowed by matching two
    // entries at once.
    let expected: usize = KNOWN.iter().map(|k| k.count).sum();
    assert_eq!(
        accounted, expected,
        "the `KNOWN` list matched {accounted} findings but claims {expected}"
    );
}

// ---------------------------------------------------------------------------
// Tests of the gate itself
//
// A source-text check that silently matches nothing passes forever. `TOOL-2`
// shipped exactly that way once, so the scanner is measured here rather than
// trusted.
// ---------------------------------------------------------------------------

#[test]
fn emptying_the_allow_list_finds_the_gpu_modules() {
    // The check `PLAN.md` asked for by name: with nothing allowed, the three
    // boundary modules must light up. If this passes with an empty allow-list
    // producing no findings, the gate above is vacuous and proves nothing.
    let findings = scan(&[]);

    for module in BOUNDARY_MODULES {
        let hits = findings.iter().filter(|f| f.file == module).count();
        assert!(
            hits > 0,
            "with an empty allow-list, `{module}` produced no findings -- the \
             scanner is not reading the GPU stack it exists to detect, so the \
             real gate is vacuous"
        );
    }
}

#[test]
fn the_scan_reads_the_whole_tree() {
    let files = rust_sources();

    assert!(
        files.len() > 20,
        "found only {} .rs files under {SRC_DIR} -- the walk is not descending \
         into subdirectories",
        files.len()
    );
    for expected in ["lib.rs", "camera.rs", "kernel/tol.rs", "kernel/topo/mod.rs"] {
        assert!(
            files.iter().any(|f| f == expected),
            "`{expected}` is not in the scanned set: {files:?}"
        );
    }
}

#[test]
fn comments_are_stripped_and_code_is_not() {
    // The four modules that discuss the boundary in prose must not be findings;
    // these are the exact shapes they use.
    let prose = "\
//! Nothing here may depend on `wgpu`, `wasm-bindgen` or `web-sys`.
/// The `wasm_bindgen` mirror in `wasm_api.rs` is a field-by-field copy.
// plain comment naming web_sys
/* block comment naming wgpu */
/* nested /* wgpu */ still a comment */
";
    for line in strip_comments(prose).lines() {
        assert!(
            names_in(line).is_empty(),
            "comment text leaked through the stripper: {line:?}"
        );
    }

    // Line numbering must survive stripping, or every finding points at the
    // wrong line.
    assert_eq!(strip_comments(prose).lines().count(), 5);

    // Code in every form the invariant names.
    for code in [
        "use wgpu::Device;",
        "#[cfg_attr(target_arch = \"wasm32\", wasm_bindgen::prelude::wasm_bindgen)]",
        "#[derive(wasm_bindgen::prelude::wasm_bindgen)]",
        "    let w = web_sys::window();",
        "#[cfg(feature = \"wasm-bindgen\")]",
        "use wasm_bindgen_futures::spawn_local;",
    ] {
        let stripped = strip_comments(code);
        assert!(
            !names_in(&stripped).is_empty(),
            "not detected as a violation: {code:?}"
        );
    }
}

#[test]
fn a_name_is_matched_as_an_identifier_not_a_substring() {
    // Left boundary: a forbidden name buried in a longer identifier is not a
    // dependency.
    assert!(names_in("let use_wgpu = false;").is_empty());
    assert!(names_in("struct NoWebSys;").is_empty());

    // ...but the crates that extend a forbidden name are.
    assert_eq!(names_in("use wgpu_types::Features;"), vec!["wgpu"]);

    // `wasm32` is a target name, not a crate, and appears all over `lib.rs`.
    assert!(names_in("#[cfg(target_arch = \"wasm32\")]").is_empty());

    // Both spellings, and a line naming two distinct crates.
    assert_eq!(
        names_in("wasm_bindgen and web-sys"),
        vec!["wasm_bindgen", "web-sys"]
    );
}

#[test]
fn literals_do_not_start_comments_and_are_still_scanned() {
    // A `//` inside a string must not blank the rest of the line, or a
    // violation after one becomes invisible.
    let line = r#"let url = "https://example.com"; use wgpu::Device;"#;
    assert_eq!(names_in(&strip_comments(line)), vec!["wgpu"]);

    // Same for an escaped quote, a raw string, and a character literal holding
    // a quote or a backslash -- each of which would desynchronise a stripper
    // that only counted `"`.
    for line in [
        r#"let s = "he said \"//\""; use wgpu::Device;"#,
        r##"let s = r#"a "//" b"#; use wgpu::Device;"##,
        r#"let q = '"'; use wgpu::Device;"#,
        r#"let b = '\\'; use wgpu::Device;"#,
    ] {
        assert_eq!(
            names_in(&strip_comments(line)),
            vec!["wgpu"],
            "stripper lost the code after a literal: {line:?}"
        );
    }

    // A lifetime is not a character literal; treating it as one would swallow
    // the code that follows.
    let lifetime = "fn f<'a>(x: &'a str) { use wgpu::Device; }";
    assert_eq!(names_in(&strip_comments(lifetime)), vec!["wgpu"]);

    // String contents are kept deliberately: a feature gate is a dependency.
    assert_eq!(
        names_in(&strip_comments(r#"#[cfg(feature = "web-sys")]"#)),
        vec!["web-sys"]
    );
}

#[test]
fn blanking_literals_keeps_the_line_count_and_hides_stray_braces() {
    // The property invariant 2's brace tracking depends on: a literal may
    // contain an unbalanced brace, and it must not be counted.
    let source = "let s = \"{{{\";\nlet c = '}';\n";
    let blanked = strip_comments_and_literals(source);

    assert_eq!(blanked.matches('{').count(), 0);
    assert_eq!(blanked.matches('}').count(), 0);
    assert_eq!(blanked.lines().count(), source.lines().count());
    assert_eq!(blanked.len(), source.len(), "blanking must preserve length");

    // A multi-line raw string is blanked without collapsing its newlines, or
    // every reported line number after one is wrong.
    let raw = "let s = r#\"a\nb\nc\"#;\nlet d = 1;\n";
    assert_eq!(
        strip_comments_and_literals(raw).lines().count(),
        raw.lines().count()
    );

    // ...and `Keep` still keeps them, which is what invariant 1 relies on.
    assert!(strip_comments(source).contains("{{{"));
}

// ---------------------------------------------------------------------------
// Invariant 2's boundary half: no exported signature narrows to f32 (`TOOL-23`)
//
// See the module header for why this lives in `purity.rs`, why the unit is the
// exported signature rather than the token `f32`, and why reading
// `BOUNDARY_MODULES` alone is complete.
// ---------------------------------------------------------------------------

/// One `#[wasm_bindgen]`-exported signature found in a boundary module.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Export {
    /// 1-based line where the signature begins — the `fn` or field line, not
    /// the attribute above it.
    line_number: usize,
    /// A label a human can find in the file: `fn create`, `Aurora::add_box`,
    /// `Handle.scale`.
    item: String,
    /// The signature, whitespace collapsed onto one line and the body dropped.
    ///
    /// One line **because signatures wrap.** `add_box` spans nine lines in
    /// `wasm_api.rs`, so a per-line check would miss an `f32` on any of the
    /// eight after the first — `TOOL-19`'s class of blind spot, avoided here by
    /// making the signature rather than the line the unit. There is a fixture
    /// for it below.
    text: String,
}

impl std::fmt::Display for Export {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "line {}: {} -- {}",
            self.line_number, self.item, self.text
        )
    }
}

/// The two kinds of `#[wasm_bindgen]` block whose *contents* are exported.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    /// `#[wasm_bindgen] impl Foo` — every `pub fn` inside is exported.
    Impl,
    /// `#[wasm_bindgen] pub struct Foo` — every `pub` field becomes a getter
    /// and a setter, which are signatures like any other.
    Struct,
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `text` names `f32` as a whole token.
///
/// **Both boundaries are closed here, unlike [`names_in`], and the difference is
/// deliberate.** `names_in` leaves the right boundary open because `wgpu_types`
/// and `wasm_bindgen_futures` are real crates and missing them is the expensive
/// error. `f32` is not a crate but a primitive *type name*: it is one exact
/// token, and `f32x4` or `f32_le` would be different types entirely. Leaving the
/// right boundary open there would buy nothing and cost a false positive, which
/// on this check is the failure mode that gets a gate deleted.
fn names_f32(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(pos) = find_from(bytes, b"f32", at) {
        let before = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let after = bytes.get(pos + 3).is_none_or(|b| !is_ident_byte(*b));
        if before && after {
            return true;
        }
        at = pos + 1;
    }
    false
}

/// `{` minus `}` on one already-cleaned line.
fn brace_delta(line: &str) -> i32 {
    line.chars()
        .map(|c| match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        })
        .sum()
}

/// The name of a `pub fn`, or `None` for anything `wasm-bindgen` would not
/// export.
///
/// `pub(crate)` and `pub(super)` are **not** exports: `wasm-bindgen` exports
/// only fully public items, so firing on a restricted one would be a false
/// positive about code that never crosses to JavaScript.
fn exported_fn_name(line: &str) -> Option<&str> {
    let mut rest = line.strip_prefix("pub ")?.trim_start();
    while let Some(next) = ["async ", "unsafe ", "const "]
        .iter()
        .find_map(|kw| rest.strip_prefix(*kw))
    {
        rest = next.trim_start();
    }
    let name = rest.strip_prefix("fn ")?.trim_start();
    let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
    (end > 0).then(|| &name[..end])
}

/// The type an `impl` block is for: `Aurora` from `impl Aurora {`, from
/// `impl<'a> Aurora<'a> {`, and from `impl Trait for Aurora {`.
fn impl_type(line: &str) -> Option<String> {
    let rest = line.strip_prefix("impl")?;
    if rest.starts_with(is_ident_char) {
        return None; // `implements_something()`, not an item.
    }
    let head = rest.split('{').next().unwrap_or(rest).trim();
    let last = head.split_whitespace().next_back()?;
    let name = last.split('<').next().unwrap_or(last);
    (!name.is_empty()).then(|| name.to_owned())
}

/// The name of a `pub struct`.
fn pub_struct_name(line: &str) -> Option<String> {
    let name = line.strip_prefix("pub struct ")?.trim_start();
    let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
    (end > 0).then(|| name[..end].to_owned())
}

/// A `pub name: Type` field, as `(name, type)`.
fn pub_field(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("pub ")?.trim_start();
    // A nested item is not a field.
    for keyword in [
        "fn ", "async ", "unsafe ", "const ", "struct ", "enum ", "type ", "mod ", "use ",
        "static ", "trait ", "impl ",
    ] {
        if rest.starts_with(keyword) {
            return None;
        }
    }
    let (name, ty) = rest.split_once(':')?;
    let name = name.trim();
    if name.is_empty() || !name.chars().all(is_ident_char) {
        return None;
    }
    let ty = ty.trim().trim_end_matches(',').trim();
    (!ty.is_empty()).then(|| (name.to_owned(), ty.to_owned()))
}

/// The signature starting at `lines[start]`, joined across the lines it wraps
/// onto and stopping at the body `{` or at `;`.
///
/// Parenthesis depth is tracked so the `{` of a body is told apart from
/// anything inside the parameter list. The 64-line cap is a guard against a
/// malformed file turning this into a whole-file read, not a real limit: the
/// longest signature in the tree is nine lines.
fn signature_from(lines: &[&str], start: usize) -> String {
    let mut text = String::new();
    let mut paren = 0i32;

    'lines: for line in lines.iter().skip(start).take(64) {
        for ch in line.chars() {
            match ch {
                '(' => paren += 1,
                ')' => paren -= 1,
                '{' | ';' if paren == 0 => break 'lines,
                _ => {}
            }
            text.push(ch);
        }
        text.push(' ');
    }

    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every `#[wasm_bindgen]`-exported signature in one source file.
///
/// A pure function of the source text — the shape `TOOL-18` settled on — so the
/// failing fixtures below are synthetic sources rather than edits to the tree.
/// A gate that has never once failed is how `TOOL-2` first shipped broken.
///
/// It is a line scanner with brace tracking, not a parser. Comments are stripped
/// and literals blanked first, so a `#[wasm_bindgen]` written inside a doc
/// comment does not invent an export and a `'{'` does not close an `impl` block
/// early.
fn exported_signatures(source: &str) -> Vec<Export> {
    let cleaned = strip_comments_and_literals(source);
    let lines: Vec<&str> = cleaned.lines().collect();

    let mut exports = Vec::new();
    let mut depth = 0i32;
    // Set by a `#[wasm_bindgen...]` attribute and consumed by the next item.
    let mut marked = false;
    // The exported block we are inside: its owner, its kind, and the brace depth
    // its members sit at.
    let mut block: Option<(String, Block, i32)> = None;

    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        let entry_depth = depth;
        let delta = brace_delta(raw);

        if line.is_empty() {
            depth += delta;
            continue;
        }

        // Attributes stack, so a `#[derive(...)]` between the marker and the
        // item must not clear the mark.
        if line.starts_with("#[") {
            marked |= line.contains("wasm_bindgen");
            depth += delta;
            continue;
        }

        if let Some((owner, Block::Struct, body)) = &block {
            if entry_depth == *body {
                if let Some((name, ty)) = pub_field(line) {
                    exports.push(Export {
                        line_number: index + 1,
                        item: format!("{owner}.{name}"),
                        text: format!("pub {name}: {ty}"),
                    });
                }
            }
        }

        // A method of an exported `impl` needs no marker of its own; a free
        // function needs one. Requiring the exact depth keeps a `fn` nested
        // inside a method body out.
        let owner = match &block {
            Some((owner, Block::Impl, body)) if entry_depth == *body => Some(owner.clone()),
            _ => None,
        };
        if let Some(name) = exported_fn_name(line) {
            if marked || owner.is_some() {
                exports.push(Export {
                    line_number: index + 1,
                    item: match &owner {
                        Some(owner) => format!("{owner}::{name}"),
                        None => format!("fn {name}"),
                    },
                    text: signature_from(&lines, index),
                });
            }
        }

        if marked && block.is_none() {
            if let Some(owner) = impl_type(line) {
                block = Some((owner, Block::Impl, entry_depth + 1));
            } else if let Some(owner) = pub_struct_name(line) {
                block = Some((owner, Block::Struct, entry_depth + 1));
            }
        }

        marked = false;
        depth += delta;

        if let Some((_, _, body)) = &block {
            if depth < *body {
                block = None;
            }
        }
    }

    exports
}

/// Read one boundary module's source.
fn boundary_source(module: &str) -> String {
    let path = PathBuf::from(SRC_DIR).join(module);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {} -- `BOUNDARY_MODULES` names a file that is not \
             there. If a module moved, update the constant; both invariants \
             read it.\n{e}",
            path.display()
        )
    })
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn no_exported_signature_narrows_a_scalar_to_f32() {
    let mut findings = Vec::new();
    let mut scanned = 0usize;

    for module in BOUNDARY_MODULES {
        for export in exported_signatures(&boundary_source(module)) {
            scanned += 1;
            if names_f32(&export.text) {
                findings.push(format!("  {module} {export}"));
            }
        }
    }

    // Anti-vacuity. A source-text check that matches nothing passes forever,
    // and the export surface is exactly the thing `2.1` is about to rewrite.
    assert!(
        scanned > 0,
        "no exported signature was found in any of {} -- the scanner is not \
         reading the boundary it exists to check, so this gate is vacuous",
        BOUNDARY_MODULES.join(", ")
    );

    assert!(
        findings.is_empty(),
        "invariant 2 violated -- {} exported signature(s) name `f32`:\n\n{}\n\n\
         A JavaScript `number` is an f64, so an `f32` parameter narrows every \
         coordinate on the way *in* -- before the model-origin offset \
         (invariant 3) that is the whole reason f32 is safe at the GPU -- and \
         buys nothing: TypeScript sees `number` either way. Widen it to f64 \
         (`&[f64]` and `Float64Array` for a list), as `D30` did for \
         `addExtrusion`.\n\n\
         f32 at the GPU is correct and is not what this checks: `DEFAULT_COLOR` \
         and `ObjectData.color` are not exported signatures and never fire \
         here.",
        findings.len(),
        findings.join("\n"),
    );
}

// ---------------------------------------------------------------------------
// Tests of the export scanner
// ---------------------------------------------------------------------------

#[test]
fn the_scanner_finds_the_real_export_surface() {
    let exports = exported_signatures(&boundary_source("wasm_api.rs"));
    let items: Vec<&str> = exports.iter().map(|e| e.item.as_str()).collect();

    // A floor, not an equality: this surface is meant to grow, and `2.1` is
    // about to rewrite it. Pinning a count would make an unrelated task red.
    // (Contrast `KNOWN`, where the exact count *is* the property.)
    assert!(
        exports.len() >= 12,
        "found only {} exported signatures in wasm_api.rs: {items:?}",
        exports.len()
    );

    for expected in [
        "fn create",              // a free function, marked directly
        "Aurora::start",          // a method of a `#[wasm_bindgen] impl`
        "Aurora::add_extrusion",  // the historical breach, now f64
        "Aurora::set_projection", // carries its own `js_name` attribute
    ] {
        assert!(
            items.contains(&expected),
            "`{expected}` is not in the scanned export surface: {items:?}"
        );
    }

    // Private items inside an exported `impl` are not exported, and neither is
    // a method of an unmarked one. If these appeared, the scan would be
    // over-approximating and would eventually fire on correct GPU-side code.
    for private in [
        "Aurora::add_solid",
        "App::document_bounds",
        "App::sync_scene",
    ] {
        assert!(
            !items.contains(&private),
            "`{private}` is private but was scanned as an export: {items:?}"
        );
    }

    // A wrapped signature is captured whole, or an `f32` on a continuation line
    // is invisible (`TOOL-19`'s failure, in a different file).
    //
    // The return type is the *tail* marker and nothing more: it is here so a
    // scanner that stopped at the first newline fails, not because the invariant
    // cares what `addBox` returns. It was `-> Option<usize>` until `2.1`
    // (2026-08-07) made the return an object handle packed into the 53 bits a
    // JavaScript `number` carries. If it changes again, move the marker — the
    // thing under test is the join, and `height: f64` is what pins the middle.
    let add_box = exports
        .iter()
        .find(|e| e.item == "Aurora::add_box")
        .expect("addBox is exported");
    assert!(
        add_box.text.contains("height: f64") && add_box.text.contains("-> Option<f64>"),
        "the nine-line `add_box` signature was not joined: {}",
        add_box.text
    );

    // The other two boundary modules hold no exports at all. This is why
    // scanning all of `BOUNDARY_MODULES` is free rather than noisy: they are
    // full of legitimate GPU-side f32 and produce nothing.
    for module in ["renderer.rs", "scene.rs"] {
        let exports = exported_signatures(&boundary_source(module));
        assert!(
            exports.is_empty(),
            "{module} unexpectedly holds exported signatures: {exports:?}. That \
             is not a failure of the invariant -- it means this test's premise \
             changed, so check the new exports by hand and update it."
        );
    }
}

#[test]
fn the_gate_would_have_caught_the_breach_it_exists_for() {
    // The strongest fixture available: the *real* file, with the real historical
    // breach put back. A synthetic source proves the scanner can parse what this
    // test wrote; only this proves it can parse `wasm_api.rs`.
    //
    // `addExtrusion` took `&[f32]` from `0.7` (2026-08-05) to `0.7c`
    // (2026-08-07) with every gate green. If this file had existed then, the
    // assertion below is what would have failed.
    let source = boundary_source("wasm_api.rs");
    assert_eq!(
        source.matches("&[f64]").count(),
        1,
        "expected exactly one `&[f64]` in wasm_api.rs (addExtrusion's \
         footprint) to reintroduce the breach into. The export surface changed \
         shape -- re-point this test at whatever now carries a slice, or at any \
         single f64 parameter; do not delete it."
    );

    let breached = source.replace("&[f64]", "&[f32]");
    let findings: Vec<Export> = exported_signatures(&breached)
        .into_iter()
        .filter(|export| names_f32(&export.text))
        .collect();

    assert_eq!(
        findings.len(),
        1,
        "reintroducing `&[f32]` into the real wasm_api.rs produced {} \
         finding(s), not 1 -- the scanner cannot see the breach it was written \
         for: {findings:?}",
        findings.len()
    );
    assert_eq!(findings[0].item, "Aurora::add_extrusion");

    // ...and the unmodified file is clean, so the difference is the `f32` and
    // not something the substitution broke.
    assert!(exported_signatures(&source)
        .iter()
        .all(|export| !names_f32(&export.text)));
}

#[test]
fn an_f32_in_an_exported_signature_is_a_finding() {
    // One fixture per direction an f32 can enter the boundary. Each is a whole
    // synthetic source, so the scanner is exercised end to end.
    let cases: [(&str, &str); 6] = [
        (
            "a bare f32 parameter",
            "#[wasm_bindgen]\n\
             impl Aurora {\n    \
                 pub fn set_scale(&self, scale: f32) {}\n\
             }\n",
        ),
        (
            // Verbatim the signature that stood from 0.7 to 0.7c.
            "an &[f32] slice parameter",
            "#[wasm_bindgen]\n\
             impl Aurora {\n    \
                 #[wasm_bindgen(js_name = addExtrusion)]\n    \
                 pub fn add_extrusion(&self, footprint: &[f32], base_z: f64) -> Option<usize> {}\n\
             }\n",
        ),
        (
            "an f32 return type",
            "#[wasm_bindgen]\npub fn aspect() -> f32 {}\n",
        ),
        (
            "an f32 inside a generic",
            "#[wasm_bindgen]\npub fn footprint() -> Vec<f32> {}\n",
        ),
        (
            "a pub field of an exported struct",
            "#[wasm_bindgen]\npub struct Handle {\n    pub scale: f32,\n}\n",
        ),
        (
            // The wrapped case: every line but the first is what a per-line
            // check would have to notice, and would not.
            "an f32 on a continuation line of a wrapped signature",
            "#[wasm_bindgen]\n\
             impl Aurora {\n    \
                 pub fn add_box(\n        \
                     &self,\n        \
                     x: f64,\n        \
                     scale: f32,\n    \
                 ) -> Option<usize> {}\n\
             }\n",
        ),
    ];

    for (what, source) in cases {
        let exports = exported_signatures(source);
        assert_eq!(
            exports.len(),
            1,
            "{what}: expected exactly one export, got {exports:?}"
        );
        assert!(
            names_f32(&exports[0].text),
            "{what}: not detected -- `{}`",
            exports[0].text
        );
    }
}

#[test]
fn gpu_side_f32_is_not_a_finding() {
    // Every shape of legitimate f32 in `wasm_api.rs` today, plus the two that
    // would be over-approximation: a private method of an exported `impl`, and
    // a method of an `impl` with no marker.
    let source = "\
#[wasm_bindgen]\n\
impl Aurora {\n    \
    pub fn zoom(&self, amount: f64) {}\n    \
    fn add_solid(&self, color: [f32; 4]) -> Option<usize> {}\n    \
    pub(crate) fn debug_scale(&self, scale: f32) {}\n\
}\n\
\n\
const DEFAULT_COLOR: [f32; 4] = [0.72, 0.73, 0.76, 1.0];\n\
\n\
struct DocumentSolid {\n    \
    color: [f32; 4],\n\
}\n\
\n\
impl App {\n    \
    pub fn aspect(&self) -> f32 {}\n\
}\n";

    let exports = exported_signatures(source);
    let items: Vec<&str> = exports.iter().map(|e| e.item.as_str()).collect();

    assert_eq!(
        items,
        vec!["Aurora::zoom"],
        "over-approximated: {exports:?}"
    );
    assert!(!names_f32(&exports[0].text));
}

#[test]
fn a_comment_cannot_invent_an_export_and_a_literal_cannot_end_a_block() {
    // A doc comment showing the very violation this file exists to catch must
    // not itself be a finding -- `wasm_api.rs`'s header discusses `f32` at
    // length, and this file's does too.
    let commented = "\
// #[wasm_bindgen]\n\
// pub fn ghost(x: f32) {}\n\
/// `#[wasm_bindgen] pub fn ghost(x: f32)` is what D30 removed.\n\
/* #[wasm_bindgen]\n   pub fn also_ghost(x: f32) {} */\n";
    assert!(
        exported_signatures(commented).is_empty(),
        "a commented-out export was scanned as real"
    );

    // An unbalanced brace inside a literal must not close the `impl` early --
    // if it did, every method after it would be dropped and the gate would go
    // quietly vacuous rather than red.
    let braced = "\
#[wasm_bindgen]\n\
impl Aurora {\n    \
    pub fn log(&self) {\n        \
        let _ = \"} not a close\";\n        \
        let _ = '{';\n    \
    }\n    \
    pub fn scale(&self, s: f32) {}\n\
}\n";
    let exports = exported_signatures(braced);
    let items: Vec<&str> = exports.iter().map(|e| e.item.as_str()).collect();
    assert_eq!(items, vec!["Aurora::log", "Aurora::scale"]);
    assert!(names_f32(&exports[1].text));
}

#[test]
fn f32_is_matched_as_a_whole_token() {
    for hit in [
        "pub fn f(x: f32)",
        "pub fn f() -> f32",
        "pub fn f(x: &[f32])",
        "pub fn f(x: [f32; 4])",
        "pub fn f(x: Option<f32>)",
        "pub scale: f32",
    ] {
        assert!(names_f32(hit), "not matched: {hit}");
    }

    for miss in [
        "pub fn f(x: f64)",
        "pub fn f(x: Float32Array)", // no `f32` substring at all
        "pub fn f(x: f32x4)",        // a SIMD vector is not an f32
        "pub fn f(x: my_f32)",       // nor is an identifier ending in one
        "pub fn addExtrusionF32()",  // and case matters
    ] {
        assert!(!names_f32(miss), "false positive: {miss}");
    }
}
