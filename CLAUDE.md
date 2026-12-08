# rust-rsc

React Server Components written in Rust. The `rust-rsc` crate streams React's
Flight format; the `rust-rsc` npm package renders it with React's official
client. See `HANDOFF.md` for decisions, status and Flight format facts.

## Layout

- `crates/rust-rsc`: the Rust crate (builders, Flight serializer, Axum support)
- `packages/rust-rsc`: the npm package (client registry, `<ServerComponent>`)
- `compat/`: checks our output against React's own server and client
- `examples/`: runnable example apps

## Commands

- Rust tests: `cargo test --workspace --all-features`
- Lint: `cargo clippy --workspace --all-features -- -D warnings` and `cargo fmt --check`
- npm package: `cd packages/rust-rsc && npm run build`
- Compatibility suite: `cd compat && npm install && npm test`

## Code rules

### One implementation per behavior
- Each behavior lives in exactly one place. Before writing something, search
  for an existing function, type or helper that already does it, and use or
  extend that instead.
- Never write a second way to do the same thing: no parallel helpers, no
  near-copies with small differences, no "v2" next to the original. If the
  existing code doesn't fit, change it (and its callers) so one version serves
  both cases.
- Shared logic between the crate, the npm package and the examples goes in the
  library, not copied into each example.
- Constants, format strings and protocol details (row tags, content types,
  escape rules) are defined once and referenced everywhere else.

### Clean code
- Small functions that do one thing, named after what they do.
- Clear names over comments; comments explain *why*, not *what*.
- No dead code, commented-out code, unused parameters or leftover debug output.
- Handle errors explicitly. No `unwrap()`/`expect()` in library code except
  where an invariant makes failure impossible, and then say why.
- Keep the public API small. Make things `pub` only when users need them.

### Abstraction
- Abstract when there is real repetition or a clear concept, not
  speculatively. One use doesn't need a trait or a generic.
- Depend on traits and conversions (`IntoNode`, `IntoProps`, `IntoChildren`)
  rather than concrete types at API boundaries.
- Keep layers separate: building the node tree (`node.rs`), values and props
  (`value.rs`), Flight serialization (`flight.rs`) and framework integration
  (`axum.rs`). Framework-specific code never leaks into the core.

### Changes
- Every change to Flight output keeps the compat suite passing.
- New behavior comes with a test; a bug fix comes with a test that fails
  without it.
- Run tests, clippy and fmt before calling work done.
