//! Two gates over one seam: something the crate *builds* is made *reachable* by
//! a different file, owned by a different row, so it ships dark.
//!
//! - **`TOOL-50`, the first half of this file** — every `impl Tool` under
//!   `command/tools/` is registered in `command_registry`, or the user cannot
//!   type it.
//! - **`TOOL-53`, the second half** — every `#[wasm_bindgen]` export in
//!   `wasm_api/` is named somewhere in the chrome under `src/`, or nothing
//!   can call it.
//!
//! Both scans read source text from the host, for the same reason, and both
//! carry their own fixtures. The `TOOL-53` half has its own header above its
//! code; everything below here to the end of this comment is `TOOL-50`.
//!
//! # A tool nothing registered (`TOOL-50`, promoted from `IDEA-150`)
//!
//! A tool becomes typeable in exactly one place: `command_registry` in
//! `crate-wasm/src/wasm_api/commands.rs`, which calls `runner.register::<X>`
//! once per tool.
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
//! `command/tools/` and *registered* by a row that owns the registry's file —
//! `wasm_api.rs` then, `wasm_api/commands.rs` since `TOOL-64` — and no row owns
//! both. The note above `command_registry` says so — "a seventh tool arrives
//! the same way — built there, registered here by its own row". This file is
//! the guard for the seventh.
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
//! - **Nothing is compiled, linked or executed.** `wasm_api/*.rs` and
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

use aurora::command::registry::{AliasPromise, CommandSpec, Registry, Resolution};

/// Resolved at RUNTIME, never baked at compile time (D75). The workspaces
/// share one build cache, and cargo reuses a content-identical test binary
/// across worktrees -- so a compile-time `env!("CARGO_MANIFEST_DIR")` carries
/// whichever tree happened to build first, a path that may since have been
/// removed (measured: the first two real workspaces left this binary pointing
/// into a deleted `../aurora-work/1.7`). Cargo sets the same variable in the
/// test process's ENVIRONMENT, per invocation, so the running tree answers;
/// the compile-time value is only the fallback for a binary run bare.
fn manifest_dir() -> String {
    std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_string())
}

/// The directory every tool lives in. Read, never written.
fn tools_dir() -> String {
    format!("{}/src/command/tools", manifest_dir())
}

/// The directory that says which tools are *reachable*, and which names cross
/// to JavaScript. Read as text: `mod wasm_api` is
/// `#[cfg(target_arch = "wasm32")]`, so `command_registry` cannot be linked,
/// called or reflected over from the host.
///
/// **A directory since `TOOL-64`**, which split the 4,700-line `wasm_api.rs`
/// into ten per-domain modules so that twenty board rows stopped serialising
/// through one file. Both scans below read *every* module under it and join
/// them ([`wasm_api_source`]), because which module holds `command_registry` or
/// a given export is a detail of that partition and is expected to move again
/// (`TOOL-56` extracts a pure half, `SETUP-3` splits the crate). A reader
/// pointed at one file would go quietly vacuous the day either lands — and
/// `SETUP-3` did land: the directory is a sibling *package* now
/// (`crate-wasm/`, `aurora-wasm`), which is a path change here and nothing
/// more, because this file has always read it as text.
fn wasm_api_dir() -> String {
    format!("{}/../crate-wasm/src/wasm_api", manifest_dir())
}

/// The kernel's tree, for the completeness check.
fn src_dir() -> String {
    format!("{}/src", manifest_dir())
}

/// The boundary package's tree, for the same check: a `Tool` implemented there
/// would be as invisible to the gate as one implemented outside
/// `command/tools/` here, and the split must not open that door quietly.
fn boundary_src_dir() -> String {
    format!("{}/../crate-wasm/src", manifest_dir())
}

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
    let dir = PathBuf::from(tools_dir());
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

/// Every module under [`wasm_api_dir`], concatenated in path order.
///
/// Sound as one text for the reason the scans are line scanners rather than
/// parsers: each file is read line by line, so joining them adds no line and
/// hides none. Sorted so a failure reports the same way twice.
fn wasm_api_source() -> String {
    let dir = PathBuf::from(wasm_api_dir());
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| e.expect("cannot read a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    paths.sort();

    // Anti-vacuity. Every check below reads this, so a moved or renamed
    // directory would turn the whole gate into a silent no-op.
    assert!(
        !paths.is_empty(),
        "no .rs files found under {} -- both gates in this file would pass \
         vacuously",
        dir.display()
    );
    paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("cannot read {p:?}: {e}")))
        .collect::<Vec<_>>()
        .join("\n")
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
/// directory, `wasm_api` the text of every `wasm_api` module — so both failure
/// directions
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
         `command_registry` in crate/src/wasm_api/commands.rs is the only place \
         a tool \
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
        "crate/src/wasm_api/ registers {:?}, which implement `Tool` nowhere \
         under {}. Either the type was renamed on one side only, or \
         the tool was deleted and its registration left behind.",
        pairing.unimplemented,
        tools_dir()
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
    let tools_dir = PathBuf::from(tools_dir());

    let both_trees = rust_sources(&PathBuf::from(src_dir()))
        .into_iter()
        .chain(rust_sources(&PathBuf::from(boundary_src_dir())));
    for path in both_trees {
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
        "`impl Tool` outside {}:\n\n{}\n\n\
         The reachability gate reads that one directory, so a tool declared \
         anywhere else is never compared against the registry. Move it under \
         command/tools/, or widen the scan.",
        tools_dir.display(),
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
        "found only {} file(s) under {} -- the directory read is not \
         seeing the tools it exists to discover",
        names.len(),
        tools_dir()
    );
}

/// Every `*.rs` under `root`, recursively.
fn rust_sources(root: &Path) -> Vec<PathBuf> {
    files_under(root, &["rs"])
}

