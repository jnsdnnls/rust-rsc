//! Server-side HTML. Fully resolved markup is compared with React's own
//! server renderer in the `compat/` suite; these tests cover streaming, which
//! the suite can't: what goes into each chunk, and in which order.

use std::time::Duration;

use futures::StreamExt;
use rust_rsc::{
    el, props, render_html, render_page, suspense, HtmlShell, Node, RenderError, RenderOptions,
    RscStream,
};

const SHELL: &str = "<html><head><title>App</title></head><body><div id=\"root\"><!--rust-rsc--></div></body></html>";

fn shell() -> HtmlShell {
    HtmlShell::new(SHELL).expect("valid shell")
}

async fn chunks(stream: RscStream) -> Vec<String> {
    stream
        .map(|chunk| String::from_utf8(chunk.to_vec()).expect("UTF-8"))
        .collect()
        .await
}

fn flight_script(row: &str) -> String {
    format!("<script>(self.__rust_rsc=self.__rust_rsc||[]).push({row})</script>")
}

async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test]
async fn shell_streams_first_then_each_boundary() {
    let node = el(
        "main",
        (),
        suspense("loading", async {
            sleep(20).await;
            el("p", (), "done")
        }),
    );
    let chunks = chunks(render_html(node, &shell(), RenderOptions::new())).await;
    assert_eq!(chunks.len(), 3, "{chunks:#?}");

    // The shell: the boundary shows its fallback, marked as still loading.
    assert_eq!(
        chunks[0],
        format!(
            "<html><head><title>App</title></head><body><div id=\"root\"><main><!--$?--><template id=\"B:0\"></template>loading<!--/$--></main></div>{}",
            flight_script(r#""1:\"$Sreact.suspense\"\n0:[\"$\",\"main\",null,{\"children\":[\"$\",\"$1\",null,{\"fallback\":\"loading\",\"children\":\"$L2\"}]}]\n""#)
        )
    );

    // The content, hidden, then React's script that swaps it in.
    assert!(
        chunks[1].starts_with("<div hidden id=\"S:0\"><p>done</p></div><script>$RB=[];"),
        "{}",
        chunks[1]
    );
    assert!(chunks[1].ends_with(&format!(
        "$RC(\"B:0\",\"S:0\")</script>{}",
        flight_script(r#""2:[\"$\",\"p\",null,{\"children\":\"done\"}]\n""#)
    )));

    assert_eq!(chunks[2], "</body></html>");
}

#[tokio::test]
async fn reveal_script_is_sent_once() {
    let node = el(
        "main",
        (),
        [
            suspense("a…", async {
                sleep(10).await;
                "a"
            }),
            suspense("b…", async {
                sleep(30).await;
                "b"
            }),
        ],
    );
    let html = render_html(node, &shell(), RenderOptions::new())
        .into_string()
        .await;
    assert_eq!(html.matches("$RC=function").count(), 1);
    assert!(html.contains("$RC(\"B:0\",\"S:0\")"));
    assert!(html.contains("$RC(\"B:1\",\"S:1\")"));
}

#[tokio::test]
async fn static_render_inlines_every_boundary() {
    // `render_html_to_string` waits for everything, so no boundary needs
    // streaming or scripts.
    let node = suspense("…", async { "now" });
    let html = rust_rsc::render_html_to_string(node, &shell(), RenderOptions::new()).await;
    assert!(
        html.contains("<div id=\"root\"><!--$-->now<!--/$--></div>"),
        "{html}"
    );
    assert!(!html.contains("$RC"));
}

#[tokio::test]
async fn failed_boundary_switches_to_client_rendering() {
    let node = el(
        "main",
        (),
        suspense("fallback", async {
            sleep(10).await;
            Err::<Node, _>(RenderError::new("db down").with_digest("my-digest"))
        }),
    );
    let html = render_html(node, &shell(), RenderOptions::new())
        .into_string()
        .await;
    assert!(html.contains("<!--$?--><template id=\"B:0\"></template>fallback<!--/$-->"));
    assert!(
        html.contains(";$RX(\"B:0\",\"my-digest\")</script>"),
        "{html}"
    );
    assert!(!html.contains("db down"), "the message stays on the server");
}

#[tokio::test]
async fn streamed_rows_in_tables_use_table_containers() {
    let node = el(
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
    );
    let html = render_html(node, &shell(), RenderOptions::new())
        .into_string()
        .await;
    assert!(
        html.contains("<table hidden><tbody id=\"S:0\"><tr><td>row</td></tr></tbody></table>"),
        "{html}"
    );
}

#[tokio::test]
async fn head_elements_move_into_the_head() {
    let node = el(
        "main",
        (),
        (
            el("title", (), "Venues"),
            el(
                "meta",
                props! { name: "description", content: "Find one" },
                (),
            ),
            el("h1", (), "Venues"),
        ),
    );
    let html = render_html(node, &shell(), RenderOptions::new())
        .into_string()
        .await;
    assert!(html.starts_with(
        "<html><head><title>App</title><title>Venues</title><meta name=\"description\" content=\"Find one\"/></head><body><div id=\"root\"><main><h1>Venues</h1></main></div>"
    ), "{html}");
}

#[tokio::test]
async fn inline_payload_cannot_close_its_script() {
    let node = el("p", (), "</script><script>alert(1)</script>");
    let html = render_html(node, &shell(), RenderOptions::new())
        .into_string()
        .await;
    let scripts = html.split("<script>").skip(1).collect::<Vec<_>>();
    assert_eq!(scripts.len(), 1, "{html}");
    assert!(scripts[0].contains("\\u003c/script>\\u003cscript>alert(1)\\u003c/script>"));
}

#[tokio::test]
async fn render_page_serves_flight_to_navigations() {
    let page = || el("h1", (), "Venues");
    let flight = render_page(
        page(),
        &shell(),
        Some("text/x-component"),
        RenderOptions::new(),
    );
    assert_eq!(flight.content_type(), "text/x-component");
    let html = render_page(
        page(),
        &shell(),
        Some("text/html,*/*"),
        RenderOptions::new(),
    );
    assert_eq!(html.content_type(), "text/html; charset=utf-8");
    assert!(html.into_string().await.contains("<h1>Venues</h1>"));
}
