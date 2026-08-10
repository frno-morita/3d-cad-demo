### SETUP-2 — what was landed real, and what was not (done 2026-08-05)

The brief said "signatures only, `todo!()` bodies". Held to that for anything with
subtle semantics, and deviated where a stub would have cost parallelism for no
benefit. Three judgement calls, all recorded so they read as decisions:

1. **`Tolerance`'s constructor, accessors and defaults are real; only the six
   comparison helpers are `todo!()`.** `0.6` stores a `Tolerance` on `Document`
   and runs *in parallel* with `0.1`, so it needs to construct one. The checked
   constructor is also where the `join >= linear` invariant lives, and that is
   cheap and not `0.1`'s to re-litigate. The helpers keep their `todo!()` because
   they carry the cross-product and non-transitivity requirements that are the
   actual substance of `0.1`.
2. **`EntityId` and `FeatureId` are real and frozen** (D10), with the API kept
   deliberately tiny — `new` / `index` / `generation`. A smaller frozen surface
   constrains `0.4` less. It is a dumb `(u32, u32)` pair with no allocation or
   recycling policy, so the arena owns those decisions. Typed ids, if wanted, go
   in as newtypes (`struct VertexId(EntityId)`) — purely additive, no change here.
3. **`PersistentName` was deliberately *not* stubbed.** A contract stub exists to
   unblock parallel work, and nothing runs in parallel against it: its only
   consumer is `0.4`, which already depends on `0.3` and so gets the real type.
   Freezing a guessed role taxonomy would constrain `0.3`'s design and buy zero
   parallelism. `0.3` owns the file and adds it. This absence is intentional.

**Note for `0.1`:** `0.6` compiles against the `tol.rs` signatures *concurrently*
with you. Extend freely, but changing the shape of `Tolerance::new` (currently
`-> Option<Self>`) or the accessors will break `0.6` mid-flight. If you want a
richer error type, coordinate rather than just changing it.

**Tooling finding worth keeping:** `todo!()` does **not** suppress
`unused_variables`, and private fields that are never read trip `dead_code` —
both are hard errors under `clippy -D warnings`. So a signatures-only stub either
prefixes parameters with `_` (which destroys them as documentation) or scopes an
`#[allow(unused_variables)]`. `tol.rs` puts the unimplemented helpers in their own
`impl` block with the allow attached to just that block, so the names survive as
contract and the attribute disappears with the last `todo!()`.

