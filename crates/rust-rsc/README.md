# rust-rsc

React Server Components for Rust. Write your server components in Rust, and
React renders them: as server-rendered HTML that React hydrates, and as
streamed updates. No Node.js server, no JSON API in between.

`rust-rsc` turns a tree of Rust nodes into React's streaming *Flight* format,
the same format React's own server produces. The browser side is the
[`rust-rsc` npm package](https://www.npmjs.com/package/rust-rsc), which feeds
the stream into React's official client.

```rust
use rust_rsc::{client, el, list, props, render_to_string, suspense};

async fn venues_page() -> rust_rsc::Node {
    let venues = vec![("Kasteel Ter Hooie", "Gent"), ("Hoeve De Linde", "Brugge")];

    el("main", props! { className: "grid" }, [
        el("h1", (), "Venues"),
        list(venues.into_iter().map(|(name, city)| {
            // A React component from the browser bundle, with props from Rust.
            client("VenueCard", props! { key: name, name: name, city: city })
        })),
        // Streams in when the async block finishes; the rest shows straight away.
        suspense(el("p", (), "Loading reviews…"), async {
            el("p", (), "4.8 / 5 from 212 couples")
        }),
    ])
}

# tokio_test(async {
let payload = render_to_string(venues_page().await).await;
assert!(payload.contains("VenueCard"));
# });
# fn tokio_test(f: impl std::future::Future<Output = ()>) {
#     futures_executor(f)
# }
# fn futures_executor(f: impl std::future::Future<Output = ()>) {
#     let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
#     rt.block_on(f)
# }
```

With the `axum` feature, a rendered stream is a response:

```rust,ignore
async fn page() -> rust_rsc::RscStream {
    rust_rsc::render(venues_page().await)
}
```

## HTML rendering

`render_html` renders the same tree as HTML that React hydrates, written by
Rust in the format of React's own server (no JavaScript runtime). It fills an
`HtmlShell`: your `index.html` with a `<!--rust-rsc-->` marker where the page
goes. The shell and everything ready is sent first; each Suspense boundary
streams in when it resolves, together with the Flight payload React hydrates
from. `render_page` picks HTML or Flight from the request's `Accept` header,
so one route serves page loads and navigations:

```rust,ignore
use axum::{extract::State, http::{header::ACCEPT, HeaderMap}};
use rust_rsc::{render_page, HtmlShell, RenderOptions, RscStream};

async fn page(State(shell): State<HtmlShell>, headers: HeaderMap) -> RscStream {
    let accept = headers.get(ACCEPT).and_then(|value| value.to_str().ok());
    render_page(venues_page().await, &shell, accept, RenderOptions::new())
}
```

Client components render in the browser. Until their code has loaded the
page shows their fallback, which you can render on the server:
`client("SearchBox", props!{..}).fallback(el("form", ..))`.
`render_html_to_string` renders a whole page at once, for static output.

## What you can build

| Rust | Becomes in React |
| --- | --- |
| `el("div", props!{..}, children)` | `<div {...props}>{children}</div>` |
| `client("VenueCard", props!{..})` | `<VenueCard {...props} />`, rendered in the browser (in its own Suspense boundary; `.fallback(..)` sets what shows until it loads) |
| `client_with_children(name, props, children)` | a client component with server-rendered `children` |
| `suspense(fallback, async { .. })` | `<Suspense fallback={..}>` whose content streams in later |
| `lazy(async { .. })` | async content without its own boundary |
| `list(iter)` / `fragment(children)` | arrays and fragments |
| `props! { key: "a", .. }` | the React `key` |

Async blocks may return a `Result`. Errors are passed to the nearest React
error boundary with only a `digest`; the message stays on the server unless
you enable dev mode with `RenderOptions::new().dev(true)`.

## Compatibility

Tested against React 19.3 (`react-server-dom-webpack` client): every fixture
this crate produces is decoded by React's official client and compared with
the output of React's own server, and its HTML is compared with React's own
server-side rendering. See the repository's `compat/` folder.
