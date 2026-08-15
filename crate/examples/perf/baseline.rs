//! The checked-in performance baseline's compare/write machinery behind
//! `pnpm perf:core:check` (task `TOOL-133`): one TSV record per probe row, a
//! writer, a parser, and the diff that prints per-row ratios and exits
//! non-zero past a stated threshold.
//!
//! This file is **not a runner cargo compiles** — it is a shared module the
//! baseline driver includes with
//!
//! ```rust,ignore
//! #[path = "baseline.rs"]
//! mod baseline;
//! ```
//!
//! exactly `bench.rs`'s pattern, for exactly its reasons (see that header).
//! It is NOT what the probes include: probes depend only on `bench.rs`, whose
//! `Row` already carries everything a baseline record needs, so the zero-arg
//! `pnpm perf:core` path keeps v1's behaviour byte-for-byte and this module
//! exists only for the driver that reads and writes the checked-in file.
//!
//! # The format
//!
//! One record per line, tab-separated — awk-friendly, diffable line-by-line,
//! writable by hand, and no serde:
//!
//! ```text
//! probe <TAB> scale <TAB> iters <TAB> span_ns <TAB> rate_count <TAB> rate_unit <TAB> heap_mb <TAB> threshold
//! ```
//!
//! (a record is eight fields; `heap_mb`, `rate` and `threshold` carry `-` for
//! "none", and a scale's `, ` separator is not the field separator, so a
//! scale with a comma in it round-trips). Lines starting `#` are comments —
//! the checked-in file's header records the hardware it was measured on, per
//! the task brief: *the file is the reference every later run is judged
//! against.* The `threshold` column is the per-row regression limit as a
//! ratio on `ns/op` (1.30 = a 30% slowdown reports); a global default covers
//! rows whose column is `-`, and the column exists from day one so a later
//! hard gate is an additive change, not a format migration (**D12**, the
//! brief's named extension).
//!
//! # Why span, and not a derived number
//!
//! A record stores what a probe measured — iteration count, total span,
//! throughput count — and every reported number (`ns/op`, per-second rates)
//! is derived at comparison time. Storing a derived number instead would let
//! the two runs disagree about what was actually measured. It also keeps a
//! hand-written record honest: the writer and the parser are inverse over
//! exactly the columns the table prints.
//!
//! # Noise, stated plainly
//!
//! The diff compares one calibrated timed loop against another. On a loaded
//! machine two runs of *identical code* drift several percent, so the default
//! threshold is 30% and the check is **advisory by posture** — nothing gates
//! on it (the brief: a hard gate on a noisy machine is a liar). A genuine
//! regression is an algorithmic change and sits far outside that band; what
//! the band refuses to do is cry wolf over a busy CPU.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::bench::Row;

/// The regression limit a `-` threshold column inherits: a row reports when
/// the fresh `ns/op` exceeds the baseline's by this ratio. 30% — see the
/// module header's noise paragraph for why it is this loose and why loose is
/// the honest choice.
pub const DEFAULT_THRESHOLD: f64 = 1.30;

/// One baseline record: what one probe measured at one scale, plus the
/// regression limit the row is judged against.
#[derive(Clone, Debug)]
pub struct Record {
    pub probe: String,
    pub scale: String,
    pub iters: u64,
    pub span_ns: u64,
    /// The throughput count and its unit, when the probe counted one —
    /// `(total unit count, "point/s")` and so on.
    pub rate: Option<(u64, String)>,
    pub heap_mb: Option<f64>,
    /// This row's regression limit as an `ns/op` ratio; `None` inherits
    /// [`DEFAULT_THRESHOLD`].
    pub threshold: Option<f64>,
}

impl Record {
    fn key(&self) -> (String, String) {
        (self.probe.clone(), self.scale.clone())
    }

    /// Amortised cost of one call, in nanoseconds — `bench::Row`'s own
    /// derivation, kept identical so a record and a fresh row compare on the
    /// same number.
    fn ns_per_op(&self) -> f64 {
        self.span_ns as f64 / self.iters.max(1) as f64
    }

    fn limit(&self) -> f64 {
        self.threshold.unwrap_or(DEFAULT_THRESHOLD)
    }

    /// Build a fresh record from a measured `Row` — the `--write-baseline`
    /// path, which has no prior record to inherit a threshold from. The
    /// threshold is `-` (inherits [`DEFAULT_THRESHOLD`]); a per-row override
    /// is a hand-edit after the file exists.
    pub fn from_row(row: &Row) -> Record {
        Record {
            probe: row.probe.to_string(),
            scale: row.scale.clone(),
            iters: row.iters,
            span_ns: row.span.as_nanos() as u64,
            rate: row.rate.as_ref().map(|r| (r.count, r.unit.to_string())),
            heap_mb: row.heap_mb,
            threshold: None,
        }
    }
}

/// Serialise a comment header plus one line per record. The header is what a
/// reader sees first; the hardware line is the brief's requirement, not
/// decoration — a baseline is only meaningful against the machine that
/// measured it.
pub fn render(records: &[Record], hardware: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# aurora perf baseline (TOOL-133)");
    let _ = writeln!(out, "# hardware: {hardware}");
    let _ = writeln!(
        out,
        "# columns: probe<TAB>scale<TAB>iters<TAB>span_ns<TAB>rate_count<TAB>rate_unit<TAB>heap_mb<TAB>threshold"
    );
    let _ = writeln!(
        out,
        "# threshold: ns/op regression limit as a ratio (1.30 = +30% reports); - inherits {DEFAULT_THRESHOLD:.2}"
    );
    for r in records {
        let (count, unit) = match &r.rate {
            Some((c, u)) => (c.to_string(), u.as_str()),
            None => ("-".into(), "-"),
        };
        let heap = r.heap_mb.map_or("-".into(), |mb| format!("{mb:.1}"));
        let threshold = r.threshold.map_or("-".into(), |t| format!("{t:.2}"));
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            r.probe, r.scale, r.iters, r.span_ns, count, unit, heap, threshold
        );
    }
    out
}

