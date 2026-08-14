//! `Drape` — a drawn curve becomes the curve that follows the terrain under
//! it. Task `TOOL-153`: the command-layer seat of
//! [`drape_polyline`](crate::kernel::ops::drape::drape_polyline), the recorded
//! extension of `TOOL-141`'s projection seam.
//!
//! # The bridge is here and nowhere else
//!
//! `kernel/` must not depend on `model/` (the purity test enforces it), so
//! `kernel::ops::drape` takes corners and a [`Surface`] rather than a document
//! [`Polyline`] and a Site. The conversion — the curve's corners and
//! closedness in, the Site's heightfield face's surface in, and a minted
//! [`DrawnCurve`] out — lives in this file, exactly as `ExtrudeCrv` bridges a
//! `DrawnCurve` into a kernel
//! [`Profile`](crate::kernel::ops::extrude::Profile) and `Offset` bridges one
//! into a [`PlanarCurve`](crate::kernel::ops::offset::PlanarCurve). And like
//! those bridges, the result is a **plain `DrawnCurve` in the document**,
//! parented to the Site it follows so hide/show/delete of the Site takes the
//! drape with it — `TOOL-142`'s cascade, which the contours already hang on.
//!
//! # Which curve, and which Site
//!
//! - **The curve** is [`target_curve`]'s answer — the selected one when
//!   exactly one is selected, the last drawn when none is — the rule `3.11`
//!   wrote and `Offset` already reads. It is read, not copied: a second
//!   curve-consuming tool takes the rule in, it does not mint another.
//! - **The Site** is the document's one terrain element. There is no "which
//!   Site" question yet — `F9d` mints one Site per import, and the command
//!   reads *the* Site the way `Contour` reads the selected one — but the
//!   lookup is a nameable function ([`Drape::site_surface`]) rather than an
//!   inline walk, for the day a document holds two (**D12**: the extension is
//!   the `Site=` option a second Site would need, additive like every option).
//!
//! # What the kernel already guarantees, and what this file adds
//!
//! [`drape_polyline`] refuses a chain too short to have a segment, a
//! non-finite corner, a corner off the surveyed tile, and a projection the
//! surface cannot answer. Every variant's `Display` is put in front of the
//! user **unchanged** — the error text is the kernel's, deliberately, so a
//! refusal reads the same wherever it comes from. This file adds exactly the
//! command's own decisions: which curve, which Site, the parenting, and how a
//! refusal reaches the prompt.
//!
//! What it does not do: measure the terrain (no volumes, no cut/fill — that is
//! `TOOL-154`'s split z-convention, `IDEA-234`, and the drape only *reads* the
//! surface `subs` defines), build the pad or the grading boolean (the first
//! non-planar-face boolean is a phase-sized commitment the user has not
//! ordered), or ask a question — the command commits in one turn from the
//! selection it was told.

use super::extrude_crv::target_curve;
use super::{Effect, Selection, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::Answer;
use crate::kernel::ops::drape::drape_polyline;
use crate::kernel::topo::Surface;
use crate::model::{Document, DrawnCurve, DrawnCurveId, Element, ElementClass, ElementId};

/// Drops one drawn curve vertically onto the document's terrain, minting the
/// ground-following curve parented to the Site.
///
/// No question: the selection is told, the Site is read, and the command
/// commits in one turn — the answers a prompt could collect (which curve,
/// which Site) are the ones the selection and the document already hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drape {
    /// What was selected when this run started, kept as handles until commit
    /// resolves them — the way `ExtrudeCrv` keeps its own.
    selection: Vec<DrawnCurveId>,
}

impl Drape {
    /// The surface of the document's one terrain-carrying element: the first
    /// heightfield face of the first Site holding a solid that has one.
    ///
    /// Free rather than a method, and over `&Document` alone, so the lookup
    /// is testable with no tool, no runner and no app — and so the day a
    /// document holds two Sites the `Site=` option reads this rule instead of
    /// a walk inlined in `commit` (**D12**).
    ///
    /// `None` when no element carries a heightfield: the refusal is composed
    /// in `commit`, which has the words for it.
    fn site_surface(
        document: &Document,
        topology: &crate::kernel::topo::Topology,
    ) -> Option<(ElementId, Surface)> {
        for (id, element) in document.elements() {
            if element.class() != ElementClass::Site {
                continue;
            }
            let Some(surface) = Self::element_surface(element, topology) else {
                continue;
            };
            return Some((id, surface));
        }
        None
    }

