//! The platform's byte budgets, as **one value with derived reads**
//! (`TOOL-317`): the address-space assumption behind the terrain import's
//! retained ceiling and warning threshold, the [`TessCache`] display budget
//! and the undo ring's depth policy, stated once, in the pure crate, so the
//! four numbers move together or not at all.
//!
//! **The 4 GiB assumption lives here now.** Before this module it was
//! scattered across four independent constants, each carrying a prose
//! citation of the same wall: `RETAINED_IMPORT_CEILING_BYTES` ("one tab-wall
//! (~4 GB) minus the document"), `SIZE_WARNING_THRESHOLD_BYTES` ("the point
//! where the WASM tab's wall is in sight"),
//! [`TessCache::DISPLAY_BYTE_BUDGET`] ("wasm32's practical tab ceiling
//! ~2–3.5 GB") and [`History::DEFAULT_CAPACITY`] (whose byte cost is
//! platform-dependent and already measured by
//! [`History::heightfield_bytes`]). `TOOL-503` added the ring's
//! whole-snapshot gate ([`History::DEFAULT_SNAPSHOT_BYTE_BUDGET`], the
//! measure [`History::snapshot_bytes`]) to the same derivation. Any one of
//! them edited alone drifts from the others — and the wasm refusal sentence
//! cites numbers *derived* from these constants, so a drifted pair would put
//! a ceiling in the user's message that the code no longer enforces. One
//! constructor owns the assumption; the reads below derive from it.
//!
//! # What this type is not
//!
//! **Constants only — no detection, no `cfg`, no boundary type.** A platform
//! detected in the browser crosses the JS/WASM boundary as a *value* at
//! session construction (invariant 1); this type is that value's kernel
//! home, and [`PlatformBudget::wasm32_default`] is its sole inhabitant
//! today. It does not replace the associated constants
//! ([`TessCache::DISPLAY_BYTE_BUDGET`], [`History::DEFAULT_CAPACITY`],
//! [`History::DEFAULT_SNAPSHOT_BYTE_BUDGET`], `RETAINED_IMPORT_CEILING_BYTES`,
//! `SIZE_WARNING_THRESHOLD_BYTES`): those
//! are what `TessCache::new`/`History::new` read — `const fn` construction
//! cannot cross-module-derive — and each reads `PlatformBudget::wasm32_default()`.
//! So the constants stay where call sites already read them, byte-identical
//! to what they were, and this type is the derivation they state.
//!
//! # The extension it leaves room for (D12)
//!
//! `from_address_space(bytes: u64)` — the constructor `TOOL-315`'s dual-build
//! column lands, selected at session construction from a runtime `memory64()`
//! probe. The type's value-set IS the decision: adding that constructor
//! touches this file's constructor set only, never `dem.rs`, `tess.rs` or
//! `history.rs` again. It is deliberately **not built** — landing it before
//! `TOOL-315`'s record exists is building the dual-build through the
//! basement, and the constructor set stays at one until the decision lands.

use crate::command::history::History;

/// The platform's byte budgets, derived from one address-space assumption.
///
/// Construct with [`PlatformBudget::wasm32_default`]; read the derived
/// ceilings through the methods. The struct holds no state: the derivation
/// is closed-form today, and a fieldless type is what keeps "the constants
/// moved and the type did not" an unrepresentable state. No `Default`: the
/// one inhabitant is named, so a call site never writes `default()` and
/// forgets which platform it meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformBudget;

impl PlatformBudget {
    /// Today's sole inhabitant: a 32-bit WASM tab.
    ///
    /// The 4 GiB linear-memory wall every derived number cites — the
    /// retained ceiling is "one tab-wall (~4 GB) minus the document", the
    /// display budget is sized against "wasm32's practical tab ceiling
    /// ~2–3.5 GB", and the warning threshold is "the point where the WASM
    /// tab's wall is in sight". `Default` is this constructor, spelled out
    /// so a call site never names the platform twice.
    pub const fn wasm32_default() -> Self {
        Self
    }

    /// The retained-set estimate past which an `ImportTerrain` run refuses
    /// rather than warns: **3 GiB**.
    ///
    /// One tab-wall (~4 GB) minus the document, the GPU-uncached chrome and
    /// everything else the address space already holds — so a single
    /// import's retained set fits beside a working document, and two such
    /// imports warn at the second's own estimate rather than at the tab's
    /// kill. What the retained set *contains* (grid + ~2 undo records + the
    /// f32 display set, no pick term since `TOOL-226`) is priced by
    /// [`crate::persist::retained_import_bytes`]; this is only the wall it
    /// is priced against. `dem.rs::RETAINED_IMPORT_CEILING_BYTES` reads
    /// this, and its doc citation lives there with the formula.
    pub const fn retained_import_ceiling_bytes(&self) -> u64 {
        3 * 1024 * 1024 * 1024
    }

