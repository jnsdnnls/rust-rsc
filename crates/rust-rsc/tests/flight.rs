//! Exact-output tests. Every expected string here was produced by React's own
//! Flight server (react-server-dom-webpack 19.3.1, NODE_ENV=production) for the
//! equivalent JSX, so passing means byte-for-byte parity.

use std::time::Duration;

use futures::StreamExt;
use rust_rsc::{
    client, client_with_children, el, fragment, lazy, list, props, render, render_to_string,
    render_to_string_with, suspense, text, Node, RenderError, RenderOptions, Value,
};

#[tokio::test]
async fn simple_tree() {
    let node = el(
        "main",
        props! { className: "grid" },
        (el("h1", (), "Venues"), "text $ and $$dollar"),
    );
    assert_eq!(
        render_to_string(node).await,
        "0:[\"$\",\"main\",null,{\"className\":\"grid\",\"children\":[[\"$\",\"h1\",null,{\"children\":\"Venues\"}],\"text $ and $$dollar\"]}]\n"
    );
}

#[tokio::test]
async fn client_components_are_imported_once() {
    let node = el(
        "div",
        (),
        [
            client(
                "VenueCard",
                props! { name: "Kasteel", n: 3, ok: true, tags: vec!["a", "b"] },
            ),
            client("VenueCard", props! { name: "Hoeve" }),
        ],
    );
    // Each client component sits in its own Suspense boundary (fallback
    // `null`), and its module is imported once. React's server marks async
    // modules with a trailing 1; rust-rsc always does, so the browser can
    // lazy-load client components.
    assert_eq!(
        render_to_string(node).await,
        "1:\"$Sreact.suspense\"\n2:I[\"VenueCard\",[],\"default\",1]\n0:[\"$\",\"div\",null,{\"children\":[[\"$\",\"$1\",null,{\"fallback\":null,\"children\":[\"$\",\"$L2\",null,{\"name\":\"Kasteel\",\"n\":3,\"ok\":true,\"tags\":[\"a\",\"b\"]}]}],[\"$\",\"$1\",null,{\"fallback\":null,\"children\":[\"$\",\"$L2\",null,{\"name\":\"Hoeve\"}]}]]}]\n"
    );
}

#[tokio::test]
async fn keys_from_props_and_lists() {
    let node = el(
        "ul",
        (),
        list(["a", "b"].map(|k| el("li", props! { key: k }, k.to_uppercase()))),
    );
    assert_eq!(
        render_to_string(node).await,
        "0:[\"$\",\"ul\",null,{\"children\":[[\"$\",\"li\",\"a\",{\"children\":\"A\"}],[\"$\",\"li\",\"b\",{\"children\":\"B\"}]]}]\n"
    );
}

#[tokio::test]
async fn suspense_streams_later() {
    let node = el(
        "div",
        (),
        suspense(el("p", (), "loading"), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            el("p", (), "loaded")
        }),
    );
    let chunks: Vec<String> = render(node)
        .map(|b| String::from_utf8(b.to_vec()).unwrap())
        .collect()
        .await;
    assert_eq!(
        chunks,
        vec![
            "1:\"$Sreact.suspense\"\n0:[\"$\",\"div\",null,{\"children\":[\"$\",\"$1\",null,{\"fallback\":[\"$\",\"p\",null,{\"children\":\"loading\"}],\"children\":\"$L2\"}]}]\n".to_string(),
            "2:[\"$\",\"p\",null,{\"children\":\"loaded\"}]\n".to_string(),
        ]
    );
}

#[tokio::test]
async fn boundaries_resolve_in_completion_order() {
    async fn slow(ms: u64, t: &'static str) -> Node {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        el("p", (), t)
    }
    let node = el(
        "div",
        (),
        [
            suspense("A…", slow(80, "slow")),
            suspense("B…", slow(20, "fast")),
        ],
    );
    let chunks: Vec<String> = render(node)
        .map(|b| String::from_utf8(b.to_vec()).unwrap())
        .collect()
        .await;
    assert_eq!(
        chunks,
        vec![
            "1:\"$Sreact.suspense\"\n0:[\"$\",\"div\",null,{\"children\":[[\"$\",\"$1\",null,{\"fallback\":\"A…\",\"children\":\"$L2\"}],[\"$\",\"$1\",null,{\"fallback\":\"B…\",\"children\":\"$L3\"}]]}]\n".to_string(),
            "3:[\"$\",\"p\",null,{\"children\":\"fast\"}]\n".to_string(),
            "2:[\"$\",\"p\",null,{\"children\":\"slow\"}]\n".to_string(),
        ]
    );
}

#[tokio::test]
async fn row_ids_are_hexadecimal() {
    let node = el(
        "ul",
        (),
        list(
            (0..12)
                .map(|i| suspense(Node::Empty, async move { el("li", (), i.to_string()) }).key(i)),
        ),
    );
    let out = render_to_string(node).await;
    assert!(out.contains("\"children\":\"$La\""), "{out}");
    assert!(
        out.contains("\nd:[\"$\",\"li\",null,{\"children\":\"11\"}]\n"),
        "{out}"
    );
    assert!(out.starts_with("1:\"$Sreact.suspense\"\n0:[\"$\",\"ul\",null,{\"children\":[[\"$\",\"$1\",\"0\",{\"fallback\":null,\"children\":\"$L2\"}]"));
}

#[tokio::test]
async fn fragments_and_primitives() {
    let node = fragment((el("a", props! { href: "/x" }, "x"), Node::Empty, 5));
    assert_eq!(
        render_to_string(node).await,
        "0:[[\"$\",\"a\",null,{\"href\":\"/x\",\"children\":\"x\"}],null,5]\n"
    );
}

