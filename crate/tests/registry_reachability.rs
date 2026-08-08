//! Every `impl Tool` must be reachable from the command registry (`TOOL-50`,
//! promoted from `IDEA-150`).
//!
//! A tool becomes typeable in exactly one place: `command_registry` in
//! `crate/src/wasm_api.rs`, which calls `runner.register::<X>` once per tool.
//! A tool that is built but never named there compiles, passes `cargo test`,
//! passes `clippy -D warnings`, passes `cargo fmt --check`, passes the wasm32
//! check, and does not exist for the user — typing its name is an unknown
//! command.
//!
//! **That is measured, not hypothesised.** `3.3` built `BoxTool` and
//! `ExtrudeCrv`, and `3.3` did not own `wasm_api.rs`; the two sat unreachable
//! from the browser for a day, over a fully green board, until `3.7` and
//! `TOOL-33` registered them. The seam is structural rather than an oversight
//! anyone can be careful about: a tool is *built* by a row that owns
//! `command/tools/` and *registered* by a row that owns `wasm_api.rs`, and no
//! row owns both. `wasm_api.rs`'s own note above `command_registry` says so —
//! "a seventh tool arrives the same way — built there, registered here by its
//! own row". This file is the guard for the seventh.
//!
//! # Why no other gate can see it
//!
//! `command_registry` is inside a `#[cfg(target_arch = "wasm32")]` module:
//!
//! - `cargo test` does not compile it at all, so no unit test can call it.
//! - `cargo check --target wasm32-unknown-unknown` type-checks it, and an
//!   incomplete list is perfectly well-typed — a missing registration is a
//!   *missing statement*, which no compiler has an opinion about.
//! - D40 bars a `#[cfg(test)]` module beside it, and rightly: `cargo check`
//!   does not build `#[cfg(test)]` on any target, so a test written there would
//!   not merely be slow to run, it would not exist (D39, measured).
//!
//! So the pairing has to be made from the **outside**, on the source text, from
//! the host. That is `TOOL-18`'s shape exactly: `crate/tests/shaders.rs`
//! discovers `.wgsl` files by reading their directory and requires each one to
//! be reached by an `include_str!` in `renderer.rs`, because `mod renderer` is
//! private and gated and cannot be linked from a test either. Here the
//! directory is `crate/src/command/tools`, the declaration is `impl Tool for
//! X`, and the reference is `register::<X>`.
//!
//! Discovery is a **directory read**, not a list, so a new tool file is covered
//! the moment it exists — `TOOL-18`'s property, and the only version of this
//! check worth having. A hand-maintained list of tools would have to be updated
//! by the same agent who forgot the registration.
//!
//! # What this does not do
//!
//! - **No Rust parsing.** A token scan over source text is the established
//!   pattern here (`crate/tests/purity.rs`, `crate/tests/shaders.rs`) and is
//!   sufficient: `syn` would be a parser standing in for a grep, and it is not
//!   a dependency this repo has.
//! - **Nothing is compiled, linked or executed.** `wasm_api.rs` and
//!   `command/tools/*.rs` are read as text and never written.
//! - **Registration *order* is not asserted.** The registry issues ids on
//!   insertion and matches names on lookup, so the order in
//!   `command_registry` is the reader's concern, not correctness'.
//! - **The registry's *behaviour* is not tested here.** That a registered name
//!   parses, dispatches and commits is `crate/src/command/`'s own unit tests.
//!   This file asserts one thing: that the two lists agree.
//!
//! # Where the scan is deliberately conservative, and which way it fails
//!
//! Every judgement below is resolved toward a **loud** failure rather than a
//! quiet pass, because a quiet pass is the exact defect this file exists for.
//!
//! | Case | Read as | If the reading is wrong |
//! | --- | --- | --- |
//! | `impl Tool for X` in a `#[cfg(test)]` region | a fixture, skipped | a real tool goes unchecked — so the exclusion is measured against `runner.rs` below, not trusted |
//! | `register::<X>` on a comment line | prose, skipped | the tool reports *unregistered*: red, not green |
//! | an `impl` this scanner cannot read | not a tool | caught by `no_tool_is_implemented_outside_the_scan`, which counts the raw occurrences |
//!
//! The `#[cfg(test)]` exclusion is not optional: `command/tools/runner.rs`
//! declares three tools inside its test module (`Instant`, `Marker`,
//! `EndlessMint`) that stand in for real ones and must never be registered.
//! Without the exclusion this gate would demand six impossible registrations on
//! arrival; with it unmeasured, it could silently excuse a real tool. Both
//! directions have tests.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The directory every tool lives in. Read, never written.
const TOOLS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/command/tools");