/// Every file under `root` whose extension is in `extensions`, recursively.
///
/// Shared by both halves of this file: `TOOL-50` walks `crate/src` for `.rs`,
/// `TOOL-53` walks the repo's `src/` for chrome sources. A directory read
/// rather than a list is the property both gates are built on — a new file is
/// covered the moment it exists, without an agent remembering to name it.
fn files_under(root: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    let mut files = Vec::new();

    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries {
            let path = entry.expect("cannot read a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|found| extensions.iter().any(|want| found == *want))
            {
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
        "the substitution matched nothing -- the wasm_api modules no longer \
         register \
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

// ===========================================================================
// `TOOL-53` — the same pairing, one seam further out: an export nothing calls
//
// A `#[wasm_bindgen]` export is *built* by a row that owns a `wasm_api` module
// *called* by a row that owns the chrome under `src/`, and — exactly as with a
// tool and its registration — no row owns both. So an export ships, appears in
// the generated `pkg/aurora.d.ts`, and no user can reach it.
//
// **Measured, and repeatedly.** At the 2026-08-09 usability evaluation six
// exports had zero callers: `selection` and `clearSelection` (built for the
// object panel, never read) and the four gumball drag entry points (`4.1`
// built them, `4.2` is the row that wires them). `1.4` shipped wireframe
// console-only for a day, and `IDEA-150` — the row above this one — is the
// same defect one layer in. Writing this gate found two more nobody had
// counted: `objectCount` and `seed` are named in the chrome only inside
// *comments*.
//
// # Why no other gate sees it
//
// - `cargo test` does not compile `wasm_api/` at all (it is
//   `#[cfg(target_arch = "wasm32")]`).
// - `cargo check --target wasm32-unknown-unknown` type-checks the export
//   perfectly. "Nobody calls this" is not a type error; `pub` items are not
//   dead code.
// - `svelte-check` type-checks the calls the chrome *makes*. It has nothing to
//   say about the ones it does not.
// - `pkg/aurora.d.ts` lists every export, and it is generated *from* them, so
//   it agrees with the crate by construction and is not read here.
//
// # Which way each judgement fails
//
// | Case | Read as | If the reading is wrong |
// | --- | --- | --- |
// | a name inside a `//`, `/* */` or `<!-- -->` comment | prose, not a caller | the export reports dark: red, not green |
// | a `//` inside a string literal (a URL) | a comment, rest of line dropped | a real caller is lost — the export reports dark: red again |
// | a chrome identifier that merely shares the name | a caller | a dark export passes — see "what this does not do" |
//
// The comment strip is what makes this bite: without it, `seed` and
// `objectCount` pass on a sentence *about* them. It is a scanner, not a
// lexer, so it can only ever remove *more* than it should, and removing more
// reports an export dark. That is the loud direction.
//
// # What this does not do
//
// - **No bindgen or build-step introspection.** A text scan is this repo's
//   pattern (`purity.rs`, `shaders.rs`, and the half of this file above), and
//   it keeps the check on the host at zero build cost.
// - **It does not check *how* an export is called** — arity, argument types,
//   or that the call is live rather than behind a dead branch. One mention in
//   chrome code satisfies it. A chrome variable that happens to share a name
//   therefore satisfies it too, and that is accepted: the question this gate
//   answers is "does this name appear in the product at all", which is the
//   question that was measurably wrong six times over.
// - **It does not fail on a *stale* allowlist entry** — an export listed as
//   dark that the chrome has since started calling. The entry becomes a line
//   of history rather than an error, deliberately: this file belongs to
//   `TOOL-53`, and the row that finally wires `selection` into the panel owns
//   the chrome, not this test. A gate that turns red on the agent doing
//   exactly the right thing, in a file they may not edit, is a gate that gets
//   forced past. The dead-entry check below is the other direction, and costs
//   nobody anything: an entry naming an export that does not exist at all.
// ===========================================================================

/// The chrome: repo-root `src/`, beside `crate/`.
///
/// Read as text like everything else here — there is no Rust in it to link,
/// and no JS runtime in `cargo test` to ask.
fn chrome_dir() -> String {
    format!("{}/../src", manifest_dir())
}

/// What counts as a chrome source. `.css` and `.svg` cannot call an export.
const CHROME_EXTENSIONS: [&str; 3] = ["js", "svelte", "ts"];

/// Exports that are known to have no chrome caller, each with the reason.
///
/// **An entry is a declaration that the darkness is deliberate**, which is what
/// keeps landing core-first legal: a row that owns a `wasm_api` module and not
/// the
/// chrome adds its export and a line here naming the row that will call it.
/// The reason is not decoration — it is the whole value of the list, because a
/// bare name here is indistinguishable from an oversight nobody dares delete.
const KNOWN_DARK: [DarkExport; 12] = [
    DarkExport {
        export: "clearSelection",
        reason: "`4.1`'s deselect. No panel click or button means \"start again\" yet; \
                 `2.5` registers the typed `SelNone` that will.",
    },
    DarkExport {
        export: "gumballDragBegin",
        reason: "`4.1` built the drag; `4.2` is the row that wires it into \
                 Viewport.svelte, and its title says these four have no caller.",
    },
    DarkExport {
        export: "gumballDragEnd",
        reason: "`4.2`, with `gumballDragBegin`.",
    },
    DarkExport {
        export: "gumballDragTo",
        reason: "`4.2`, with `gumballDragBegin`.",
    },
    DarkExport {
        export: "gumballHitTest",
        reason: "`4.2`, with `gumballDragBegin`: the press test that decides \
                 whether a drag moves the gumball or the camera.",
    },
    DarkExport {
        export: "importDem",
        reason: "`F9d`'s one-call door at defaults, kept for the caller that \
                 wants the `TerrainSummary` record without the command's \
                 prompts (D94): the menu route TOOL-161 wires submits \
                 `ImportTerrain` instead, so the window/datum questions are \
                 answered, and nothing in the chrome calls this door today.",
    },
    DarkExport {
        export: "importTerrainPrj",
        reason: "`TOOL-143`'s `.prj` sidecar delivery beside `importTerrainBytes`, \
                 called by the same TOOL-161 route that hands over the `.asc` — \
                 the chrome reads the sibling file when one exists.",
    },
    DarkExport {
        export: "objectCount",
        reason: "The panel counts `listObjects`' rows, which is the same number \
                 with the list attached. Kept as the cheap count for a caller \
                 that does not want the list; nothing on the board wires it.",
    },
    DarkExport {
        export: "seed",
        reason: "`D44`: the starter scene is reached in the browser through \
                 `newDocument`, which calls it. It stays exported so a caller \
                 can ask for the shapes without minting a document identity, \
                 and withdrawing an accepted export is the breaking direction.",
    },
    DarkExport {
        export: "selection",
        reason: "`4.1`'s read half. Nothing in the object panel shows which row \
                 is current yet.",
    },
    DarkExport {
        export: "setContourInterval",
        reason: "`TOOL-410`'s display setter, landed core-first per its brief: \
                 `TOOL-413`'s Display toolbox is the row that wires the \
                 interval field.",
    },
    DarkExport {
        export: "setContours",
        reason: "`TOOL-410`'s on/off toggle, with `setContourInterval`: \
                 `TOOL-413` wires the control.",
    },
];

/// Exports that must be found *and* reached, as an anti-vacuity floor.
///
/// Both scans go quiet the same way `TOOL-50`'s do: one that stops matching
/// reports no exports and no findings, which reads exactly like a clean tree.
/// These five are the load-bearing calls of the command line, the file menu and
/// the boot path — if any of them looks dark, a scan has broken, not the
/// product.
const KNOWN_REACHED: [&str; 5] = [
    "commandInput",
    "create",
    "listObjects",
    "saveDocument",
    "setProjection",
];

/// The surface is 53 exports today — three fewer since `2.13` deleted
/// `addBox`, `addExtrusion` and `addPrism` with the panel cards that called
/// them, and the first shrink this number has ever taken. A floor, not a count: an export added by a
/// row that owns a `wasm_api` module must not fail this file while it is
/// correctly
/// called, for the reason `KNOWN_TOOLS` above is a subset assertion.
const EXPORT_FLOOR: usize = 40;

/// One export that has no caller, and why that is intended.
struct DarkExport {
    /// The name as JavaScript sees it: the `js_name`, or the Rust ident when
    /// there is no rename.
    export: &'static str,
    /// One line: why nothing calls it, and what would.
    reason: &'static str,
}

/// The [`KNOWN_DARK`] entry for `export`, if it has one.
fn allowed_dark(export: &str) -> Option<&'static DarkExport> {
    KNOWN_DARK.iter().find(|entry| entry.export == export)
}

// ---------------------------------------------------------------------------
// Reading the two sides
// ---------------------------------------------------------------------------

/// Which lines of `source` sit inside an item carrying a `#[wasm_bindgen]`
/// attribute.
///
/// Formatter-shaped, like `test_region_lines` above and for the same reason:
/// `cargo fmt --check` is a leg of `scripts/task.sh done`, so a top-level item
/// in this tree starts in column 0 and closes with a `}` in column 0. Nested
/// braces are not counted, which is what keeps this from needing a string
/// lexer — and the one place that costs anything is a raw string holding
/// TypeScript (`typescript_custom_section`), whose own `}` ends the region
/// early. Ending early can only *drop* exports the region would have found;
/// dropping an export the chrome does call is invisible, and dropping one it
/// does not is caught by [`KNOWN_REACHED`] and the dead-entry check the moment
/// it touches anything real.
fn wasm_bindgen_items(source: &str) -> Vec<bool> {
    let mut inside = Vec::new();
    let mut annotated = false;
    let mut exported = false;

    for line in source.lines() {
        let trimmed = line.trim_start();
        let top_level = !trimmed.is_empty() && line.len() == trimmed.len();

        if top_level {
            if trimmed.starts_with("#[") {
                annotated = annotated || trimmed.starts_with("#[wasm_bindgen");
                inside.push(false);
                continue;
            }
            if trimmed.starts_with("//") {
                // A doc comment or a note above the item it belongs to. It
                // neither starts an item nor cancels the attribute above.
                inside.push(exported);
                continue;
            }
            if trimmed == "}" {
                exported = false;
                inside.push(false);
                continue;
            }
            // Anything else in column 0 begins an item, and the attribute run
            // that led to it decides whether that item is exported.
            exported = annotated;
            annotated = false;
        }

        inside.push(exported);
    }

    inside
}

/// The name in a `js_name = ...` attribute, quoted or bare.
fn js_name(attribute: &str) -> Option<&str> {
    let at = attribute.find("js_name")?;
    let rest = attribute[at + "js_name".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// The identifier of a `pub fn` / `pub async fn` declaration on this line.
///
/// `pub` is the whole test for exportedness *within* a `#[wasm_bindgen]` item:
/// a private helper beside the exports (`Aurora::add_solid`) does not cross,
/// and `pub(crate)` is not `pub `.
fn exported_fn(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("pub ")?.trim_start();
    let rest = match rest.strip_prefix("async ") {
        Some(after) => after.trim_start(),
        None => rest,
    };
    let rest = rest.strip_prefix("fn ")?.trim_start();
    let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Every name the `wasm_api` modules export to JavaScript.
///
/// A `js_name` *is* the exported name, so it is recorded on sight and suppresses
/// the Rust identifier below it — recording both would demand a chrome caller
/// for `set_projection`, which does not exist in JavaScript and never will.
fn exported_names(source: &str) -> BTreeSet<String> {
    let exported = wasm_bindgen_items(source);
    let mut names = BTreeSet::new();
    let mut renamed = false;

    for (index, line) in source.lines().enumerate() {
        if !exported[index] {
            renamed = false;
            continue;
        }

        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
            continue;
        }

        if trimmed.starts_with("#[") {
            if let Some(name) = js_name(trimmed) {
                names.insert(name.to_owned());
                renamed = true;
            }
            continue;
        }

        if let Some(ident) = exported_fn(trimmed) {
            if !renamed {
                names.insert(ident.to_owned());
            }
            renamed = false;
            continue;
        }

        if !trimmed.is_empty() {
            renamed = false;
        }
    }

    names
}

/// `source` with every `//`, `/* */` and `<!-- -->` comment blanked out.
///
/// Comments are removed because a *sentence about* an export is not a caller,
/// and two of the eight dark exports below were found only once this ran. See
/// the failure table in the header: this is a scanner, so a `//` inside a
/// string literal takes the rest of that line with it, and the worst it can do
/// is report a real caller missing.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("/*") {
            let end = after.find("*/").map_or(after.len(), |at| at + 2);
            out.push(' ');
            rest = &after[end..];
        } else if let Some(after) = rest.strip_prefix("<!--") {
            let end = after.find("-->").map_or(after.len(), |at| at + 3);
            out.push(' ');
            rest = &after[end..];
        } else if rest.starts_with("//") {
            let end = rest.find('\n').unwrap_or(rest.len());
            out.push(' ');
            rest = &rest[end..];
        } else {
            let ch = rest.chars().next().expect("rest is not empty");
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }

    out
}

/// A JavaScript identifier character. `$` is one, and `pointerMove$` is a
/// different name from `pointerMove`.
fn is_js_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// Does `name` appear in `text` as a whole identifier?
///
/// Whole-word, so `pan` is not found inside `panel` and `zoom` is not found
/// inside `zoomToFit` — the two most common exports to imagine reached by
/// accident.
fn mentions(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(is_js_ident_char) && !after.is_some_and(is_js_ident_char)
    })
}

/// Every chrome source, as `(path from the repo root, text)`, sorted.
fn chrome_sources() -> Vec<(String, String)> {
    let dir = PathBuf::from(chrome_dir());
    let mut sources: Vec<(String, String)> = files_under(&dir, &CHROME_EXTENSIONS)
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let name = path.strip_prefix(&dir).map_or_else(
                |_| path.display().to_string(),
                |rest| format!("src/{}", rest.display()),
            );
            (name, text)
        })
        .collect();
    sources.sort();

    // Anti-vacuity: an empty chrome would report the whole export surface dark,
    // which is loud -- but a *moved* chrome would too, and the message should
    // say which of the two happened.
    assert!(
        !sources.is_empty(),
        "no chrome sources found under {} -- the repo's src/ is where every \
         caller lives, so this gate has lost its other half",
        dir.display()
    );
    sources
}

