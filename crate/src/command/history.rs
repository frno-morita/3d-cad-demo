//! Undo/redo. Rhino semantics: **one record per completed command**, held as
//! coarse `Document` snapshots in a capped ring buffer.
