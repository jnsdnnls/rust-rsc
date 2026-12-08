# rust-rsc

React Server Components for Rust. Write your server components in Rust, and
React renders them in the browser — no Node.js server, no JSON API in between.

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

## What you can build

| Rust | Becomes in React |
| --- | --- |
| `el("div", props!{..}, children)` | `<div {...props}>{children}</div>` |
| `client("VenueCard", props!{..})` | `<VenueCard {...props} />`, rendered in the browser |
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
the output of React's own server. See the repository's `compat/` folder.
