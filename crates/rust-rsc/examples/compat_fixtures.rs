//! Writes one Flight payload per test case into a folder, so the Node-based
//! compatibility suite in `compat/` can decode them with React's own client.
//!
//! The same cases are written in JSX in `compat/reference.mjs` and rendered
//! with React's own server. Keep both lists in sync.
//!
//! Run: `cargo run -p rust-rsc --example compat_fixtures -- compat/out/rust [--dev]`

use std::time::Duration;

use rust_rsc::{
    client, client_with_children, el, fragment, lazy, list, props, render_to_string_with, suspense,
    text, Node, RenderError, RenderOptions, Value,
};

async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

fn cases() -> Vec<(&'static str, Node)> {
    vec![
        (
            "simple",
            el(
                "main",
                props! { className: "grid" },
                (el("h1", (), "Venues"), "text $ and $$dollar"),
            ),
        ),
        (
            "client-cards",
            el(
                "div",
                (),
                [
                    client(
                        "VenueCard",
                        props! { name: "Kasteel", n: 3, ok: true, tags: vec!["a", "b"] },
                    ),
                    client(
                        "VenueCard",
                        props! { name: "Hoeve", meta: props! { city: "Gent", rating: 4.5 } },
                    ),
                ],
            ),
        ),
        (
            "keyed-list",
            el(
                "ul",
                (),
                list(["a", "b", "c"].map(|k| el("li", props! { key: k }, k.to_uppercase()))),
            ),
        ),
        (
            "suspense",
            el(
                "div",
                (),
                suspense(el("p", (), "loading"), async {
                    sleep(30).await;
                    el("p", (), "loaded")
                }),
            ),
        ),
        (
            "suspense-order",
            el(
                "div",
                (),
                [
                    suspense("A…", async {
                        sleep(120).await;
                        el("p", (), "slow")
                    }),
                    suspense("B…", async {
                        sleep(30).await;
                        el("p", (), "fast")
                    }),
                ],
            ),
        ),
        (
            "nested",
            suspense("outer…", async {
                el(
                    "section",
                    (),
                    suspense("inner…", async {
                        sleep(20).await;
                        client("Stars", props! { value: 4.5 })
                    }),
                )
            }),
        ),
        (
            "fragment",
            fragment((el("a", props! { href: "/x" }, "x"), Node::Empty, 5)),
        ),
        (
            "special-values",
            el(
                "div",
                props! { "data-x": Value::Undefined, title: "$money" },
                client(
                    "Stars",
                    props! {
                        value: f64::NAN, max: f64::INFINITY, min: -0.0,
                    },
                ),
            ),
        ),
        (
            "text-escaping",
            el(
                "div",
                (),
                (
                    text("$dollar"),
                    "line\nbreak é 😀 <script>alert(1)</script>",
                ),
            ),
        ),
        (
            "client-children",
            client_with_children(
                "VenueCard",
                props! { name: "With kids" },
                (el("b", (), "kid"), "txt"),
            ),
        ),
        (
            "error",
            el(
                "div",
                (),
                suspense(el("p", (), "fallback shown on error"), async {
                    Err::<Node, _>(RenderError::new("db down").with_digest("my-digest"))
                }),
            ),
        ),
        ("long-text", el("p", (), "y".repeat(1500))),
        (
            "lazy-root",
            lazy(async {
                sleep(10).await;
                el("div", props! { id: "root" }, "async root")
            }),
        ),
    ]
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dev = args.iter().any(|a| a == "--dev");
    let dir = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "compat/out/rust".into());
    std::fs::create_dir_all(&dir).expect("create output dir");
    for (name, node) in cases() {
        let payload = render_to_string_with(node, RenderOptions::new().dev(dev)).await;
        std::fs::write(format!("{dir}/{name}.rsc"), payload).expect("write fixture");
    }
    println!("wrote fixtures to {dir}");
}