/// The one file that says which tools are *reachable*. Read as text:
/// `mod wasm_api` is `#[cfg(target_arch = "wasm32")]`, so `command_registry`
/// cannot be linked, called or reflected over from the host.
const WASM_API_SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/wasm_api.rs");

/// Root of the tree, for the completeness check.
const SRC_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// The turbofish `command_registry` registers a tool with.
const REGISTER_CALL: &str = "register::<";

/// The tools that exist today, as an anti-vacuity floor.
///
/// **A subset assertion, deliberately, not an equality one.** A seventh tool
/// must not make this file fail while it is correctly registered — a gate that
/// cries wolf at the agent adding a tool is a gate that agent deletes. What
/// this catches is the other thing: a scanner that quietly stops matching
/// reports zero implementors and zero findings, which is indistinguishable
/// from a clean tree unless something is known to be in it.
const KNOWN_TOOLS: [&str; 6] = [
    "BoxTool",
    "Circle",
    "ExtrudeCrv",
    "Line",
    "Polyline",
    "Rectangle",
];

// ---------------------------------------------------------------------------
// Reading the sources
// ---------------------------------------------------------------------------

/// Every `*.rs` under [`TOOLS_DIR`], as `(file name, source)`, sorted so
/// failures report in a stable order.
fn tool_sources() -> Vec<(String, String)> {
    let dir = PathBuf::from(TOOLS_DIR);
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| e.expect("cannot read a directory entry").path());

    let mut sources: Vec<(String, String)> = entries
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .map(|p| {
            let source =
                std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {p:?}: {e}"));
            let name = p
                .file_name()
                .expect("a file path has a file name")
                .to_string_lossy()
                .into_owned();
            (name, source)
        })
        .collect();
    sources.sort();

    // Anti-vacuity. Every check below iterates this list, so a moved directory
    // would turn the whole gate into a silent no-op -- which is the way
    // `TOOL-2` first shipped.
    assert!(
        !sources.is_empty(),
        "no .rs files found under {} -- this gate would pass vacuously",
        dir.display()
    );
    sources
}

/// The text of `wasm_api.rs`.
fn wasm_api_source() -> String {
    std::fs::read_to_string(WASM_API_SRC)
        .unwrap_or_else(|e| panic!("cannot read {WASM_API_SRC}: {e}"))
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

// ---------------------------------------------------------------------------
// The two token scans
// ---------------------------------------------------------------------------

/// Which lines of `source` sit inside a `#[cfg(test)]` item.
///
/// The region runs from the attribute to the first line that is a lone `}` at
/// the attribute's own indentation. That is a formatter-shaped rule rather
/// than a brace count, and it is sound here for one reason: `cargo fmt --check`
/// is a leg of `scripts/task.sh done`, so a `#[cfg(test)] mod tests {` in this
/// tree always closes with a `}` in the attribute's column. A brace count would
/// need a string-literal lexer to avoid being desynchronised by a `'{'`, which
/// is `purity.rs`'s `strip` -- a hundred lines of comment lexer this file would
/// then own a second copy of.
///
/// **It fails toward red.** If the region is not recognised, or ends early, the
/// fixture tools inside it are counted as real and demand registrations that
/// cannot exist. Nothing is silently excused: the one way to *lose* a real tool
/// is a `#[cfg(test)]` that swallows more than its own item, and
/// `no_tool_is_implemented_outside_the_scan` counts what was skipped.
fn test_region_lines(source: &str) -> Vec<bool> {
    let lines: Vec<&str> = source.lines().collect();
    let mut inside = vec![false; lines.len()];
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        if !trimmed.starts_with("#[cfg(test)]") {
            index += 1;
            continue;
        }

        let indent = line.len() - trimmed.len();
        let end = lines
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, later)| {
                let later_trimmed = later.trim_start();
                later_trimmed == "}" && later.len() - later_trimmed.len() == indent
            })
            .map_or(lines.len(), |(at, _)| at + 1);

        for flag in inside.iter_mut().take(end).skip(index) {
            *flag = true;
        }
        index = end;
    }

    inside
}