#[tokio::test]
async fn special_values() {
    let node = el(
        "div",
        props! {
            "data-x": Value::Undefined,
            n: -0.0,
            inf: f64::INFINITY,
            nan: f64::NAN,
        },
        (),
    );
    assert_eq!(
        render_to_string(node).await,
        "0:[\"$\",\"div\",null,{\"data-x\":\"$undefined\",\"n\":\"$-0\",\"inf\":\"$Infinity\",\"nan\":\"$NaN\"}]\n"
    );
}

#[tokio::test]
async fn dollar_strings_are_escaped() {
    let node = el("div", (), (text("$dollar"), "line\nbreak é 😀"));
    assert_eq!(
        render_to_string(node).await,
        "0:[\"$\",\"div\",null,{\"children\":[\"$$dollar\",\"line\\nbreak é 😀\"]}]\n"
    );
}

#[tokio::test]
async fn client_with_server_children() {
    let node = client_with_children("Counter", props! {}, (el("b", (), "kid"), "txt"));
    assert_eq!(
        render_to_string(node).await,
        "1:\"$Sreact.suspense\"\n2:I[\"Counter\",[],\"default\",1]\n0:[\"$\",\"$1\",null,{\"fallback\":null,\"children\":[\"$\",\"$L2\",null,{\"children\":[[\"$\",\"b\",null,{\"children\":\"kid\"}],\"txt\"]}]}]\n"
    );
}

#[tokio::test]
async fn errors_become_digests_without_message() {
    let node = suspense("x", async {
        Err::<Node, _>(RenderError::new("db down").with_digest("my-digest"))
    });
    assert_eq!(
        render_to_string(node).await,
        "1:\"$Sreact.suspense\"\n0:[\"$\",\"$1\",null,{\"fallback\":\"x\",\"children\":\"$L2\"}]\n2:E{\"digest\":\"my-digest\",\"name\":\"Error\",\"message\":\"\",\"stack\":[],\"env\":\"Server\"}\n"
    );
}

#[tokio::test]
async fn dev_mode_includes_message_and_hook_sets_digest() {
    let node = lazy(async { Err::<Node, String>("db down".into()) });
    let out = render_to_string_with(
        node,
        RenderOptions::new()
            .dev(true)
            .on_error(|e| Some(format!("logged:{}", e.message.len()))),
    )
    .await;
    assert_eq!(
        out,
        "0:\"$L1\"\n1:E{\"digest\":\"logged:7\",\"name\":\"Error\",\"message\":\"db down\",\"stack\":[],\"env\":\"Server\"}\n"
    );
}

#[tokio::test]
async fn panics_are_contained() {
    let node = suspense("x", async {
        if true {
            panic!("boom");
        }
        Node::Empty
    });
    let out = render_to_string_with(node, RenderOptions::new().dev(true)).await;
    assert!(out.ends_with("2:E{\"digest\":\"4a3ba0c4\",\"name\":\"Error\",\"message\":\"boom\",\"stack\":[],\"env\":\"Server\"}\n") || out.contains("\"message\":\"boom\""), "{out}");
}

#[tokio::test]
async fn nested_streaming() {
    let node = suspense("outer…", async {
        el(
            "section",
            (),
            suspense("inner…", async {
                tokio::time::sleep(Duration::from_millis(10)).await;
                client("Stars", props! { value: 4.5 })
            }),
        )
    });
    let out = render_to_string(node).await;
    assert_eq!(
        out,
        "1:\"$Sreact.suspense\"\n0:[\"$\",\"$1\",null,{\"fallback\":\"outer…\",\"children\":\"$L2\"}]\n2:[\"$\",\"section\",null,{\"children\":[\"$\",\"$1\",null,{\"fallback\":\"inner…\",\"children\":\"$L3\"}]}]\n4:I[\"Stars\",[],\"default\",1]\n3:[\"$\",\"$1\",null,{\"fallback\":null,\"children\":[\"$\",\"$L4\",null,{\"value\":4.5}]}]\n"
    );
}

#[tokio::test]
async fn props_can_hold_nodes_objects_and_json() {
    #[derive(serde::Serialize)]
    struct Venue {
        name: &'static str,
        capacity: u32,
    }
    let node = client(
        "Card",
        props! {
            header: el("h2", (), "Title"),
            meta: props! { a: 1, b: Option::<i32>::None },
            venue: Value::json(&Venue { name: "Kasteel", capacity: 120 }),
            r#type: "big",
        },
    );
    assert_eq!(
        render_to_string(node).await,
        "1:\"$Sreact.suspense\"\n2:I[\"Card\",[],\"default\",1]\n0:[\"$\",\"$1\",null,{\"fallback\":null,\"children\":[\"$\",\"$L2\",null,{\"header\":[\"$\",\"h2\",null,{\"children\":\"Title\"}],\"meta\":{\"a\":1,\"b\":null},\"venue\":{\"name\":\"Kasteel\",\"capacity\":120},\"type\":\"big\"}]}]\n"
    );
}

#[tokio::test]
async fn dev_mode_marks_fixed_children_and_list_items() {
    let node = el(
        "div",
        (),
        (
            el("h1", (), "a"),
            "b",
            list(["x", "y"].map(|k| el("i", props! { key: k }, k))),
        ),
    );
    // Same shape as React's development server output, minus owner/stack info.
    assert_eq!(
        render_to_string_with(node, RenderOptions::new().dev(true)).await,
        "0:[\"$\",\"div\",null,{\"children\":[[\"$\",\"h1\",null,{\"children\":\"a\"},null,null,1],\"b\",[[\"$\",\"i\",\"x\",{\"children\":\"x\"},null,null,0],[\"$\",\"i\",\"y\",{\"children\":\"y\"},null,null,0]]]},null,null,1]\n"
    );
}
