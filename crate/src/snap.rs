//! Object snaps and drawing constraints.
//!
//! Candidates come from topology, not from a mesh: arc centres, quadrants and
//! tangents are derived **exactly** from `Arc`. Ranking is Rhino's — snap-kind
//! priority first, then pixel distance, so `End` beats `Near` at equal distance.