    /// The grid-byte estimate past which an import warns — **64 MiB** — a
    /// warning, never a refusal (D88 accepted the cost): the import
    /// succeeds either way; this only arms the sentence that says what it
    /// costs. At 64 MiB a grid is two `TOOL-176`-scale tiles, and a handful
    /// of undos over them is ~0.5 GB — the point where the tab's wall is in
    /// sight. `dem.rs::SIZE_WARNING_THRESHOLD_BYTES` reads this.
    pub const fn size_warning_threshold_bytes(&self) -> u64 {
        64 * 1024 * 1024
    }

    /// The document-wide byte budget the [`TessCache`] evicts against:
    /// **384 MiB**.
    ///
    /// The Scale seat's arithmetic: against the ~2–3.5 GB practical tab
    /// ceiling, the probe-pinned stride-8 8192² live set is 544 MB of which
    /// this cache's charged half is ~168 MB, and the undo ring plus the
    /// elevation grids take the rest — so the display cache's share is ~two
    /// stride-8-scale live sets (a hysteresis orbit holds its band and its
    /// neighbours, never the whole stride ladder). The number cites
    /// `TOOL-176`'s probes and is allowed to move when they do; the *policy*
    /// is the deliverable. [`TessCache::DISPLAY_BYTE_BUDGET`] reads this.
    pub const fn tess_display_byte_budget(&self) -> u64 {
        384 * 1024 * 1024
    }

    /// How many undos [`History::new`] retains: **64**.
    ///
    /// The terrain payload is shared behind an `Arc`, so the depth is not
    /// the cost — the ring's honest bound is *distinct* grids, measured by
    /// [`History::heightfield_bytes`], and a wasm tab survives 64 of those
    /// at any grid the import ceiling above admits. [`History::DEFAULT_CAPACITY`]
    /// reads this; the full trade (the `TOOL-242` sharing argument, the
    /// measured model) is written down with the constant, and
    /// [`PlatformBudget::undo_ring_heightfield_bytes`] is the read that
    /// consumes that measurement.
    pub const fn undo_ring_capacity(&self) -> usize {
        64
    }

    /// The undo ring's retained terrain cost, **consumed from
    /// [`History::heightfield_bytes`], never re-priced**.
    ///
    /// `TOOL-242`'s measured model — distinct `Arc`-shared elevation grids
    /// across the retained records, deduped by buffer identity — is the
    /// single source of what the ring holds; this policy read is the one
    /// caller that number has here, so a future "is the ring affordable
    /// under this budget?" question compares the measured number against
    /// this type's reads rather than a second pricing written beside it.
    /// A budget type that re-derived the ring's cost from its depth would
    /// be exactly the "depth × grid" worst case `TOOL-242` deleted.
    pub fn undo_ring_heightfield_bytes(&self, history: &History) -> usize {
        history.heightfield_bytes()
    }

    /// The undo ring's whole-snapshot byte budget, past which
    /// [`History::push`] evicts oldest records: **2 GiB** (`TOOL-503`).
    ///
    /// The derivation, from `TOOL-500`'s measured profile (its brief's
    /// tables). Against the 4 GiB wasm32 linear-memory wall the retained
    /// import ceiling above prices against: the ring's whole-`Snapshot`
    /// clones were 3 691 MB of 3 782 MB live at 10k boxes and the tab died
    /// at 8 554 — but **linear memory ran 1.36× live bytes at death**
    /// (dlmalloc fragmentation from the O(N²) clone churn, unreturnable on
    /// wasm), so a budget priced at the wall's full live estimate still
    /// dies. Halving the wall prices the ring's retained clones at the
    /// point where live bytes (ring + live model + TessCache + pick + the
    /// chrome) times the measured fragmentation ratio stay under 4 GiB with
    /// margin: at the 2 GiB gate the profile's ring-plus-model live set
    /// peaks near 2.2 GB, ×1.36 ≈ 3.0 GB of linear memory — under the wall
    /// with room for the GPU-side staging the number cannot see. The
    /// import ceiling's 3 GiB stays the *single-import* wall; this is the
    /// ring's own, tighter one, exactly as `TOOL-503`'s brief states: the
    /// budget belongs here, beside the 3 GiB reasoning, not at the full
    /// 4 GiB. [`History::DEFAULT_SNAPSHOT_BYTE_BUDGET`] reads this.
    pub const fn undo_ring_snapshot_bytes(&self) -> u64 {
        2 * 1024 * 1024 * 1024
    }