/// Skip a balanced `<...>` at the head of `rest`, if there is one.
fn skip_generics(rest: &str) -> &str {
    if !rest.starts_with('<') {
        return rest;
    }
    let mut depth = 0usize;
    for (at, ch) in rest.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[at + 1..];
                }
            }
            _ => {}
        }
    }
    rest
}

/// Split a leading path (`Tool`, `super::Tool`, `fmt::Display`) off `rest`.
fn take_path(rest: &str) -> (&str, &str) {
    let bytes = rest.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if is_ident_char(bytes[at] as char) {
            at += 1;
        } else if rest[at..].starts_with("::") {
            at += 2;
        } else {
            break;
        }
    }
    rest.split_at(at)
}

/// The last segment of a path: `Tool` from `super::Tool`, `Line` from
/// `tools::line::Line`.
fn last_segment(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// The type implementing `Tool` on this line, or `None` if the line is not
/// such a declaration.
///
/// Reads `impl Tool for X`, `impl<'a> Tool for X<'a>` and a path-qualified
/// trait (`impl super::Tool for X`) -- the last because a scan that missed one
/// would report a real tool as absent, which is the silent direction. It does
/// not read `impl ToolRunner`, `impl fmt::Display for ToolError`, or the word
/// `impl` inside prose: a doc comment line starts with `///`, so the leading
/// `impl` test excludes it by construction.
fn implemented_tool(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("impl")?;
    if rest.starts_with(is_ident_char) {
        return None; // `implements_something()`, not an item.
    }

    let rest = skip_generics(rest.trim_start()).trim_start();
    let (trait_path, rest) = take_path(rest);
    if last_segment(trait_path) != "Tool" {
        return None;
    }

    let rest = rest.trim_start();
    let rest = skip_generics(rest).trim_start();
    let rest = rest.strip_prefix("for")?;
    if rest.starts_with(is_ident_char) {
        return None; // `format`, `foreign`, ...
    }

    let name = rest.trim_start();
    let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
    (end > 0).then(|| &name[..end])
}

/// Every type that implements `Tool` in `source`, mapped to the file it was
/// found in, skipping declarations inside a `#[cfg(test)]` region.
fn implemented_tools_in(file: &str, source: &str) -> BTreeMap<String, String> {
    let in_test = test_region_lines(source);
    source
        .lines()
        .enumerate()
        .filter(|(index, _)| !in_test[*index])
        .filter_map(|(_, line)| implemented_tool(line))
        .map(|name| (name.to_owned(), file.to_owned()))
        .collect()
}

/// [`implemented_tools_in`] over every source, as `type -> file`.
fn implemented_tools(sources: &[(&str, &str)]) -> BTreeMap<String, String> {
    sources
        .iter()
        .flat_map(|(file, source)| implemented_tools_in(file, source))
        .collect()
}

/// Every type named in a `register::<X>` turbofish in `source`.
///
/// Lines that look like prose are skipped: `runner.rs` demonstrates
/// `runner.register::<Line>(&mut registry)` in a doc comment, and while that
/// file is not scanned for registrations today, a `command_registry` whose
/// documentation names a tool it does not register is exactly the shape this
/// gate must not be fooled by. Skipping fails **safe** -- a registration missed
/// by this scan reports its tool as unregistered, which is red.
fn registered_tools(source: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();

    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
            continue;
        }

        let mut rest = trimmed;
        while let Some(at) = rest.find(REGISTER_CALL) {
            // Advance first and unconditionally, or a `continue` below would
            // not terminate the loop.
            rest = &rest[at + REGISTER_CALL.len()..];
            let Some(close) = rest.find('>') else { break };
            let argument = rest[..close].trim();
            rest = &rest[close + 1..];

            let segment = last_segment(argument);
            if !segment.is_empty() && segment.chars().all(is_ident_char) {
                names.insert(segment.to_owned());
            }
        }
    }

    names
}

