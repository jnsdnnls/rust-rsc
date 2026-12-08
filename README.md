# rust-rsc

[![CI](https://github.com/jnsdnnls/rust-rsc/actions/workflows/ci.yml/badge.svg)](https://github.com/jnsdnnls/rust-rsc/actions/workflows/ci.yml)

Write React Server Components in Rust.

A Rust backend (Axum or any other framework) renders the page as HTML that
React hydrates, and streams React's *Flight* format for navigations. There is
no Node.js server and no JSON API in between. Client components stay ordinary
React components with state and event handlers, and Suspense boundaries stream
in as the Rust side finishes them.

```rust
use rust_rsc::{client, el, list, props, render_page, suspense, HtmlShell, RenderOptions, RscStream};

// `shell` is your index.html with <!--rust-rsc--> where the page goes.
async fn venues(shell: HtmlShell, accept: Option<&str>) -> RscStream {
    let page = el("main", (), (
        el("title", (), "Venues"),
        el("h1", (), "Venues"),
        list(["Kasteel", "Hoeve"].map(|name| client("FavoriteButton", props! { key: name, name: name }))),
        suspense(el("p", (), "Loading reviews…"), async { el("p", (), "4.8 / 5") }),
    ));
    // HTML on a page load, Flight when the browser navigates.
    render_page(page, &shell, accept, RenderOptions::new())
}
```

```tsx
registerClientComponents({ FavoriteButton });
startServerApp(document.getElementById('root')!);
```

## Server-side rendering

The HTML is written by Rust in the exact format React's own server (Fizz)
produces, so React hydrates it without a JavaScript runtime on the server.
The page is usable before any JavaScript loads: server components are plain
HTML and streamed boundaries reveal themselves with React's small inline
script. Client components render in the browser; until their code has loaded
the page shows their fallback, which you can render from Rust with
`client(..).fallback(..)`. To render only Flight into an existing React app,
use `render` and `<ServerComponent>` instead.

Differences from React's server: no `<link rel="preload">` hints for images,
and `<title>`, `<meta>` and `<link>` move into `<head>` when they are in the
first part of the page; inside content that streams in later, React adds them
when it hydrates.

## Packages

| | |
| --- | --- |
| [`crates/rust-rsc`](crates/rust-rsc) | The Rust crate: builders (`el`, `client`, `suspense`, `props!`), the streaming Flight and HTML renderers and Axum support. |
| [`packages/rust-rsc`](packages/rust-rsc) | The npm package: client component registry, hydration (`startServerApp`), navigation and `<ServerComponent>`. |
| [`examples/venues`](examples/venues) | Axum + Vite example: server-rendered HTML, streaming, navigation and two client components. |
| [`compat`](compat) | Checks the Flight and HTML output against React's own server and client. |

## How it differs from rari

[rari](https://rari.build) runs JavaScript components in V8 embedded in a Rust
runtime. With rust-rsc the server components themselves are Rust functions,
inside whatever Rust backend you already have.

## Compatibility

Targets React 19.3. The compat suite renders 20 cases with React's official
client, in production and development mode. Each must produce the same HTML as
React's own server, with no React warnings; 16 of the Flight payloads are
byte-for-byte identical. The HTML rendered by Rust is compared with React's
own server-side rendering of the same payload: all 20 are identical.

## Status

v0.1: elements, client components, Suspense streaming, error digests and
server-side HTML rendering with hydration.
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