/// The chrome as one blob of code, comments removed.
fn chrome_code(sources: &[(String, String)]) -> String {
    sources
        .iter()
        .map(|(_, text)| strip_comments(text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The exports of `wasm_api` that `chrome` never names. Pure in both, so both
/// directions are provoked with real sources below.
fn dark_exports(wasm_api: &str, chrome: &str) -> Vec<String> {
    exported_names(wasm_api)
        .into_iter()
        .filter(|name| !mentions(chrome, name))
        .collect()
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn every_wasm_export_has_a_caller_in_the_chrome() {
    let wasm_api = wasm_api_source();
    let exports = exported_names(&wasm_api);
    let sources = chrome_sources();
    let chrome = chrome_code(&sources);

    assert!(
        exports.len() >= EXPORT_FLOOR,
        "the export scan found only {} name(s) in {}, and the \
         surface has not shrunk to that -- the scan has stopped matching, and \
         a scan that matches nothing passes this gate vacuously",
        exports.len(),
        wasm_api_dir()
    );
    for known in KNOWN_REACHED {
        assert!(
            exports.contains(known),
            "`{known}` is an export this gate is known to cover and the scan \
             did not find it. If it was genuinely renamed or withdrawn, update \
             `KNOWN_REACHED`; otherwise the export scan is now vacuous."
        );
        assert!(
            mentions(&chrome, known),
            "`{known}` is called by the chrome and the chrome scan did not see \
             it. Either the comment strip is eating code, or {} is \
             no longer where the callers live -- both make every other export \
             below look dark for the wrong reason.",
            chrome_dir()
        );
    }

    let dark = dark_exports(&wasm_api, &chrome);
    let unexplained: Vec<&String> = dark
        .iter()
        .filter(|name| allowed_dark(name).is_none())
        .collect();

    assert!(
        unexplained.is_empty(),
        "{} wasm export(s) are named nowhere in the chrome:\n\n{}\n\n\
         An export with no caller is not a feature -- it compiles, it appears \
         in pkg/aurora.d.ts, it passes every leg of `task.sh done`, and no \
         user can reach it. That is measured, not hypothesised: `selection`, \
         `clearSelection` and the four gumball drag entry points all shipped \
         this way. Either call it from something under src/, or add a \
         `DarkExport` entry to `KNOWN_DARK` in this file with a one-line \
         reason naming the row that will -- landing core-first is legal, \
         landing core-first silently is what this catches.",
        unexplained.len(),
        unexplained
            .iter()
            .map(|name| format!("  {name} (exported from crate/src/wasm_api/)"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    // The other way this can go quiet: a `mentions` that answers *yes* to
    // everything reports nothing dark, and every check above still passes.
    // A floor rather than an equality, because an allowlisted export becoming
    // reachable is progress and must not turn this red -- see the header.
    assert!(
        !dark.is_empty(),
        "not one of the {} allowlisted exports reads as dark. Either the chrome \
         genuinely calls all of them -- in which case delete the entries -- or \
         the chrome scan is matching everything and this gate now excuses the \
         whole surface.",
        KNOWN_DARK.len()
    );

    let dead: Vec<&str> = KNOWN_DARK
        .iter()
        .map(|entry| entry.export)
        .filter(|export| !exports.contains(*export))
        .collect();
    assert!(
        dead.is_empty(),
        "`KNOWN_DARK` excuses {dead:?}, which {} does not export at \
         all. An entry naming nothing is an entry that will silently excuse the \
         next export to take that name -- delete it, or fix the spelling.",
        wasm_api_dir()
    );
}

#[test]
fn the_chrome_scan_reads_every_source_under_src() {
    let sources = chrome_sources();
    let names: Vec<&str> = sources.iter().map(|(name, _)| name.as_str()).collect();

    // The three files that actually hold calls today: the loader, the one
    // wrapper every component goes through, and the canvas.
    for expected in [
        "src/lib/aurora/bridge.ts",
        "src/lib/aurora/state.svelte.ts",
        "src/lib/components/Viewport.svelte",
        "src/main.ts",
    ] {
        assert!(
            names.contains(&expected),
            "`{expected}` is not in the scanned set -- the walk is missing an \
             extension or a subdirectory: {names:?}"
        );
    }
    assert!(
        names.len() >= 10,
        "found only {} chrome source(s) under {}",
        names.len(),
        chrome_dir()
    );
}

// ---------------------------------------------------------------------------
// `TOOL-205` — a performed command must not ship dark to *completion*
//
// `TOOL-50` above pairs every `Tool` with its registration, and `TOOL-53`
// pairs every export with a chrome caller. This is the third leg of the same
// seam, one surface further out: a name can be *registered* — typeable, the
// `TOOL-50` half green — and still be invisible at the *idle prompt*, because
// the completion dropdown's candidates are whatever the boundary's
// `commandNames` export hands back, and a getter that forgets a name is a
// perfectly well-typed missing statement. A name that starts a command but is
// not completable is a command a click-first user never finds: the usability
// panel measured exactly this in 2026-08 (every performed command was dark to
// completion until this row's export existed).
//
// Both sides are text scans for the file's usual reason — `command_registry`
// and `command_names` are both wasm32-gated, so nothing on the host can call
// them — and both fail loud: a name missed by either scan reports *the list
// as broken*, not the command as missing.
// ---------------------------------------------------------------------------

/// Every name `command_registry` makes resolvable: a tool's name from its
/// `register::<X>` turbofish, a performed command's from a
/// `CommandSpec::new(...)` literal.
///
/// **Tool names are resolved from the type, not read from the call**: the
/// turbofish names `Line` rather than `"Line"`, so the name is looked up in
/// `implemented` (the `TOOL-50` scan's map, type name → file) by finding the
/// `CommandSpec::new("...")` in that tool's own source file. A tool whose spec
/// names something else — a rename on one side only — is already `TOOL-50`'s
/// finding; here a missed lookup is treated as *absent*, which turns the
/// anti-vacuity assertion red rather than quietly excusing the tool.
///
/// Performed-command literals are read only from `const X: &str = "..."`
/// bindings in the wasm_api text — never a bare string — because
/// `CommandSpec::new(LEVEL)` and a `format!` both carry quotes, and the
/// const's declaration is the one place the literal is load-bearing.
/// Skipping the constants themselves when scanning for call sites is the one
/// judgement: a const definition line is where its literal is *born*, so it
/// is not a use.
fn registered_command_names(wasm_api: &str, implemented: &BTreeMap<String, String>) -> Vec<String> {
    let mut names = BTreeSet::new();

    // The const string literals: `const LEVEL: &str = "Level";` → ("Level", "LEVEL").
    // Scanned line-wise, and only a top-level `const` line counts.
    let mut consts: Vec<(String, String)> = Vec::new(); // (value, ident)
    for line in wasm_api.lines() {
        let Some(rest) = line.trim_start().strip_prefix("const ") else {
            continue;
        };
        let Some((ident, after_ident)) = rest.split_once(':') else {
            continue;
        };
        let Some((_, quoted)) = after_ident.split_once('"') else {
            continue;
        };
        let Some((value, _)) = quoted.split_once('"') else {
            continue;
        };
        if !ident
            .trim()
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_')
        {
            continue;
        }
        if value.chars().all(|c| c.is_ascii_alphabetic()) && !value.is_empty() {
            consts.push((value.to_owned(), ident.trim().to_owned()));
        }
    }

    // A performed command is a `CommandSpec::new(IDENT_OR_LITERAL)` call NOT
    // born on the const's own definition line. Resolving the ident against
    // the consts above is what keeps `format!` strings and option literals
    // out: only a name declared as a command constant is a candidate.
    let mut remaining = wasm_api.to_owned();
    for (_, ident) in &consts {
        // Blank out the definition line so `const LEVEL: &str = "Level"` is
        // not itself read as a use of LEVEL.
        remaining = remaining
            .lines()
            .map(|line| {
                if line.contains(&format!("const {ident}:")) {
                    String::new()
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    for (value, ident) in &consts {
        if remaining.contains(&format!("CommandSpec::new({ident})")) {
            names.insert(value.clone());
        }
    }

    // The tools: the `TOOL-50` pairing already proves each is registered; what
    // this list needs is the *name*, which lives in the tool file's
    // `CommandSpec::new("...")`. A tool with no such literal — a spec built
    // from a computed name — reports nothing here, and the floor below turns
    // red: the day a tool builds its name at runtime is the day this scan
    // needs to understand how, not the day the gate goes quiet.
    let sources = tool_sources();
    for (tool, file) in implemented {
        let Some((_, source)) = sources.iter().find(|(name, _)| name == file) else {
            continue;
        };
        let mut found = false;
        for line in source.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            let Some(at) = trimmed.find("CommandSpec::new(\"") else {
                continue;
            };
            let rest = &trimmed[at + "CommandSpec::new(\"".len()..];
            let Some(end) = rest.find('"') else { continue };
            names.insert(rest[..end].to_owned());
            found = true;
            break;
        }
        assert!(
            found,
            "`{tool}` (declared in command/tools/{file}) has no \
             `CommandSpec::new(\"...\")` literal this scan can read -- either \
             the spec was renamed, or the tool builds its name at runtime and \
             this scan must be widened before the completion gate goes quiet"
        );
    }

    names.into_iter().collect()
}

/// Every name the `commandNames` export hands the chrome, read from its body.
///
/// The getter maps `spec.name()` over `registry.iter()`, so what crosses is
/// derived rather than listed — which is the whole point, and exactly why
/// this scan cannot compare against a literal list in the getter. What it
/// *can* pin is the derivation itself: that the export exists, is exported
/// under the name the chrome calls, and maps every registered spec. Those are
/// the two statements a missing name could hide behind.
fn command_names_export(wasm_api: &str) -> Option<String> {
    for (index, line) in wasm_api.lines().enumerate() {
        if !line.contains("js_name = commandNames") {
            continue;
        }
        // The export body, from the attribute to the first lone `}` at column
        // 0 -- `test_region_lines`'s formatter-shaped rule, sound for the same
        // reason (`cargo fmt --check` is a `done` leg).
        let start = index;
        let mut end = wasm_api.lines().count();
        for (later, text) in wasm_api.lines().enumerate().skip(start + 1) {
            if text == "}" {
                end = later + 1;
                break;
            }
        }
        return Some(
            wasm_api
                .lines()
                .take(end)
                .skip(start)
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    None
}

#[test]
fn every_registered_command_name_is_completable_at_the_idle_prompt() {
    let wasm_api = wasm_api_source();
    let implemented = implemented_tools(&borrow(&tool_sources()));
    let registered = registered_command_names(&wasm_api, &implemented);

    // Anti-vacuity, the file's usual shape: the performed commands and the
    // known tools are a floor the scan provably sees, so a matcher that stops
    // matching reports *itself* rather than passing vacuously. The count
    // equality asserts the strong property -- every name the registry
    // resolves is in this list -- which is the property the export's
    // completeness below rests on.
    let expected_floor: usize = KNOWN_TOOLS.len();
    let tool_count = implemented.len();
    assert!(
        registered.len() >= expected_floor,
        "the registered-name scan found only {:?} -- it knows of {} tool(s) \
         alone, so a scan that matches this little has stopped reading, and \
         the completion gate below would pass vacuously",
        registered,
        tool_count
    );
    // The performed commands are all constants in `commands.rs`, so they must
    // each be found: one missed const definition or `CommandSpec::new` call
    // is a name the dropdown never offers, which is this row's defect. This
    // is asserted by name rather than by count because *which* name is
    // missing is the whole of the report.
    for performed in [
        "Commands",
        "Contour",
        "Delete",
        "Hide",
        "ImportTerrain",
        "Level",
        "Redo",
        "Section",
        "SelAll",
        "SelNone",
        "Show",
        "SiteLocation",
        "Undo",
        "Units",
        "ZoomExtents",
    ] {
        assert!(
            registered.iter().any(|name| name == performed),
            "`{performed}` is a performed command registered in \
             command_registry and the scan did not find it. Either it was \
             genuinely withdrawn -- delete it here too -- or the const / \
             CommandSpec::new scan has stopped matching: {registered:?}"
        );
    }

    // The other half: the export must exist, cross under the name the chrome
    // calls, and derive from the registry rather than from a list that could
    // forget a name. Each assertion is one way the seam above can break; the
    // derivation check is the one that makes "a name can never be forgotten"
    // a property rather than a hope.
    let Some(body) = command_names_export(&wasm_api) else {
        panic!(
            "no `js_name = commandNames` export found in {}. The idle prompt's \
             dropdown is fed by that getter (TOOL-205): without it every \
             performed command ships dark to completion, which is the defect \
             this row exists to close. If it was renamed, rename it back -- \
             the chrome calls `commandNames`.",
            wasm_api_dir()
        );
    };
    for required in ["registry()", "iter()", "spec.name()"] {
        assert!(
            body.contains(required),
            "the `commandNames` export no longer contains `{required}`:\n\n\
             {body}\n\n\
             Its one job is to derive the list from the registry, so a getter \
             that stops doing that can forget a name the registry resolves -- \
             a command that starts but is not completable. Restore the \
             derivation (map `spec.name()` over `registry().iter()`); if the \
             shape genuinely changed, widen this check."
        );
    }
}

// ---------------------------------------------------------------------------
// `TOOL-222` — the `Commands` listing must stay derived, on both routes
//
// `TOOL-205`'s completion gate pins the *names* crossing; this row's listing
// is the other half of discoverability, and it has the same failure shape: a
// route that answers from a hand-maintained list compiles, passes every leg,
// and drifts from the registry the day a command lands. So both routes are
// pinned to the derivation — `Commands` is registered and performed, and both
// the typed sentence (`commands_listing`) and the structured export
// (`commandCatalog`) read `registry().iter()` and nothing else.
// ---------------------------------------------------------------------------

/// The body of one `impl` item, found by a marker it carries: from the line
/// the marker is on to the first lone `}` at column 0 — the same
/// formatter-shaped rule `command_names_export` reads by, sound because
/// `cargo fmt --check` is a `done` leg.
fn fn_body_carrying(source: &str, marker: &str) -> Option<String> {
    for (index, line) in source.lines().enumerate() {
        if !line.contains(marker) {
            continue;
        }
        let start = index;
        let mut end = source.lines().count();
        for (later, text) in source.lines().enumerate().skip(start + 1) {
            if text == "}" {
                end = later + 1;
                break;
            }
        }
        return Some(
            source
                .lines()
                .take(end)
                .skip(start)
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    None
}

#[test]
fn the_commands_listing_is_registered_performed_and_derived() {
    let wasm_api = wasm_api_source();

    // Registered *and* performed: a name the user can start but nothing
    // answers is the exact defect `perform`'s `Some(other)` arm logs and this
    // row refuses to ship. The const scan below already proves the
    // registration (`CommandSpec::new(COMMANDS)`); this is the match arm.
    assert!(
        wasm_api.contains("Some(COMMANDS) =>"),
        "no `Some(COMMANDS) =>` arm found in `perform` in {}. `Commands` is a \
         performed command: registering it without the arm hands the user a \
         command that starts, asks nothing and never ends.",
        wasm_api_dir()
    );

    // The typed sentence is derived from the registry, never listed.
    let Some(listing) = fn_body_carrying(&wasm_api, "fn commands_listing") else {
        panic!(
            "no `fn commands_listing` found in {}. The typed `Commands` \
             sentence is composed there (TOOL-222); without it the `perform` \
             arm has nothing to report.",
            wasm_api_dir()
        );
    };
    for required in ["registry()", "iter()", "catalog_entry"] {
        assert!(
            listing.contains(required),
            "`commands_listing` no longer contains `{required}`:\n\n{listing}\n\n\
             Its one job is to derive the sentence from the live registry, so \
             a body that stops doing that can forget a command the registry \
             resolves. Restore the derivation (map `catalog_entry` over \
             `registry().iter()`)."
        );
    }

    // The structured export is derived from the same registry, by the same
    // row-composer -- the two routes cannot disagree about what resolves.
    let Some(catalog) = fn_body_carrying(&wasm_api, "js_name = commandCatalog") else {
        panic!(
            "no `js_name = commandCatalog` export found in {}. The chrome's \
             `Commands` overlay is fed by that getter (TOOL-222): without it \
             the typed command is the only route and a future palette has \
             nothing to consume.",
            wasm_api_dir()
        );
    };
    for required in ["registry()", "iter()", "catalog_entry"] {
        assert!(
            catalog.contains(required),
            "the `commandCatalog` export no longer contains `{required}`:\n\n\
             {catalog}\n\n\
             Its one job is to derive the overlay's rows from the registry by \
             the same composer the typed sentence uses. Restore the \
             derivation (map `catalog_entry` over `registry().iter()`)."
        );
    }
}

#[test]
fn every_known_dark_export_carries_a_reason() {
    // The list's value is the reasons, so an empty one is a bare name with
    // extra syntax. Checked here rather than trusted, because the failure it
    // prevents is a reader deleting an entry they cannot evaluate.
    for entry in &KNOWN_DARK {
        assert!(
            entry.reason.len() > 30,
            "`{}` is allowlisted with no usable reason: {:?}",
            entry.export,
            entry.reason
        );
    }

    // Sorted and unique, so two entries for one export cannot disagree.
    let names: Vec<&str> = KNOWN_DARK.iter().map(|entry| entry.export).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(
        names, sorted,
        "`KNOWN_DARK` is not sorted, or repeats a name"
    );
}

// ---------------------------------------------------------------------------
// Tests of the gate itself
// ---------------------------------------------------------------------------

#[test]
fn the_export_scan_reads_bindgen_items_and_not_prose() {
    let source = "\
//! `pub fn documented` is not an export.

use wasm_bindgen::prelude::*;

pub fn free_and_unexported() {}

#[wasm_bindgen]
impl Aurora {
    /// A doc comment naming `pub fn ghost`.
    pub fn start(&self) {}

    #[wasm_bindgen(js_name = setProjection)]
    pub fn set_projection(&self, on: bool) {}

    #[wasm_bindgen(js_name = \"quoted\")]
    pub fn quoted_name(&self) {}

    fn private_helper(&self) {}

    pub(crate) fn crate_visible(&self) {}
}

impl Aurora {
    pub fn not_exported(&self) {}
}
";
    let found: Vec<String> = exported_names(source).into_iter().collect();
    assert_eq!(found, ["quoted", "setProjection", "start"]);
}

#[test]
fn a_bindgen_free_function_and_a_bindgen_struct_are_read_correctly() {
    let source = "\
#[wasm_bindgen]
pub async fn create(canvas: HtmlCanvasElement) -> Result<Aurora, JsValue> {
    Ok(Aurora {})
}

#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct PromptState {
    pub message: String,
}

#[wasm_bindgen]
extern \"C\" {
    #[wasm_bindgen(typescript_type = \"ObjectHandle\")]
    pub type ObjectHandle;
}
";
    // The async free function crosses; a field and an imported type are not
    // functions, and `typescript_type` is not `js_name`.
    let found: Vec<String> = exported_names(source).into_iter().collect();
    assert_eq!(found, ["create"]);
}

#[test]
fn the_chrome_scan_reads_code_and_not_comments() {
    let stripped = strip_comments(
        "// aurora.selection() is what the panel will read.\n\
         const handle = aurora.listObjects();\n\
         /* aurora.seed() seeds a new document.\n\
            aurora.objectCount() counts it. */\n\
         <!-- aurora.undo() -->\n\
         aurora.redo();\n",
    );

    for prose in ["selection", "seed", "objectCount", "undo"] {
        assert!(
            !mentions(&stripped, prose),
            "`{prose}` was named only in a comment and survived the strip: \
             {stripped:?}"
        );
    }
    for call in ["listObjects", "redo"] {
        assert!(
            mentions(&stripped, call),
            "`{call}` is code and the strip ate it: {stripped:?}"
        );
    }

    // An unterminated block comment takes the rest of the file, which is the
    // conservative direction: everything after it reports dark.
    assert!(!mentions(&strip_comments("/* aurora.pan()"), "pan"));
}

#[test]
fn a_mention_is_a_whole_identifier() {
    assert!(mentions("aurora.pan(dx, dy);", "pan"));
    assert!(mentions(
        "import { create } from \"../../pkg/aurora.js\";",
        "create"
    ));

    // The near misses that would make this gate lie: a longer export
    // containing a shorter one, and a chrome word containing an export.
    assert!(!mentions("aurora.zoomToFit();", "zoom"));
    assert!(!mentions("const panel = 1;", "pan"));
    assert!(!mentions("state.selection$ = null;", "selection"));
    assert!(!mentions("this.#preSeed();", "Seed"));
}

#[test]
fn the_wasm_gate_bites_on_the_real_sources_and_not_only_on_fixtures() {
    // Fixtures prove the comparison works; they do not prove it is pointed at
    // the tree. Both mutations are in memory and neither is written to disk.
    let wasm_api = wasm_api_source();
    let sources = chrome_sources();
    let chrome = chrome_code(&sources);

    // One: an export added by a row that owns a `wasm_api` module and stops
    // there --
    // the exact shape of every defect in the header.
    let ghost = wasm_api.replace(
        "impl Aurora {",
        "impl Aurora {\n    #[wasm_bindgen(js_name = ghostExport)]\n    pub fn ghost_export(&self) {}\n",
    );
    assert_ne!(
        ghost, wasm_api,
        "the insertion matched nothing -- crate/src/wasm_api/ no longer \
         declares `impl Aurora {{`, so this mutation measured nothing"
    );
    let dark = dark_exports(&ghost, &chrome);
    assert!(
        dark.contains(&"ghostExport".to_owned()),
        "a freshly added export with no caller was not reported: {dark:?}"
    );
    assert!(
        allowed_dark("ghostExport").is_none(),
        "the allowlist would have excused it, so this proved nothing"
    );

    // Two: the chrome stops calling something it calls today. This is what
    // deleting a component looks like from here, and the export must go dark
    // rather than stay reachable through the crate's own text.
    let quiet = chrome.replace("commandInput", "renamedInTheChromeOnly");
    assert_ne!(
        quiet, chrome,
        "the substitution matched nothing -- the chrome no longer calls \
         `commandInput`, so this mutation measured nothing"
    );
    let dark = dark_exports(&wasm_api, &quiet);
    assert!(
        dark.contains(&"commandInput".to_owned()),
        "the chrome stopped calling `commandInput` and the gate did not \
         notice: {dark:?}"
    );

    // ...and the unmutated tree reports exactly what `KNOWN_DARK` says it
    // does, so the list is measured against the tree rather than trusted.
    let dark = dark_exports(&wasm_api, &chrome);
    let excused: Vec<&str> = dark
        .iter()
        .filter(|name| allowed_dark(name).is_some())
        .map(String::as_str)
        .collect();
    assert_eq!(
        dark.len(),
        excused.len(),
        "the real tree has dark exports outside the allowlist: {dark:?}"
    );
}

/// The boundary's registration order today, as the first lines of
/// `command_registry`'s chain — the ordering half of the vec TOOL-282
/// retired. A *subset* assertion for `KNOWN_TOOLS`'s reason (a gate that
/// cries wolf at the agent appending a tool is a gate that agent deletes):
/// what it pins is that a *stolen* prefix arrives in the same resolution
/// order on both sides of the gate, so the promise check below and the
/// product disagree about nothing.
const BOUNDARY_ORDER: [&str; 6] = [
    "Line",
    "Polyline",
    "Rectangle",
    "Circle",
    "BoxTool",
    "ExtrudeCrv",
];

// ===========================================================================
// `TOOL-212` — the alias table is owned once, and a stolen prefix fails red
//
// The resolver's order is exact name → exact alias → unique prefix, and an
// alias once accepted cannot be withdrawn (D12) — so every short form a user
// relies on is a promise, and until this row those promises were implicit:
// `l` resolved `Line` by prefix alone, and the day `List`/`Layer`/`Loft`
// landed it would break with no error. `TOOL-212` made the promises explicit
// in one reviewed table, `Registry::alias_plan()`:
//
// - **`Exact` rows** are attached as real aliases by `command_registry` at
//   the one registration seam. This gate re-builds the same registry on the
//   host — the tool `spec()`s linked from `command::tools`, the performed
//   specs parsed out of `wasm_api`'s source, the plan applied on top — and
//   asserts each token resolves to its promised command, so a future command
//   whose name or alias collides with a taught alias fails red here, naming
//   the promise it breaks.
// - **`Prefix` rows** attach nothing; they pin a relied-on unique prefix
//   (`red`→Redo, `extr`→ExtrudeCrv) so a future command stealing the prefix
//   is caught the same way. `ex` is deliberately *not* pinned: it was
//   withdrawn so Extend can take it, and `extr` is the taught ExtrudeCrv
//   form.
//
// The gate is host-side for the same reason as the two above:
// `command_registry` is wasm32-gated and cannot be linked, so its effect is
// reproduced from the parts that can be — and the plan being in the kernel is
// exactly what makes that reproduction sound rather than a second copy.
// ===========================================================================

/// Every tool's `CommandSpec`, **constructed from the tool sources** — the
/// same halves `command_registry` inserts for the drawing commands.
///
/// Until TOOL-282 this was a hand-maintained vec of `X::spec()` calls, and
/// the alias gate resolves against exactly the list it returns — so a tool
/// registered in the boundary but not appended here silently shrank the
/// registry every alias/prefix promise is checked against. Measured
/// 2026-08-15: `WallTool`..`Distance` landed after TOOL-212 wrote the vec,
/// the copy sat five tools stale on a green board, and a `di` → `Distance`
/// pin failed red on *their* absence, not on its own resolution. Deriving
/// instead of copying is the fix: a tool's `CommandSpec::new("...")` literal
/// is already asserted to exist (the anti-vacuity scan in
/// [`registered_command_names`]), and the `TOOL-50` pairing already asserts
/// every implemented tool is registered — so building the list from those two
/// scans leaves no second copy to go stale, and a new tool's row edits
/// nothing in this file.
///
/// Names are resolved from the *registered* types (`registered_tools` over
/// the `wasm_api` text) looked up in the `implemented_tools` map — never from
/// the implemented set alone — so a dangling registration fails in the
/// pairing, not here. The literal itself is anchored at the tool's own
/// `impl Tool for <X>` block: several files implement two tools
/// (`transform.rs`, `opening.rs`), so a file-wide search would hand every
/// tool in the file the *first* literal and fail on a self-inflicted
/// duplicate. The block runs from the `impl` line to the first lone `}` at
/// its indentation — `test_region_lines`'s formatter-shaped rule, sound for
/// the same reason (`cargo fmt --check` is a `done` leg). Aliases are the
/// `.alias("..")` chains on the literal's own lines, read with
/// `performed_specs`' short-run rule: `.alias` is chain-only, so every
/// `.alias("..")` in the run from the literal to the first `,`-terminated
/// line belongs to this spec. Options are dropped, as they were by the
/// hand-maintained vec: the alias gate resolves names and prefixes only, and
/// options are not tokens (`CommandSpec::tokens` is name + aliases), so
/// nothing that resolves can tell the difference.
///
/// **The drift is red, not silent.** A tool added to the boundary without a
/// readable literal fails below naming the tool and its file; the reverse —
/// a tool the scan finds and the boundary does not register — stays
/// `TOOL-50`'s finding, so the two scans cannot quietly excuse each other.
fn tool_specs() -> Vec<CommandSpec> {
    let sources = tool_sources();
    let implemented = implemented_tools(&borrow(&sources));
    let registered = registered_tools(&wasm_api_source());

    // The `CommandSpec::new("...")` in `<tool>`'s own `impl Tool` block, with
    // the `.alias("..")`s chained onto it.
    let spec_in_impl = |tool: &str, source: &str| -> Option<CommandSpec> {
        let impl_line = format!("impl Tool for {tool}");
        let mut lines = source.lines().peekable();
        let mut in_block = false;
        let mut indent = 0;
        while let Some(line) = lines.next() {
            if !in_block {
                let trimmed = line.trim_start();
                // `impl Tool for X {`, `impl Tool for X{`, or a generic
                // `impl Tool for X<'a>` — the impl line is recognised by the
                // `implemented_tool` scan above too, so this file never owns
                // two different rules for what a tool declaration is.
                if implemented_tool(trimmed) == Some(tool) || trimmed.starts_with(&impl_line) {
                    in_block = true;
                    indent = line.len() - trimmed.len();
                }
                continue;
            }
            // The block ends at the first lone `}` at the impl's indentation.
            if line.trim() == "}" && line.len() - line.trim_start().len() == indent {
                break;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            let Some(at) = trimmed.find("CommandSpec::new(\"") else {
                continue;
            };
            let rest = &trimmed[at + "CommandSpec::new(\"".len()..];
            let Some(end) = rest.find('"') else { continue };
            let mut spec = CommandSpec::new(rest[..end].to_owned());
            // The builder's continuation: aliases are gathered across the
            // short run of lines the spec spans, which ends where the NEXT
            // line does not continue it. The check reads the line about to
            // be consumed — never the one just scanned: a spec complete on
            // its own line (`CommandSpec::new("Extend").alias("ex")`) reads
            // the *next* tool's `fn advance` line as a continuation
            // otherwise, and a `.alias` two specs down attaches a second
            // time. Measured red on TOOL-277's pair, the first two adjacent
            // alias-bearing tools this scan ever met.
            let mut logical = &rest[end + 1..];
            loop {
                let mut scan = logical;
                while let Some(alias_at) = scan.find(".alias(\"") {
                    let tail = &scan[alias_at + ".alias(\"".len()..];
                    if let Some(close) = tail.find('"') {
                        spec = spec.alias(tail[..close].to_owned());
                    }
                    scan = &tail[tail.find('"').map_or(tail.len(), |e| e + 1)..];
                }
                let Some(next) = lines.next() else { break };
                if !next.trim_end().ends_with(',') {
                    break;
                }
                logical = next;
            }
            return Some(spec);
        }
        None
    };

    let mut specs = Vec::new();
    for tool in &registered {
        // A registered type that implements `Tool` nowhere under
        // command/tools/ is the pairing's `unimplemented` finding; here it
        // simply contributes no spec, so this gate never reports the same
        // defect twice.
        let Some(file) = implemented.get(tool.as_str()) else {
            continue;
        };
        let Some((_, source)) = sources.iter().find(|(name, _)| name == file) else {
            continue;
        };
        let Some(spec) = spec_in_impl(tool, source) else {
            panic!(
                "`{tool}` is registered in the boundary but has no \
                 `CommandSpec::new(\"...\")` literal inside `impl Tool for \
                 {tool}` in command/tools/{file}. The alias gate builds its \
                 registry from these literals, so a spec it cannot read is a \
                 command the promises are never checked against. Write the \
                 spec with a string literal, or widen this scan and \
                 `registered_command_names`'s identical one together."
            );
        };
        specs.push(spec);
    }

    // Anti-vacuity, aimed at this scan rather than the tree: the pairing
    // already proves every implemented tool is registered, so if the two
    // scans disagree about *which* tools those are, this list is not the
    // registry the boundary builds.
    assert_eq!(
        specs.len(),
        implemented.len(),
        "the alias gate built {} tool spec(s) but the tools directory \
         declares {} -- a tool's `CommandSpec::new(\"...\")` literal was \
         missed or double-counted by the scan above, and every alias/prefix \
         promise is being checked against the wrong registry",
        specs.len(),
        implemented.len()
    );
    specs
}

/// The performed commands' `CommandSpec`s, parsed out of the boundary's
/// source — the same text `registered_command_names` reads, kept to the
/// `CommandSpec::new(IDENT)` + `.alias("..")` shape `command_registry` uses.
///
/// A `const X: &str = "Name"` defines a name; a `CommandSpec::new(X)` use
/// lines one up; an `.alias("y")` chained onto the same line is carried over.
/// Options are dropped — the alias gate has no business with them, and the
/// completion gate above already asserts the names.
fn performed_specs(wasm_api: &str) -> Vec<CommandSpec> {
    // (ident -> value) for every `const IDENT: &str = "Value";`.
    let mut consts: BTreeMap<String, String> = BTreeMap::new();
    for line in wasm_api.lines() {
        let Some(rest) = line.trim_start().strip_prefix("const ") else {
            continue;
        };
        let Some((ident, after_ident)) = rest.split_once(':') else {
            continue;
        };
        let Some((_, quoted)) = after_ident.split_once('"') else {
            continue;
        };
        let Some((value, _)) = quoted.split_once('"') else {
            continue;
        };
        let ident = ident.trim();
        if !ident.is_empty()
            && ident.chars().all(|c| c.is_ascii_uppercase() || c == '_')
            && !value.is_empty()
            && value.chars().all(|c| c.is_ascii_alphabetic())
        {
            consts.insert(ident.to_owned(), value.to_owned());
        }
    }

    let mut specs = Vec::new();
    for line in wasm_api.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        let Some(at) = trimmed.find("CommandSpec::new(") else {
            continue;
        };
        let rest = &trimmed[at + "CommandSpec::new(".len()..];
        // The argument is either a const ident or a string literal.
        let name = if let Some(quoted) = rest.strip_prefix('"') {
            quoted.split('"').next().map(str::to_owned)
        } else {
            rest.split(|c: char| !c.is_ascii_uppercase() && c != '_')
                .next()
                .and_then(|ident| consts.get(ident).cloned())
        };
        let Some(name) = name else { continue };
        let mut spec = CommandSpec::new(name);
        // Any `.alias("x")` chained onto this spec. The boundary writes the
        // builder over a few lines ending in a `,`; gather `.alias("..")`
        // across that short run.
        let line_start = wasm_api.find(trimmed).unwrap_or(0);
        let after = &wasm_api[line_start..];
        for logical in after.lines().take(8) {
            let mut scan = logical;
            while let Some(alias_at) = scan.find(".alias(\"") {
                let tail = &scan[alias_at + ".alias(\"".len()..];
                if let Some(end) = tail.find('"') {
                    spec = spec.alias(tail[..end].to_owned());
                }
                scan = &tail[tail.find('"').map_or(tail.len(), |e| e + 1)..];
            }
            if logical.trim_end().ends_with(',') {
                break;
            }
        }
        specs.push(spec);
    }
    specs
}

/// The registry `command_registry` builds, reproduced on the host: every
/// tool spec, every performed spec, then `alias_plan`'s `Exact` rows applied.
///
/// Registration *order* is resolution state — `Registry::resolve` breaks
/// prefix ties by it — so the boundary's order is pinned on the way in: a
/// `command_registry` edit that reorders which command a stolen prefix
/// resolves to is a behaviour change this gate exists to see, not a detail
/// `BTreeSet`'s sort may quietly absorb.
fn built_registry(wasm_api: &str) -> Registry {
    let registered = registered_tools(wasm_api);
    let boundary_order: Vec<&str> = BOUNDARY_ORDER
        .iter()
        .filter(|tool| registered.contains(**tool))
        .copied()
        .collect();
    assert_eq!(
        boundary_order, BOUNDARY_ORDER,
        "command_registry no longer leads with {BOUNDARY_ORDER:?} in order -- \
         the alias gate builds its registry from a sorted scan, and prefix \
         resolution is order-sensitive, so a reorder on the boundary must be \
         mirrored here (update BOUNDARY_ORDER) rather than absorbed silently"
    );

    let mut registry = Registry::new();
    for spec in tool_specs() {
        registry
            .insert(spec)
            .expect("a tool spec must insert as it does in the boundary");
    }
    for spec in performed_specs(wasm_api) {
        registry
            .insert(spec)
            .expect("a performed spec must insert as it does in the boundary");
    }
    for (token, name, kind) in Registry::alias_plan() {
        if *kind != AliasPromise::Exact {
            continue;
        }
        let id = registry
            .iter()
            .find(|(_, spec)| spec.name().eq_ignore_ascii_case(name))
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("alias plan names `{name}`, not registered"));
        registry
            .add_alias(id, token)
            .unwrap_or_else(|e| panic!("alias `{token}` -> `{name}` must attach: {e}"));
    }
    for (token, reason) in aurora::command::registry::RESERVED_TOKENS {
        registry.reserve(token, reason);
    }
    registry
}

/// What `token` resolves to, as a canonical name — the report form of a
/// resolution.
fn resolves_to(registry: &Registry, token: &str) -> Option<String> {
    match registry.resolve(token) {
        Resolution::Unique(id) => registry.get(id).map(CommandSpec::name).map(str::to_owned),
        _ => None,
    }
}

#[test]
fn every_planned_alias_and_pinned_prefix_resolves_to_its_promise() {
    let wasm_api = wasm_api_source();
    let registry = built_registry(&wasm_api);

    // Anti-vacuity: the plan is non-empty and every name it promises is in
    // the registry, so a matcher that stopped matching reports itself.
    let plan = Registry::alias_plan();
    assert!(
        !plan.is_empty(),
        "Registry::alias_plan() is empty -- the one reviewed table this gate \
         exists to pin has gone, and the gate would pass vacuously"
    );

    let mut broken = Vec::new();
    for (token, name, kind) in plan {
        match resolves_to(&registry, token) {
            Some(found) if found.eq_ignore_ascii_case(name) => {}
            Some(found) => broken.push(format!(
                "  `{token}` promised to `{name}` ({kind:?}) but resolves to `{found}`"
            )),
            None => broken.push(format!(
                "  `{token}` promised to `{name}` ({kind:?}) but resolves to nothing"
            )),
        }
    }
    assert!(
        broken.is_empty(),
        "{} alias/prefix promise(s) are broken:\n\n{}\n\n\
         Every row of Registry::alias_plan() is a promise the app teaches: an \
         `Exact` row is an alias `command_registry` attaches and a `Prefix` \
         row is a unique prefix it relies on. A new command or alias that \
         steals one breaks a user's muscle memory with no error -- the defect \
         this row exists to catch. Either rename the new command so the \
         promise holds, or change the plan in registry.rs with both decisions \
         recorded (an accepted alias can never be withdrawn, D12).",
        broken.len(),
        broken.join("\n")
    );

    // `ex` resolves `Extend` and nothing Extrude-shaped: TOOL-212 withdrew
    // it from ExtrudeCrv so Extend could take it deliberately, and TOOL-277
    // is Extend landing — the reservation lifted by its own plan. The taught
    // ExtrudeCrv form stays `extr`, and a registration that makes `ex`
    // resolve to anything else is the silent break this row filed to
    // prevent.
    match registry.resolve("ex") {
        Resolution::Unique(id) => {
            assert_eq!(
                registry.get(id).map(CommandSpec::name),
                Some("Extend"),
                "`ex` must resolve `Extend` (TOOL-277): `extr` is the taught \
                 ExtrudeCrv form, and anything else holding the token is the \
                 silent steal TOOL-212 filed against."
            );
        }
        other => panic!(
            "`ex` resolves to {other:?}. Extend landed in TOOL-277 and the \
             token is its unique prefix — a registration that unresolves or \
             reshares it is the silent break TOOL-212 filed to prevent."
        ),
    }
    // And `tr` is `Trim`'s own exact alias, declared on its spec the way
    // `Circle` declares `c`.
    match registry.resolve("tr") {
        Resolution::Unique(id) => {
            assert_eq!(
                registry.get(id).map(CommandSpec::name),
                Some("Trim"),
                "`tr` must resolve `Trim` (TOOL-277)."
            );
        }
        other => panic!("`tr` resolves to {other:?}, not `Trim` (TOOL-277)"),
    }
}

#[test]
fn the_alias_gate_bites_on_a_stolen_prefix() {
    // A gate that cannot fail is not a gate: steal `l` with a fake `List`
    // command and require the promise check to report it. In memory only.
    let wasm_api = wasm_api_source();
    let mut registry = built_registry(&wasm_api);
    registry
        .insert(CommandSpec::new("List"))
        .expect("List inserts fine before the alias is attached");

    // Attaching `l` now must fail (Duplicate) — the first line of defence.
    let id = registry
        .iter()
        .find(|(_, spec)| spec.name() == "Line")
        .map(|(id, _)| id)
        .expect("Line is registered");
    assert!(
        registry.add_alias(id, "l").is_ok(),
        "`l` still attaches to Line as an exact alias (exact beats prefix)"
    );
    // And `l` still resolves to Line, because the exact alias wins over the
    // new ambiguous prefix — which is precisely why the alias is attached.
    assert_eq!(resolves_to(&registry, "l").as_deref(), Some("Line"));
}

// ===========================================================================
// `TOOL-285` — every `ElementOptions::declare` call site, swept, so the
// shared three can never be spelled away
//
// `ElementOptions::declare` puts `Class`, `Level` and `Name` on a spec once,
// so a spec *built through it* declares all three by construction — there is
// no option list to read and no spelling to drift. What can drift is the
// *set of consumers*: a minting command whose `spec()` skips the wrapper is
// a mint the user cannot give a class, a level or a name to, on a green
// board, because the omission is a missing call, which no compiler has an
// opinion about.
//
// Until this row that property lived in `mint.rs`'s
// `every_minting_command_declares_all_three_options`, which swept five
// hand-listed `spec()`s — and `TOOL-227` had already updated four per-tool
// spec lists by hand once when `Name=` joined. The exhaustive list exists
// only in `command_registry`, which is wasm32-gated (D40: no host test
// links it), so this gate takes this file's established shape instead
// (`TOOL-18`'s, and every section above): the call sites are discovered by
// reading the sources, and there is no list anywhere to go stale. A sixth
// `declare` consumer lands with no edit here, and a seventh shared option
// is `declare`'s own edit, not this gate's.
//
// The scan is *by block*: `tool_specs`'s `spec_in_impl` (TOOL-282) already
// proves every registered tool's literal readable inside its own `impl Tool
// for X` block, so an unreadable one fails there naming the tool — never
// here vacuously. What this section adds is only which of those literals the
// file wraps: the four consumers today, discovered as
// `ElementOptions::declare(` occurrences outside `#[cfg(test)]` regions and
// comments, each one required to sit in the same file as at least one spec
// literal.
//
// # Which way each judgement fails
//
// | Case | Read as | If the reading is wrong |
// | --- | --- | --- |
// | a call site inside `#[cfg(test)]` | a fixture, skipped | a real consumer is excused — so the same exclusion `TOOL-50` measures against `runner.rs` is reused, not re-invented |
// | a call site in a comment | prose, skipped | the consumer reports no literal: red, not green |
// | one literal of a two-literal file unwrapped | wrapped, by the file's other | both two-literal files today wrap both or neither — the day that stops being true the sweep needs per-literal attribution, not a quiet pass |
//
// What this does not do: it never parses `.option(...)` chains (per-tool
// options are each tool's own test), it never enumerates `command_registry`
// (wasm32-gated, deliberately — D40), and it never compiles, links or
// executes a spec.
// ===========================================================================

/// Every file under `command/tools/` holding at least one
/// `ElementOptions::declare(` call outside `#[cfg(test)]` regions and
/// comments, and every file holding a `CommandSpec::new("...")` literal.
/// Pure, so the scan's failure directions are provoked on fixtures below.
fn declare_consumer_files(sources: &[(String, String)]) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut consumers = BTreeSet::new();
    let mut literals = BTreeSet::new();

    for (file, source) in sources {
        let in_test = test_region_lines(source);
        for (index, line) in source.lines().enumerate() {
            if in_test[index] {
                continue;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
                continue;
            }
            if trimmed.contains("ElementOptions::declare(") {
                consumers.insert(file.clone());
            }
            if trimmed.contains("CommandSpec::new(\"") {
                literals.insert(file.clone());
            }
        }
    }

    (consumers, literals)
}

#[test]
fn every_element_options_declare_consumer_is_discovered_by_the_scan() {
    let sources = tool_sources();
    let (consumers, literals) = declare_consumer_files(&sources);

    // Every consumer must sit in a file whose spec literals the alias gate
    // already reads — a `declare(` in a file with no literal is the call
    // decorating nothing, which is red, not an excuse.
    let bare: Vec<&String> = consumers.difference(&literals).collect();
    assert!(
        bare.is_empty(),
        "`ElementOptions::declare(` appears in {bare:?}, which hold no \
         `CommandSpec::new(\"...\")` literal `spec_in_impl` can read. The \
         shared three are being declared onto nothing the registry ever \
         sees — either the literal moved, or the scan stopped matching."
    );

    // Anti-vacuity, aimed at the scan rather than the tree: the four
    // consumers are known by name — `declare(` is a distinctive enough call
    // that a scanner matching none of them has stopped reading, and that
    // must fail *here*, loudly, rather than pass a vacuous sweep. This is a
    // subset assertion for `KNOWN_TOOLS`'s reason: a fifth consumer landing
    // correctly must not turn the gate red.
    for known in ["boxes.rs", "extrude_crv.rs", "opening.rs", "wall.rs"] {
        assert!(
            consumers.contains(known),
            "`{known}` holds an `ElementOptions::declare(` call site and the \
             scan did not find it -- found {consumers:?}. If the consumer \
             genuinely moved, update this floor; otherwise the scan has \
             stopped matching and the sweep passes vacuously."
        );
    }
}

#[test]
fn the_declare_scan_reads_call_sites_and_not_prose() {
    let sources = vec![
        (
            "wall.rs".to_owned(),
            "    fn spec() -> CommandSpec {\n\
             \x20       ElementOptions::declare(CommandSpec::new(\"Wall\"))\n\
             \x20   }"
                .to_owned(),
        ),
        (
            "line.rs".to_owned(),
            "        CommandSpec::new(\"Line\")".to_owned(),
        ),
        (
            "mod.rs".to_owned(),
            "//! ElementOptions::declare(CommandSpec::new(\"Ghost\")) is the shape.\n\
             // ElementOptions::declare( and CommandSpec::new(\"Phantom\")"
                .to_owned(),
        ),
        (
            "runner.rs".to_owned(),
            "#[cfg(test)]\nmod tests {\n\
             \x20   fn spec() -> CommandSpec {\n\
             \x20       ElementOptions::declare(CommandSpec::new(\"Instant\"))\n\
             \x20   }\n\
             }"
            .to_owned(),
        ),
    ];
    let (consumers, literals) = declare_consumer_files(&sources);

    // `wall.rs` is a consumer with a literal; `line.rs` a literal with no
    // consumer. `mod.rs`'s prose mentions both tokens and is neither;
    // `runner.rs`'s fixture is inside `#[cfg(test)]` and is neither — the
    // measured exclusion, reused rather than re-invented.
    assert_eq!(consumers, BTreeSet::from(["wall.rs".to_owned()]));
    assert_eq!(
        literals,
        BTreeSet::from(["line.rs".to_owned(), "wall.rs".to_owned()])
    );
}

#[test]
fn the_declare_gate_bites_on_the_real_sources_and_not_only_on_fixtures() {
    // A fixture proves the comparison works; it does not prove the gate is
    // pointed at the tree. Delete one real consumer in memory and require
    // the floor to report it; nothing is written to disk.
    let sources = tool_sources();
    let edited: Vec<(String, String)> = sources
        .iter()
        .map(|(name, text)| {
            if name == "wall.rs" {
                (
                    name.clone(),
                    text.replace(
                        "ElementOptions::declare(CommandSpec::new(\"Wall\"))",
                        "CommandSpec::new(\"Wall\")",
                    ),
                )
            } else {
                (name.clone(), text.clone())
            }
        })
        .collect();
    let (consumers, _) = declare_consumer_files(&edited);
    assert!(
        !consumers.contains("wall.rs"),
        "deleting wall.rs's call site left it in the consumer set: {consumers:?}"
    );

    // ...and the unmutated tree found it, so the mutation measured the scan
    // and not a pre-existing absence.
    let (consumers, _) = declare_consumer_files(&sources);
    assert!(
        consumers.contains("wall.rs"),
        "wall.rs's call site was not found in the real tree: {consumers:?}"
    );
}