// ---------------------------------------------------------------------------
// The pairing
// ---------------------------------------------------------------------------

/// Which tools the registry can reach, and which it cannot.
///
/// The two failure directions are separate fields for the reason `TOOL-18`
/// gave: an unreachable tool and a dangling registration are different defects
/// with different fixes, and collapsing them into one boolean would re-create
/// the blind spot one level up. Every field is sorted, so a failure reports in
/// a stable order.
#[derive(Debug, PartialEq, Eq)]
struct Reachability {
    /// Implemented *and* registered — typeable by the user.
    paired: Vec<String>,
    /// Implemented, registered nowhere: a tool that exists in the crate and not
    /// in the product. This is the defect the row was filed for.
    unregistered: Vec<String>,
    /// Registered, implemented nowhere. A compile error in the real tree — but
    /// only because `register::<X>` names a type, so asserting one direction
    /// alone would leave this resting on an accident, and a rename that touches
    /// only the registry would report as a plain unregistered tool with no hint
    /// of where its other half went.
    unimplemented: Vec<String>,
}

/// Compare the tools that exist against the tools `command_registry` reaches.
///
/// Pure in both arguments — `sources` is `(file name, text)` for the tools
/// directory, `wasm_api` the text of `wasm_api.rs` — so both failure directions
/// are provoked below with synthetic input. All six real tools are registered
/// today, so a check written only against the real tree would pass on arrival
/// and pass just as well if it compared nothing at all. That is exactly how
/// `TOOL-2` first shipped.
fn pair_tools(sources: &[(&str, &str)], wasm_api: &str) -> Reachability {
    let implemented = implemented_tools(sources);
    let declared: BTreeSet<&str> = implemented.keys().map(String::as_str).collect();
    let owned = registered_tools(wasm_api);
    let registered: BTreeSet<&str> = owned.iter().map(String::as_str).collect();

    let collect = |set: BTreeSet<&str>| set.into_iter().map(str::to_owned).collect();
    Reachability {
        paired: collect(&declared & &registered),
        unregistered: collect(&declared - &registered),
        unimplemented: collect(&registered - &declared),
    }
}

