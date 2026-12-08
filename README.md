# rust-rsc

[![CI](https://github.com/jnsdnnls/rust-rsc/actions/workflows/ci.yml/badge.svg)](https://github.com/jnsdnnls/rust-rsc/actions/workflows/ci.yml)

Write React Server Components in Rust.

A Rust backend (Axum or any other framework) streams React's *Flight* format,
and React renders it in the browser. There is no Node.js server and no JSON
API in between. Client components stay ordinary React components with state
and event handlers, and Suspense boundaries stream in as the Rust side
finishes them.

```rust
use rust_rsc::{client, el, list, props, render, suspense, RscStream};

async fn venues() -> RscStream {
    render(el("main", (), (
        el("h1", (), "Venues"),
        list(["Kasteel", "Hoeve"].map(|name| client("VenueCard", props! { key: name, name: name }))),
        suspense(el("p", (), "Loading reviews…"), async { el("p", (), "4.8 / 5") }),
    )))
}
```

```tsx
registerClientComponents({ VenueCard });
root.render(<ServerComponent url="/rsc/venues" />);
```

## Packages

| | |
| --- | --- |
| [`crates/rust-rsc`](crates/rust-rsc) | The Rust crate: builders (`el`, `client`, `suspense`, `props!`), the streaming Flight serializer and Axum support. |
| [`packages/rust-rsc`](packages/rust-rsc) | The npm package: client component registry and `<ServerComponent>`. |
| [`examples/venues`](examples/venues) | Axum + Vite example with streaming and two client components. |
| [`compat`](compat) | Checks the output against React's own Flight server and client. |

## How it differs from rari

[rari](https://rari.build) runs JavaScript components in V8 embedded in a Rust
runtime. With rust-rsc the server components themselves are Rust functions,
inside whatever Rust backend you already have.

## Compatibility

Targets React 19.3. The compat suite renders 13 cases with React's official
client, in production and development mode. Each must produce the same HTML as
React's own server, with no React warnings. 10 of them are byte-for-byte
identical to React's server output.

## Status

v0.1: elements, client components, Suspense streaming and error digests.
Planned: an `rsx!` macro, server actions, and more framework examples.

## Development

```sh
cargo test --workspace --all-features
cd packages/rust-rsc && npm install && npm run build
cd compat && npm install && npm test      # needs a POSIX shell
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this project by you, as defined in the Apache-2.0 license,
shall be dual licensed as above, without any additional terms or conditions.
