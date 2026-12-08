//! Writes one Flight payload (`.rsc`) and one server-rendered HTML page
//! (`.html`) per test case into a folder, so the Node-based compatibility
//! suite in `compat/` can check them against React's own client and server.
//!
//! The same cases are written in JSX in `compat/reference.mjs` and rendered
//! with React's own server. Keep both lists in sync.
//!
//! Run: `cargo run -p rust-rsc --example compat_fixtures -- compat/out/rust [--dev]`

use std::time::Duration;

use rust_rsc::{
    client, client_with_children, el, fragment, lazy, list, props, render_html_to_string,
    render_to_string_with, suspense, text, HtmlShell, Node, RenderError, RenderOptions, Value,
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
        (
            "attributes",
            el(
                "div",
                props! {
                    className: "a",
                    style: props! { marginTop: 4, lineHeight: 1.5, "--brand": " red ", msTransform: "none", WebkitLineClamp: 2, color: "" },
                    tabIndex: 0,
                    hidden: true,
                    "data-ok": true,
                    "aria-hidden": false,
                    title: "\"q\" & <x>",
                    draggable: false,
                },
                (
                    el("label", props! { htmlFor: "i" }, "Name"),
                    el(
                        "input",
                        props! { id: "i", r#type: "checkbox", name: "n", defaultValue: "v", defaultChecked: true, disabled: false },
                        (),
                    ),
                    el("a", props! { href: "" }, "home"),
                    el("img", props! { src: "/x.png", alt: "" }, ()),
                ),
            ),
        ),
        (
            "forms",
            el(
                "form",
                (),
                (
                    el("textarea", props! { defaultValue: "\nhello" }, ()),
                    el(
                        "select",
                        props! { defaultValue: "b" },
                        (
                            el("option", props! { value: "a" }, "A"),
                            el("option", (), "b"),
                        ),
                    ),
                    el("pre", (), "\nline"),
                ),
            ),
        ),
        (
            "svg-table",
            fragment((
                el(
                    "svg",
                    props! { viewBox: "0 0 10 10" },
                    el(
                        "path",
                        props! { d: "M0 0", strokeWidth: 2, fillRule: "evenodd" },
                        (),
                    ),
                ),
                el(
                    "table",
                    (),
                    el(
                        "tbody",
                        (),
                        el(
                            "tr",
                            (),
                            (el("td", (), "cell"), el("td", props! { colSpan: 2 }, 7)),
                        ),
                    ),
                ),
            )),
        ),
        (
            "texts",
            el("p", (), ("a", "b", 3, "", text("c"), fragment(("d", 4.25)))),
        ),
        (
            "head",
            fragment((
                el("title", (), "Venues"),
                el(
                    "meta",
                    props! { name: "description", content: "Find a venue" },
                    (),
                ),
                el("p", (), "body"),
            )),
        ),
        (
            "client-fallback",
            el(
                "div",
                (),
                client("Stars", props! { value: 1 }).fallback(el("span", (), "☆")),
            ),
        ),
        (
            "table-suspense",
            el(
                "table",
                (),
                el(
                    "tbody",
                    (),
                    suspense(el("tr", (), el("td", (), "…")), async {
                        sleep(10).await;
                        el("tr", (), el("td", (), "row"))
                    }),
                ),
            ),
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
    // A shell with a <head>, so hoisted elements (<title>, <meta>) are kept.
    let shell = HtmlShell::new("<head></head><!--rust-rsc-->").expect("valid shell");
    // Nodes are consumed by rendering, so build the cases once per output.
    for ((name, node), (_, again)) in cases().into_iter().zip(cases()) {
        let options = RenderOptions::new().dev(dev);
        let payload = render_to_string_with(node, options.clone()).await;
        std::fs::write(format!("{dir}/{name}.rsc"), payload).expect("write fixture");
        let html = render_html_to_string(again, &shell, options).await;
        std::fs::write(format!("{dir}/{name}.html"), html).expect("write fixture");
    }
    println!("wrote fixtures to {dir}");
}