/// `(file name, source)` pairs borrowed for [`pair_tools`].
fn borrow(sources: &[(String, String)]) -> Vec<(&str, &str)> {
    sources
        .iter()
        .map(|(file, source)| (file.as_str(), source.as_str()))
        .collect()
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn every_tool_is_reachable_from_the_command_registry() {
    let sources = tool_sources();
    let borrowed = borrow(&sources);
    let wasm_api = wasm_api_source();
    let pairing = pair_tools(&borrowed, &wasm_api);
    let where_declared = implemented_tools(&borrowed);

    assert!(
        pairing.unregistered.is_empty(),
        "{} tool(s) implement `Tool` and are registered nowhere:\n\n{}\n\n\
         `command_registry` in crate/src/wasm_api.rs is the only place a tool \
         becomes typeable, and it is wasm32-gated: nothing else in this repo \
         can notice the omission. A tool missing from that list compiles, \
         passes every leg of `task.sh done`, and does not exist for the user. \
         Add `runner.register::<X>(&mut registry)` there -- and note that \
         registering is a separate row from building, because no row owns both \
         files.",
        pairing.unregistered.len(),
        pairing
            .unregistered
            .iter()
            .map(|name| {
                let file = where_declared.get(name).map_or("?", |file| file.as_str());
                format!("  {name} (declared in command/tools/{file})")
            })
            .collect::<Vec<_>>()
            .join("\n")
    );

    assert!(
        pairing.unimplemented.is_empty(),
        "crate/src/wasm_api.rs registers {:?}, which implement `Tool` nowhere \
         under {TOOLS_DIR}. Either the type was renamed on one side only, or \
         the tool was deleted and its registration left behind.",
        pairing.unimplemented
    );

    // Anti-vacuity, in both of the two ways this check can go quiet: a scanner
    // that matches nothing reports no findings, and so does a tree with no
    // tools in it.
    assert_eq!(
        pairing.paired.len(),
        where_declared.len(),
        "every implemented tool should be paired"
    );
    for known in KNOWN_TOOLS {
        assert!(
            pairing.paired.contains(&known.to_owned()),
            "`{known}` is a tool this gate is known to cover, and it was not \
             paired -- found {:?}. If the tool was genuinely renamed or \
             removed, update `KNOWN_TOOLS`; otherwise one of the two scans has \
             stopped matching and this gate is now vacuous.",
            pairing.paired
        );
    }
}

#[test]
fn no_tool_is_implemented_outside_the_scan() {
    // The gate above reads one directory and skips `#[cfg(test)]` regions.
    // Both are assumptions about where tools live, and both are checked here
    // rather than assumed -- an `impl Tool` this file never looks at is the one
    // way the whole check can be complete-looking and incomplete.
    let mut outside = Vec::new();
    let tools_dir = PathBuf::from(TOOLS_DIR);

    for path in rust_sources(Path::new(SRC_DIR)) {
        if path.parent() == Some(tools_dir.as_path()) {
            continue;
        }
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        for line in source.lines() {
            if let Some(name) = implemented_tool(line) {
                outside.push(format!("  {} declares `{name}`", path.display()));
            }
        }
    }

    assert!(
        outside.is_empty(),
        "`impl Tool` outside {TOOLS_DIR}:\n\n{}\n\n\
         The reachability gate reads that one directory, so a tool declared \
         anywhere else is never compared against the registry. Move it under \
         command/tools/, or widen the scan.",
        outside.join("\n")
    );

    // The other assumption: what the `#[cfg(test)]` exclusion removed. Today
    // that is `runner.rs`'s three fixtures and nothing else. Counting rather
    // than naming them keeps this from breaking every time a fixture is
    // renamed, while still failing if the exclusion ever grows teeth it should
    // not have.
    let sources = tool_sources();
    for (file, source) in &sources {
        let kept: BTreeSet<String> = implemented_tools_in(file, source).into_keys().collect();
        let all: BTreeSet<String> = source
            .lines()
            .filter_map(implemented_tool)
            .map(str::to_owned)
            .collect();
        let skipped: Vec<&String> = all.difference(&kept).collect();

        let expected = if file == "runner.rs" { 3 } else { 0 };
        assert_eq!(
            skipped.len(),
            expected,
            "command/tools/{file}: the `#[cfg(test)]` exclusion skipped \
             {skipped:?}, expected {expected} skipped declaration(s). A test \
             fixture must be skipped; a real tool must not. If a fixture was \
             added or removed on purpose, update the count -- do not widen the \
             rule."
        );
    }
}

#[test]
fn the_scan_reads_every_file_in_the_tools_directory() {
    let sources = tool_sources();
    let names: Vec<&str> = sources.iter().map(|(name, _)| name.as_str()).collect();

    for expected in ["mod.rs", "runner.rs", "line.rs", "boxes.rs"] {
        assert!(
            names.contains(&expected),
            "`{expected}` is not in the scanned set: {names:?}"
        );
    }
    assert!(
        names.len() >= 6,
        "found only {} file(s) under {TOOLS_DIR} -- the directory read is not \
         seeing the tools it exists to discover",
        names.len()
    );
}

/// Every `*.rs` under `root`, recursively.
fn rust_sources(root: &Path) -> Vec<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    let mut files = Vec::new();

    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries {
            let path = entry.expect("cannot read a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }

    files.sort();
    files
}

// ---------------------------------------------------------------------------
// Tests of the gate itself
//
// Every tool is registered today, so a check written only against the tree
// would pass on arrival and pass just as well if it compared nothing at all --
// which is how `TOOL-2` first shipped, and why `TOOL-18` and `TOOL-23` both
// wrote their failing fixtures. One per direction, then one against the real
// sources so the fixtures cannot be the only thing keeping this green.
// ---------------------------------------------------------------------------

#[test]
fn the_pairing_distinguishes_an_unregistered_tool_from_a_registration_with_no_tool() {
    // Both tools reached, nothing left over: the shape the real tree must have.
    let clean = pair_tools(
        &[
            ("line.rs", "impl Tool for Line {"),
            ("boxes.rs", "impl Tool for BoxTool {"),
        ],
        "runner.register::<Line>(&mut registry),\n\
         runner.register::<BoxTool>(&mut registry),",
    );
    assert_eq!(clean.paired, ["BoxTool", "Line"]);
    assert!(clean.unregistered.is_empty());
    assert!(clean.unimplemented.is_empty());

    // Direction one: a tool nothing registers. This is `IDEA-150`'s defect, and
    // it is what `BoxTool` and `ExtrudeCrv` looked like for a day -- against
    // every gate in this repo it was indistinguishable from `clean`.
    let unreachable = pair_tools(
        &[
            ("line.rs", "impl Tool for Line {"),
            ("boxes.rs", "impl Tool for BoxTool {"),
        ],
        "runner.register::<Line>(&mut registry),",
    );
    assert_eq!(unreachable.paired, ["Line"]);
    assert_eq!(unreachable.unregistered, ["BoxTool"]);
    assert!(unreachable.unimplemented.is_empty());

    // Direction two: a registration with no tool behind it.
    let dangling = pair_tools(
        &[("line.rs", "impl Tool for Line {")],
        "runner.register::<Line>(&mut registry),\n\
         runner.register::<Ghost>(&mut registry),",
    );
    assert_eq!(dangling.paired, ["Line"]);
    assert!(dangling.unregistered.is_empty());
    assert_eq!(dangling.unimplemented, ["Ghost"]);

    // A rename touching one side only is both failures at once, and must not
    // cancel out into a clean report.
    let renamed = pair_tools(
        &[("arc.rs", "impl Tool for Arc {")],
        "runner.register::<Curve>(&mut registry),",
    );
    assert!(renamed.paired.is_empty());
    assert_eq!(renamed.unregistered, ["Arc"]);
    assert_eq!(renamed.unimplemented, ["Curve"]);
}

#[test]
fn the_impl_scan_reads_declarations_and_not_prose() {
    // The form every tool in the tree uses, plus the two this scan accepts so
    // that a rewrite does not silently drop a tool.
    assert_eq!(implemented_tool("impl Tool for Line {"), Some("Line"));
    assert_eq!(
        implemented_tool("    impl Tool for Instant {"),
        Some("Instant")
    );
    assert_eq!(
        implemented_tool("impl<'a> Tool for Sketch<'a> {"),
        Some("Sketch")
    );
    assert_eq!(implemented_tool("impl super::Tool for Arc {"), Some("Arc"));

    // Other impls in the same files are not tool declarations.
    for line in [
        "impl ToolRunner {",
        "impl fmt::Display for ToolError {}",
        "impl From<CurveError> for ToolError {",
        "impl std::error::Error for ToolError {}",
        "impl Default for Line {",
    ] {
        assert_eq!(implemented_tool(line), None, "misread as a tool: {line:?}");
    }

    // Prose. A declaration is recognised where it *begins* a line, so every
    // comment form falls out by construction -- which matters, because
    // `mod.rs` and `runner.rs` both discuss the trait at length.
    for line in [
        "/// impl Tool for Ghost is how a tool is declared.",
        "//! Every impl Tool for X must be registered.",
        "// impl Tool for Ghost {",
        " * impl Tool for Ghost {",
        "let implements_tool = true;",
    ] {
        assert_eq!(
            implemented_tool(line),
            None,
            "prose read as a tool: {line:?}"
        );
    }
}

#[test]
fn the_register_scan_reads_turbofish_calls_and_not_prose() {
    let found = registered_tools(
        "    for registration in [\n\
         \x20       runner.register::<Line>(&mut registry),\n\
         \x20       runner.register::<BoxTool>(&mut registry),\n\
         \x20       runner.register::<crate::command::tools::Circle>(&mut registry),\n\
         \x20   ] {",
    );
    let found: Vec<&str> = found.iter().map(String::as_str).collect();
    assert_eq!(found, ["BoxTool", "Circle", "Line"]);

    // Two on one line is two registrations, not one.
    let found = registered_tools("register::<A>(&mut r); register::<B>(&mut r);");
    assert_eq!(found.len(), 2, "{found:?}");

    // Prose is not a registration. A doc comment that names a tool the function
    // does not register would otherwise report that tool as reachable -- the
    // one direction of this scan that fails green.
    assert!(registered_tools("/// runner.register::<Ghost>(&mut registry)").is_empty());
    assert!(registered_tools("//! register::<Ghost>").is_empty());
    assert!(registered_tools(" * register::<Ghost>").is_empty());
    assert!(registered_tools("insert(CommandSpec::new(ZOOM_EXTENTS))").is_empty());
}

#[test]
fn a_tool_declared_in_a_cfg_test_module_is_a_fixture_and_not_a_tool() {
    // `runner.rs`'s shape: a real tool at the top level, fixtures inside the
    // test module. Only the first may be required of the registry.
    let source = "\
impl Tool for Real {
    fn spec() -> CommandSpec {
        CommandSpec::new(\"Real\")
    }
}

#[cfg(test)]
mod tests {
    struct Instant;

    impl Tool for Instant {
        fn spec() -> CommandSpec {
            CommandSpec::new(\"Instant\")
        }
    }
}
";
    let kept: Vec<String> = implemented_tools_in("runner.rs", source)
        .into_keys()
        .collect();
    assert_eq!(kept, ["Real"]);

    // ...and the fixture is genuinely there to be excluded, so the assertion
    // above is about the exclusion and not about an empty file.
    let all: Vec<&str> = source.lines().filter_map(implemented_tool).collect();
    assert_eq!(all, ["Real", "Instant"]);

    // The region ends with its own item. A tool declared *after* the test
    // module is a real tool, and swallowing it would be the silent direction.
    let after = format!("{source}\nimpl Tool for Later {{\n");
    let kept: Vec<String> = implemented_tools_in("runner.rs", &after)
        .into_keys()
        .collect();
    assert_eq!(kept, ["Later", "Real"]);

    // A nested `#[cfg(test)]` region closes at its own indentation, not at the
    // first `}` it meets.
    let nested = "\
mod inner {
    #[cfg(test)]
    mod tests {
        impl Tool for Fixture {
        }
    }

    impl Tool for Nested {
    }
}
";
    let kept: Vec<String> = implemented_tools_in("inner.rs", nested)
        .into_keys()
        .collect();
    assert_eq!(kept, ["Nested"]);
}

#[test]
fn the_gate_bites_on_the_real_sources_and_not_only_on_fixtures() {
    // A synthetic fixture proves the comparison works; it does not prove the
    // gate is pointed at the tree. This mutates the real sources in memory --
    // one registration deleted, one implementation renamed -- and requires each
    // to be reported. Neither mutation is written to disk.
    let sources = tool_sources();
    let borrowed = borrow(&sources);
    let wasm_api = wasm_api_source();

    // Delete `Circle`'s registration: exactly the state `BoxTool` and
    // `ExtrudeCrv` were in for a day.
    let dropped = wasm_api.replace("runner.register::<Circle>(&mut registry),", "");
    assert_ne!(
        dropped, wasm_api,
        "the substitution matched nothing -- wasm_api.rs no longer registers \
         Circle the way this test expects, so the mutation measured nothing"
    );
    let pairing = pair_tools(&borrowed, &dropped);
    assert_eq!(pairing.unregistered, ["Circle"]);
    assert!(pairing.unimplemented.is_empty());

    // Rename the implementation instead: the registry keeps a name nothing
    // implements, and the tool it should have named is gone.
    let (file, line_source) = sources
        .iter()
        .find(|(file, _)| file == "line.rs")
        .expect("line.rs is one of the tool files");
    let renamed = line_source.replace("impl Tool for Line {", "impl Tool for Ray {");
    assert_ne!(
        &renamed, line_source,
        "the substitution matched nothing -- line.rs no longer declares \
         `impl Tool for Line`, so the mutation measured nothing"
    );
    let mutated: Vec<(&str, &str)> = borrowed
        .iter()
        .map(|(name, source)| {
            if name == file {
                (*name, renamed.as_str())
            } else {
                (*name, *source)
            }
        })
        .collect();
    let pairing = pair_tools(&mutated, &wasm_api);
    assert_eq!(pairing.unregistered, ["Ray"]);
    assert_eq!(pairing.unimplemented, ["Line"]);
}