/// Parse a baseline file. A malformed line is an error naming the line — a
/// hand-edited file with a bad row failing loudly is worth more than a guess.
/// The hardware stamp is not part of the return: it is a comment header, and
/// [`hardware_stamp`] reads it.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut records = Vec::new();
    for (lineno, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 8 {
            return Err(format!(
                "line {}: want 8 tab-separated fields, got {}",
                lineno + 1,
                f.len()
            ));
        }
        let at = lineno + 1;
        let num = |s: &str, what: &str| {
            s.parse::<u64>()
                .map_err(|_| format!("line {at}: {what} '{s}' is not a number"))
        };
        let fnum = |s: &str, what: &str| {
            s.parse::<f64>()
                .map_err(|_| format!("line {at}: {what} '{s}' is not a number"))
        };
        fn opt(s: &str) -> Option<&str> {
            if s != "-" {
                Some(s)
            } else {
                None
            }
        }
        let rate = match (opt(f[4]), opt(f[5])) {
            (Some(c), Some(u)) => Some((num(c, "rate_count")?, u.to_string())),
            (None, None) => None,
            _ => {
                return Err(format!(
                    "line {at}: rate_count and rate_unit are both or neither"
                ))
            }
        };
        let heap_mb = opt(f[6]).map(|s| fnum(s, "heap_mb")).transpose()?;
        let threshold = opt(f[7]).map(|s| fnum(s, "threshold")).transpose()?;
        records.push(Record {
            probe: f[0].to_string(),
            scale: f[1].to_string(),
            iters: num(f[2], "iters")?,
            span_ns: num(f[3], "span_ns")?,
            rate,
            heap_mb,
            threshold,
        });
    }
    Ok(records)
}

/// The `# hardware:` stamp a baseline header carries, exactly as [`render`]
/// wrote it — `None` when no such comment line appears. The comparison that
/// decides what a mismatch MEANS lives in the driver: only the driver knows
/// the running machine's own stamp, and a baseline without the line warns
/// exactly like a mismatching one (TOOL-238).
pub fn hardware_stamp(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("# hardware: "))
        .map(str::to_string)
}

/// One compared row: the ratio the judgement hangs on, with both ns/op
/// figures and the row's limit carried for the report.
pub struct Diff {
    pub probe: String,
    pub scale: String,
    pub base_ns: f64,
    pub fresh_ns: f64,
    /// fresh ns/op ÷ baseline ns/op. Above the row's limit, the row reports.
    pub ratio: f64,
    pub limit: f64,
}

impl Diff {
    pub fn regressed(&self) -> bool {
        self.ratio > self.limit
    }
}

/// Pair every fresh row with its baseline record on `(probe, scale)`. A row
/// with no record, and a record no row re-measured, are both errors — the
/// first is a probe the baseline predates, the second a renamed or deleted
/// probe, and either means the file and the harness have drifted apart.
pub fn diff(records: &[Record], rows: &[Row]) -> Result<Vec<Diff>, String> {
    let mut by_key: BTreeMap<(String, String), &Record> = BTreeMap::new();
    for r in records {
        if by_key.insert(r.key(), r).is_some() {
            return Err(format!(
                "duplicate baseline record for {}/{}",
                r.probe, r.scale
            ));
        }
    }
    let mut diffs = Vec::new();
    let mut seen = Vec::new();
    for row in rows {
        let key = (row.probe.to_string(), row.scale.clone());
        let rec = by_key
            .get(&key)
            .ok_or_else(|| format!("no baseline record for {}/{}", row.probe, row.scale))?;
        seen.push(key);
        let fresh_ns = row.ns_per_op();
        let base_ns = rec.ns_per_op();
        diffs.push(Diff {
            probe: row.probe.to_string(),
            scale: row.scale.clone(),
            base_ns,
            fresh_ns,
            ratio: fresh_ns / base_ns,
            limit: rec.limit(),
        });
    }
    for key in by_key.keys() {
        if !seen.contains(key) {
            return Err(format!(
                "baseline record {}/{} was not re-measured",
                key.0, key.1
            ));
        }
    }
    Ok(diffs)
}

/// Print the `--check` comparison table and return how many rows regressed.
pub fn report(diffs: &[Diff]) -> usize {
    println!(
        "{:<28} {:<44} {:>12} {:>12} {:>8} {:>7}",
        "probe", "scale", "base ns/op", "ns/op", "ratio", "limit"
    );
    println!("{}", "-".repeat(115));
    let mut regressions = 0;
    for d in diffs {
        let mark = if d.regressed() {
            regressions += 1;
            "  <-- REGRESSED"
        } else {
            ""
        };
        println!(
            "{:<28} {:<44} {:>12.0} {:>12.0} {:>8.3} {:>7.2}{}",
            d.probe, d.scale, d.base_ns, d.fresh_ns, d.ratio, d.limit, mark
        );
    }
    regressions
}