    /// The undo ring's whole-snapshot cost, **consumed from
    /// [`History::snapshot_bytes`], never re-priced** (`TOOL-503`).
    ///
    /// The policy read [`PlatformBudget::undo_ring_heightfield_bytes`] is
    /// for terrain, over the measure that sees the model class terrain
    /// prices at zero: whole `Document` + `Topology` clones, grids deduped
    /// by buffer identity. The gate and any "is the ring affordable?"
    /// question compare this number against
    /// [`PlatformBudget::undo_ring_snapshot_bytes`]; a second pricing
    /// written beside it would drift exactly the way `TOOL-317` recorded.
    pub fn undo_ring_snapshot_bytes_of(&self, history: &History) -> usize {
        history.snapshot_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every derived read equals the constant it replaced — the repo's
    /// mathematical-invariant style: the type is the seam, and these are
    /// the assertions that the rewire changed nothing.
    #[test]
    fn the_derived_reads_equal_the_constants_they_replaced() {
        let budget = PlatformBudget::wasm32_default();
        assert_eq!(
            budget.retained_import_ceiling_bytes(),
            crate::persist::RETAINED_IMPORT_CEILING_BYTES,
            "the DEM retained ceiling reads the type"
        );
        assert_eq!(
            budget.size_warning_threshold_bytes(),
            crate::persist::SIZE_WARNING_THRESHOLD_BYTES,
            "the DEM warning threshold reads the type"
        );
        assert_eq!(
            budget.tess_display_byte_budget(),
            crate::kernel::tess::TessCache::DISPLAY_BYTE_BUDGET,
            "the TessCache display budget reads the type"
        );
        assert_eq!(
            budget.undo_ring_capacity(),
            History::DEFAULT_CAPACITY,
            "the undo-ring depth reads the type"
        );
        assert_eq!(
            budget.undo_ring_snapshot_bytes() as usize,
            History::DEFAULT_SNAPSHOT_BYTE_BUDGET,
            "the undo-ring whole-snapshot gate reads the type (TOOL-503)"
        );
    }

    /// The sole inhabitant constructs `const`: a `const fn` reading the
    /// type — the associated constants' whole shape — works in every
    /// context the old literals did.
    #[test]
    fn the_sole_inhabitant_is_const_constructible() {
        const BUDGET: PlatformBudget = PlatformBudget::wasm32_default();
        const CEILING: u64 = BUDGET.retained_import_ceiling_bytes();
        assert_eq!(CEILING, 3 * 1024 * 1024 * 1024);
        assert_eq!(BUDGET, PlatformBudget::wasm32_default());
    }

    /// The undo-ring read consumes, never re-prices: a ring of records over
    /// one unchanged 4×4 terrain measures that grid's elevations **once**,
    /// whether the question is asked through `History` or through the
    /// budget (TOOL-242's distinct-grids bound, observed through the policy
    /// read — a read that re-priced would charge depth-many).
    #[test]
    fn the_undo_ring_read_consumes_the_measured_model() {
        use crate::command::history::Snapshot;
        use crate::kernel::ops::terrain::build_terrain_solid;
        use crate::kernel::tol::Tolerance;
        use crate::kernel::topo::id::FeatureId;
        use crate::kernel::topo::{Heightfield, Topology};
        use crate::model::{Document, ElementClass};
        use glam::{DVec2, DVec3};

        // A 4×4 flat terrain, built the way `history.rs`'s own ring tests
        // build one: the smallest state whose topology carries a heightfield.
        let n = 4;
        let span = (n - 1) as f64;
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, n, n, vec![0.0; n * n])
            .expect("a finite grid of n>=2");
        let boundary = [
            DVec2::new(0.0, 0.0),
            DVec2::new(span, 0.0),
            DVec2::new(span, span),
            DVec2::new(0.0, span),
        ];
        let mut topology = Topology::new();
        let solid = build_terrain_solid(
            &mut topology,
            &grid,
            &boundary,
            Some(-1.0),
            FeatureId::new(1),
            &Tolerance::default(),
        )
        .expect("the terrain solid builds");
        let mut document = Document::new();
        let element = document.add_element(ElementClass::Site);
        document
            .element_mut(element)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("an authored element accepts a solid");
        let terrain = Snapshot { document, topology };
        let grid_bytes = n * n * 8;

        let mut history = History::new(&terrain);
        let budget = PlatformBudget::wasm32_default();
        assert_eq!(
            budget.undo_ring_heightfield_bytes(&history),
            history.heightfield_bytes(),
            "the policy read IS the measure"
        );
        assert_eq!(
            budget.undo_ring_heightfield_bytes(&history),
            grid_bytes,
            "one distinct grid, priced once — 16 f64 samples"
        );

        // Records over the SAME terrain add nothing: the clone shares the
        // Arc, so the ring's honest bound is distinct grids, and the budget
        // read sees exactly that — never "depth × grid".
        for _ in 0..4 {
            history.push(&terrain);
        }
        assert_eq!(
            budget.undo_ring_heightfield_bytes(&history),
            grid_bytes,
            "an unchanged terrain across five records costs one grid"
        );
    }
}