    /// The surface of one element's first heightfield face, cloned — the op
    /// walks it by borrow, and the grid is the friendly case (a header plus
    /// the sample slice the clone shares the cost of).
    fn element_surface(
        element: &Element,
        topology: &crate::kernel::topo::Topology,
    ) -> Option<Surface> {
        let solid = element.solid()?;
        let solid = topology.solid(solid)?;
        for shell in solid.shells() {
            let shell = topology.shell(shell)?;
            for &face in shell.faces() {
                let face = topology.face(face)?;
                if let Surface::Heightfield(_) = face.surface() {
                    return Some(face.surface().clone());
                }
            }
        }
        None
    }
}

impl Tool for Drape {
    fn spec() -> CommandSpec {
        CommandSpec::new("Drape")
    }

    fn begin(&mut self) -> Step {
        // Nothing to ask: the curve is the selection's, the Site is the
        // document's, and both are resolved at commit against the live model
        // rather than at `begin`, which has no document to resolve against.
        Step::Commit
    }

    fn advance(&mut self, _answer: &Answer) -> Step {
        // Unreachable — `begin` commits, so no prompt is ever pending — but
        // total over the variants, for the trait's own reason: the honest
        // response to an answer this tool did not ask for is to ask again,
        // and there is nothing to ask. Committing is the only step left.
        Step::Commit
    }

    fn set_selection(&mut self, selection: Selection<'_>) {
        // The curve half only: a selected *element* is already a solid, and
        // draping one is not this command's meaning.
        self.selection = selection.curves.to_vec();
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        // Resolved here, not at `begin`: the selection is a handle that can
        // die in between, and `begin` has no document to resolve against. The
        // corners are cloned for `ExtrudeCrv`'s reason: `add_curve` takes the
        // document mutably, and a polyline's corners are a handful of points.
        let (_, curve) = target_curve(&self.selection, &workspace.state.document)?;
        let DrawnCurve::Polyline(polyline) = curve;
        let corners = polyline.points().to_vec();
        let closed = polyline.is_closed();

        let Some((site, surface)) =
            Self::site_surface(&workspace.state.document, &workspace.state.topology)
        else {
            // No Site carries a heightfield: the typed refusal the brief
            // names, in the words a user acts on — the terrain is imported
            // first, and `ImportTerrain` is the command that does it.
            return Err(ToolError::NoTerrain);
        };

        // The kernel's answer, or the kernel's refusal verbatim: the user
        // acts on "corner 2 lies outside the surveyed tile", and a second
        // wording composed here would only ever drift from the one the
        // operation states.
        let draped =
            drape_polyline(&surface, &corners, closed, &workspace.tol).map_err(ToolError::Drape)?;
        let curve = match closed {
            true => DrawnCurve::closed_polyline(draped, &workspace.tol),
            false => DrawnCurve::polyline(draped, &workspace.tol),
        }
        .map_err(ToolError::Curve)?;
        let id = workspace.state.document.add_curve(curve);
        // Parent to the Site so hide/show/delete of the Site takes the drape
        // with it — `TOOL-142`'s cascade, and the reason a draped curve is
        // not left floating when the terrain is hidden.
        workspace.state.document.set_curve_site(id, Some(site));
        Ok(Effect::Model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::kernel::ops::drape::DrapeError;
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::Heightfield;
    use crate::model::{DrawnCurveId, ElementClass};
    use glam::DVec3;

    #[derive(Debug, Default)]
    struct Bench {
        state: Snapshot,
        features: FeatureSeq,
    }

    impl Bench {
        fn workspace(&mut self) -> Workspace<'_> {
            let tol = *self.state.document.tolerance();
            Workspace {
                state: &mut self.state,
                features: &mut self.features,
                tol,
            }
        }

        /// Draw a curve through `points`, the way `Line` would.
        fn draw(&mut self, points: &[DVec3]) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::polyline(points.to_vec(), &tol).expect("a curve");
            self.state.document.add_curve(curve)
        }

        /// Mint a Site element over a flat heightfield tile at world z = 2 —
        /// the smallest terrain the drape reads.
        fn site(&mut self) -> ElementId {
            let tol = Tolerance::default();
            let grid =
                Heightfield::new(DVec3::ZERO, 1.0, 1.0, 5, 4, vec![2.0; 20]).expect("a grid");
            let boundary = vec![
                glam::DVec2::new(0.0, 0.0),
                glam::DVec2::new(4.0, 0.0),
                glam::DVec2::new(4.0, 3.0),
                glam::DVec2::new(0.0, 3.0),
            ];
            let solid = crate::kernel::ops::terrain::build_terrain_solid(
                &mut self.state.topology,
                &grid,
                &boundary,
                Some(-1.0),
                FeatureId::new(1),
                &tol,
            )
            .expect("a terrain solid");
            let site = self.state.document.add_element(ElementClass::Site);
            self.state
                .document
                .element_mut(site)
                .expect("just added")
                .set_solid(Some(solid))
                .expect("a fresh element takes a solid");
            site
        }
    }

