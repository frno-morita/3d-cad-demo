//! `dump` — read an `.aurora` file back out as text. Task `F1c`.
//!
//! ```text
//! cargo run --example dump -- path/to/file.aurora
//! ```
//!
//! PERSISTENCE.md §4.1 justifies the binary container partly on the promise of
//! this command; [`aurora::persist::dump`] is the whole of it, and this file is
//! forty lines of argument handling around one call. It is an **example**
//! rather than a `[[bin]]` deliberately: a binary would ship in every release
//! build of the crate and appear in `cargo install`, whereas an example is
//! built by `cargo test`, run on demand, and obviously a dev tool.
//!
//! Exit codes, because a script may want them:
//!
//! | code | meaning |
//! | --- | --- |
//! | 0 | the file was read and dumped — *whether or not it opens* |
//! | 1 | the file could not be read off disk |
//! | 2 | wrong arguments |
//!
//! A refused document is a **success** here: printing why a file will not open
//! is the job, so failing the command for it would make the tool unusable from
//! a shell that stops on errors. The verdict is the last line of the report.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: cargo run --example dump -- <file.aurora>");
        return ExitCode::from(2);
    };

    match std::fs::read(&path) {
        Ok(bytes) => {
            println!("{}", aurora::persist::dump(&bytes));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot read {}: {error}", path.display());
            ExitCode::FAILURE
        }
    }
}