    /// A selection holding curves and no elements — every selection this tool
    /// can act on.
    fn curves(ids: &[DrawnCurveId]) -> Selection<'_> {
        Selection {
            curves: ids,
            elements: &[],
        }
    }

    /// The row's "done looks like": a flat curve draped on the flat tile
    /// comes down on it, parented to the Site, in one undo record.
    #[test]
    fn a_curve_drapes_onto_the_terrain_parented_to_the_site() {
        let mut bench = Bench::default();
        let curve = bench.draw(&[DVec3::new(1.0, 1.0, 0.0), DVec3::new(3.0, 2.0, 0.0)]);
        let site = bench.site();
        let mut tool = Drape::default();
        tool.set_selection(curves(&[curve]));
        let effect = tool
            .commit(&mut bench.workspace())
            .expect("a flat curve over the tile drapes");
        assert_eq!(effect, Effect::Model);

        // The minted curve is the document's last, on the tile's z, parented
        // to the Site.
        let (id, draped) = bench.state.document.curves().last().expect("a drape");
        let DrawnCurve::Polyline(line) = draped;
        for p in line.points() {
            assert!(
                (p.z - 2.0).abs() < 1.0e-9,
                "{p:?} lies on the flat tile at z = 2"
            );
        }
        assert_eq!(
            bench.state.document.curve_site(id),
            Some(site),
            "the drape is parented to the Site it follows"
        );
    }

    /// The command is one turn: `begin` commits, so a run is start-then-done,
    /// with the selection the only input.
    #[test]
    fn the_command_commits_in_one_turn() {
        let mut tool = Drape::default();
        assert!(matches!(tool.begin(), Step::Commit));
    }

    /// Every refusal names its cause and builds nothing: no curve drawn, a
    /// curve that leaves the tile — and the document is byte-identical after.
    #[test]
    fn every_refusal_names_its_cause_and_builds_nothing() {
        // No curve at all: `target_curve`'s own refusal.
        let mut bench = Bench::default();
        let _site = bench.site();
        let mut tool = Drape::default();
        let before = format!("{:?}", bench.state.document);
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("no curve drawn refuses");
        assert!(matches!(error, ToolError::NoCurveDrawn));
        assert_eq!(format!("{:?}", bench.state.document), before);

        // A curve off the tile: the kernel's `OutsideGrid`, verbatim.
        let mut bench = Bench::default();
        let curve = bench.draw(&[DVec3::new(1.0, 1.0, 0.0), DVec3::new(9.0, 1.0, 0.0)]);
        let _site = bench.site();
        let mut tool = Drape::default();
        tool.set_selection(curves(&[curve]));
        let before = format!("{:?}", bench.state.document);
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("off the tile refuses");
        match error {
            ToolError::Drape(DrapeError::OutsideGrid { corner, .. }) => {
                assert_eq!(corner, 1, "the second corner left the tile");
            }
            other => panic!("expected OutsideGrid, got {other:?}"),
        }
        assert_eq!(
            format!("{:?}", bench.state.document),
            before,
            "a refused drape mints nothing"
        );
    }
}
