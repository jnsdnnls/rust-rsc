//! Server-side HTML for the first page load.
//!
//! The markup is what React's own server renderer (`react-dom/server`, "Fizz")
//! writes for the same tree, so React's client can hydrate it instead of
//! rendering it again. The rules here are ported from React 19.3:
//!
//! * Suspense boundaries are wrapped in comments: `<!--$-->` (complete),
//!   `<!--$?-->` + `<template id>` (still loading), `<!--$!-->` (render on
//!   the client), each closed by `<!--/$-->`.
//! * A boundary that finishes after the shell was sent streams in as a hidden
//!   `<div>` plus a `$RC(...)` script that swaps it in (React's own script).
//! * Client components can't render on the server: their boundary is marked
//!   `<!--$!-->` with a special digest and the browser renders it.
//! * Adjacent text nodes are separated by `<!-- -->` so they hydrate as
//!   separate nodes.
//!
//! The Flight payload is inlined in `<script>` tags, so the browser hydrates
//! from it instead of fetching it again.

use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::sync::Arc;

use crate::flight::FlightWriter;
use crate::node::{Element, ElementType, LazyFuture, LazyState, Node, RenderError, SuspenseNode};
use crate::render::Encoder;
use crate::value::{Props, Value};

pub(crate) const HTML_CONTENT_TYPE: &str = "text/html; charset=utf-8";

/// Where the rendered markup goes in the shell.
const MARKER: &str = "<!--rust-rsc-->";

/// Digest of boundaries that only the browser can render (client components).
/// The npm package ignores hydration errors with this digest.
/// Keep in sync with `packages/rust-rsc/src/app.ts`.
const CLIENT_ONLY_DIGEST: &str = "rust-rsc:client";

/// Global array the inline scripts push Flight chunks into.
/// Keep in sync with `packages/rust-rsc/src/app.ts`.
const FLIGHT_GLOBAL: &str = "__rust_rsc";

/// React's script that reveals a streamed boundary (`$RC`), from
/// `react-dom/server` 19.3 (MIT license).
const COMPLETE_BOUNDARY_RUNTIME: &str = "$RB=[];$RV=function(a){$RT=performance.now();for(var b=0;b<a.length;b+=2){var c=a[b],e=a[b+1];null!==e.parentNode&&e.parentNode.removeChild(e);var f=c.parentNode;if(f){var g=c.previousSibling,h=0;do{if(c&&8===c.nodeType){var d=c.data;if(\"/$\"===d||\"/&\"===d)if(0===h)break;else h--;else\"$\"!==d&&\"$?\"!==d&&\"$~\"!==d&&\"$!\"!==d&&\"&\"!==d||h++}d=c.nextSibling;f.removeChild(c);c=d}while(c);for(;e.firstChild;)f.insertBefore(e.firstChild,c);g.data=\"$\";g._reactRetry&&requestAnimationFrame(g._reactRetry)}}a.length=0};\n$RC=function(a,b){if(b=document.getElementById(b))(a=document.getElementById(a))?(a.previousSibling.data=\"$~\",$RB.push(a,b),2===$RB.length&&(\"number\"!==typeof $RT?requestAnimationFrame($RV.bind(null,$RB)):(a=performance.now(),setTimeout($RV.bind(null,$RB),2300>a&&2E3<a?2300-a:$RT+300-a)))):b.parentNode.removeChild(b)};";

/// React's script that switches a streamed boundary to client rendering
/// (`$RX`), from `react-dom/server` 19.3 (MIT license).
const CLIENT_RENDER_RUNTIME: &str = "$RX=function(b,c,d,e,f){var a=document.getElementById(b);a&&(b=a.previousSibling,b.data=\"$!\",a=a.dataset,null!=c&&(a.dgst=c),d&&(a.msg=d),e&&(a.stck=e),f&&(a.cstck=f),b._reactRetry&&b._reactRetry())};";

// ---- shell -----------------------------------------------------------------

/// The HTML page the rendered markup is placed into: usually your
/// `index.html`, with a `<!--rust-rsc-->` marker inside the root element.
///
/// ```
/// use rust_rsc::HtmlShell;
///
/// let shell = HtmlShell::new(r#"<!doctype html>
/// <html>
///   <head><script type="module" src="/main.js"></script></head>
///   <body><div id="root"><!--rust-rsc--></div></body>
/// </html>"#).unwrap();
/// ```
///
/// `<title>`, `<meta>` and `<link>` elements rendered by your components go
/// at the end of the shell's `<head>`. Rendered HTML streams in before
/// `</body>`. Parse the shell once at startup; cloning it is cheap.
#[derive(Clone, Debug)]
pub struct HtmlShell(Arc<ShellParts>);

#[derive(Debug)]
struct ShellParts {
    /// Up to (not including) `</head>`.
    head: String,
    /// Whether `head` ends at a `</head>`, so hoisted elements can go there.
    has_head: bool,
    /// From `</head>` to the marker.
    body_start: String,
    /// From the marker to `</body>`.
    body_end: String,
    /// `</body>` and everything after it.
    tail: String,
}

impl HtmlShell {
    /// Parse a shell. Fails if it has no `<!--rust-rsc-->` marker.
    pub fn new(template: &str) -> Result<Self, ShellError> {
        let (before, after) = template.split_once(MARKER).ok_or(ShellError(()))?;
        let (head, body_start, has_head) = match before.rfind("</head>") {
            Some(i) => (&before[..i], &before[i..], true),
            None => (before, "", false),
        };
        let (body_end, tail) = match after.rfind("</body>") {
            Some(i) => after.split_at(i),
            None => (after, ""),
        };
        Ok(Self(Arc::new(ShellParts {
            head: head.to_string(),
            has_head,
            body_start: body_start.to_string(),
            body_end: body_end.to_string(),
            tail: tail.to_string(),
        })))
    }
}

/// The error returned by [`HtmlShell::new`] when the shell has no marker.
#[derive(Debug)]
pub struct ShellError(());

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the HTML shell has no {MARKER} marker")
    }
}

impl std::error::Error for ShellError {}

// ---- encoder ---------------------------------------------------------------

/// Encodes a render as an HTML page with the Flight payload inlined.
pub(crate) struct HtmlEncoder {
    flight: FlightWriter,
    shell: HtmlShell,
    /// Write the shell as soon as it is ready and stream boundaries after it.
    /// When `false`, everything is written at the end, fully resolved.
    streaming: bool,
    /// The root node, until the shell has been written.
    root: Option<Node>,
    /// Lazy rows that finished, by row id. Taken out when written.
    rows: HashMap<u32, Row>,
    /// Boundaries written as "loading" whose content hasn't been sent yet.
    boundaries: Vec<PendingBoundary>,
    /// Inline Flight scripts not written yet (they wait for the shell).
    flight_scripts: String,
    next_boundary: u32,
    sent_complete_runtime: bool,
    sent_client_render_runtime: bool,
}

enum Row {
    Ready(Node),
    Failed(Failure),
}

#[derive(Clone)]
struct Failure {
    digest: String,
    /// Only in dev mode.
    message: Option<String>,
}

impl Failure {
    fn client_only() -> Self {
        Self {
            digest: CLIENT_ONLY_DIGEST.to_string(),
            message: None,
        }
    }
}

struct PendingBoundary {
    id: u32,
    content: Node,
    cx: Cx,
}

/// Whether a subtree can be written now. Suspense boundaries inside it don't
/// count: they can always be written, as "loading" if needed.
enum Status {
    Ready,
    Waiting,
    Failed(Failure),
}

impl HtmlEncoder {
    pub(crate) fn new(flight: FlightWriter, shell: HtmlShell, streaming: bool) -> Self {
        Self {
            flight,
            shell,
            streaming,
            root: None,
            rows: HashMap::new(),
            boundaries: Vec::new(),
            flight_scripts: String::new(),
            next_boundary: 0,
            sent_complete_runtime: false,
            sent_client_render_runtime: false,
        }
    }

    fn push_flight(&mut self, chunk: &str) {
        let _ = write!(
            self.flight_scripts,
            "<script>(self.{FLIGHT_GLOBAL}=self.{FLIGHT_GLOBAL}||[]).push({})</script>",
            script_string(chunk)
        );
    }

    fn flush(&mut self) -> String {
        if self.streaming {
            self.write_ready()
        } else {
            String::new()
        }
    }

    /// Write the shell if it is ready, then every boundary that finished.
    fn write_ready(&mut self) -> String {
        let mut out = String::new();
        if let Some(root) = self.root.take() {
            match self.status(&root) {
                Status::Waiting => {
                    self.root = Some(root);
                    return out;
                }
                status => self.write_shell(&mut out, root, status),
            }
        }
        for boundary in std::mem::take(&mut self.boundaries) {
            match self.status(&boundary.content) {
                Status::Waiting => self.boundaries.push(boundary),
                Status::Ready => self.write_segment(&mut out, boundary),
                Status::Failed(failure) => {
                    self.write_client_render(&mut out, boundary.id, &failure)
                }
            }
        }
        out.push_str(&std::mem::take(&mut self.flight_scripts));
        out
    }

    fn write_shell(&mut self, out: &mut String, root: Node, status: Status) {
        let shell = Arc::clone(&self.shell.0);
        let mut body = Out::shell();
        // A shell that failed (an error outside any Suspense boundary) is
        // left empty: React reports the error and renders it in the browser.
        if let Status::Ready = status {
            self.write_node(&mut body, root, &Cx::root());
        }
        out.push_str(&shell.head);
        if shell.has_head {
            out.push_str(&body.head.unwrap_or_default());
        }
        out.push_str(&shell.body_start);
        out.push_str(&body.html);
        out.push_str(&shell.body_end);
    }

    /// A boundary that finished after the shell: its content in a hidden
    /// container, then React's script that moves it into place.
    fn write_segment(&mut self, out: &mut String, boundary: PendingBoundary) {
        let PendingBoundary { id, content, cx } = boundary;
        let (open, close) = cx.mode.segment_wrapper();
        let mut body = Out::segment();
        self.write_node(&mut body, content, &cx);
        let _ = write!(out, "{open}S:{id:x}\">{}{close}<script>", body.html);
        if !self.sent_complete_runtime {
            self.sent_complete_runtime = true;
            out.push_str(COMPLETE_BOUNDARY_RUNTIME);
        }
        let _ = write!(out, "$RC(\"B:{id:x}\",\"S:{id:x}\")</script>");
    }

    fn write_client_render(&mut self, out: &mut String, id: u32, failure: &Failure) {
        out.push_str("<script>");
        if !self.sent_client_render_runtime {
            self.sent_client_render_runtime = true;
            out.push_str(CLIENT_RENDER_RUNTIME);
            out.push(';');
        }
        let _ = write!(out, "$RX(\"B:{id:x}\",{}", script_string(&failure.digest));
        if let Some(message) = &failure.message {
            let _ = write!(out, ",{}", script_string(message));
        }
        out.push_str(")</script>");
    }

    // ---- readiness ----

    fn status(&self, node: &Node) -> Status {
        match node {
            Node::Empty | Node::Text(_) | Node::Number(_) => Status::Ready,
            Node::Fragment(nodes) | Node::List(nodes) => self.status_all(nodes),
            Node::Element(element) => match &element.kind {
                ElementType::Client(_) => Status::Failed(Failure::client_only()),
                ElementType::Host(tag) if !is_valid_tag(tag) => Status::Failed(Failure {
                    digest: "rust-rsc:invalid-tag".to_string(),
                    message: Some(format!("invalid tag name: {tag:?}")),
                }),
                ElementType::Host(_) => match element.props.get("children") {
                    Some(Value::Node(child)) if element.children.is_empty() => self.status(child),
                    _ => self.status_all(&element.children),
                },
            },
            // The fallback is written with the parent; the content is the
            // boundary's own business.
            Node::Suspense(boundary) => self.status(&boundary.fallback),
            Node::Lazy(lazy) => match &lazy.0 {
                LazyState::Scheduled(id) => match self.rows.get(id) {
                    None => Status::Waiting,
                    Some(Row::Ready(node)) => self.status(node),
                    Some(Row::Failed(failure)) => Status::Failed(failure.clone()),
                },
                LazyState::Future(_) => Status::Waiting,
            },
        }
    }

    fn status_all(&self, nodes: &[Node]) -> Status {
        let mut waiting = false;
        for node in nodes {
            match self.status(node) {
                Status::Failed(failure) => return Status::Failed(failure),
                Status::Waiting => waiting = true,
                Status::Ready => {}
            }
        }
        if waiting {
            Status::Waiting
        } else {
            Status::Ready
        }
    }

    // ---- writing ----

    /// Write a node whose [`status`](Self::status) is `Ready`.
    fn write_node(&mut self, out: &mut Out, node: Node, cx: &Cx) {
        match node {
            Node::Empty => {}
            Node::Text(text) => out.text(&text),
            Node::Number(n) => out.text(&js_number(n)),
            Node::Fragment(nodes) | Node::List(nodes) => {
                for node in nodes {
                    self.write_node(out, node, cx);
                }
            }
            Node::Element(element) => self.write_element(out, *element, cx),
            Node::Suspense(boundary) => self.write_boundary(out, *boundary, cx),
            Node::Lazy(lazy) => {
                if let LazyState::Scheduled(id) = lazy.0 {
                    if let Some(Row::Ready(node)) = self.rows.remove(&id) {
                        self.write_node(out, node, cx);
                    }
                }
            }
        }
    }

    fn write_boundary(&mut self, out: &mut Out, boundary: SuspenseNode, cx: &Cx) {
        let SuspenseNode {
            fallback, content, ..
        } = boundary;
        match self.status(&content) {
            Status::Ready => {
                out.raw("<!--$-->");
                self.write_node(out, content, cx);
                out.raw("<!--/$-->");
            }
            Status::Failed(failure) => {
                out.raw("<!--$!--><template data-dgst=\"");
                escape_into(&mut out.html, &failure.digest);
                out.html.push('"');
                if let Some(message) = &failure.message {
                    out.html.push_str(" data-msg=\"");
                    escape_into(&mut out.html, message);
                    out.html.push('"');
                }
                out.raw("></template>");
                self.write_node(out, fallback, cx);
                out.raw("<!--/$-->");
            }
            Status::Waiting => {
                let id = self.next_boundary;
                self.next_boundary += 1;
                out.raw(&format!("<!--$?--><template id=\"B:{id:x}\"></template>"));
                self.write_node(out, fallback, cx);
                out.raw("<!--/$-->");
                self.boundaries.push(PendingBoundary {
                    id,
                    content,
                    cx: cx.clone(),
                });
            }
        }
    }

    fn write_element(&mut self, out: &mut Out, element: Element, cx: &Cx) {
        let Element {
            kind,
            mut props,
            mut children,
            ..
        } = element;
        let ElementType::Host(tag) = kind else {
            return; // client components never have status `Ready`
        };
        match props.remove("children") {
            Some(value) if children.is_empty() => children.extend(value_into_node(value)),
            _ => {}
        }
        if cx.is_hoistable(&tag, &props) {
            // `<title>`, `<meta>` and `<link>` go into `<head>`, like in React.
            // Outside the shell `<head>` is already sent; React adds them in
            // the browser instead.
            if out.head.is_some() {
                let mut hoisted = Out::segment();
                self.write_tag(&mut hoisted, &tag, &props, children, cx);
                if let Some(head) = &mut out.head {
                    head.push_str(&hoisted.html);
                }
            }
            return;
        }
        self.write_tag(out, &tag, &props, children, cx);
    }

    fn write_tag(&mut self, out: &mut Out, tag: &str, props: &Props, children: Vec<Node>, cx: &Cx) {
        out.raw("<");
        out.html.push_str(tag);
        match tag {
            "input" => write_input_attributes(&mut out.html, props),
            "select" => write_attributes(&mut out.html, props, &["value", "defaultValue"]),
            "textarea" => write_attributes(&mut out.html, props, &["value", "defaultValue"]),
            "option" => write_option_attributes(&mut out.html, props, &children, cx),
            "a" => {
                for (name, value) in props.iter() {
                    match (name, value) {
                        ("dangerouslySetInnerHTML", _) => {}
                        ("href", Value::String(href)) if href.is_empty() => {
                            out.html.push_str(" href=\"\"");
                        }
                        _ => write_attribute(&mut out.html, name, value),
                    }
                }
            }
            _ => write_attributes(&mut out.html, props, &[]),
        }
        if is_void(tag) {
            out.raw("/>");
            return;
        }
        out.raw(">");
        let inner_html = match props.get("dangerouslySetInnerHTML") {
            Some(Value::Object(inner)) => inner.get("__html").map(js_string),
            _ => None,
        };
        match tag {
            "textarea" => {
                let value = props
                    .get("value")
                    .or_else(|| props.get("defaultValue"))
                    .filter(|v| !is_nullish(v))
                    .map(js_string)
                    .or_else(|| (!children.is_empty()).then(|| flatten_text(&children)));
                if let Some(value) = value {
                    if value.starts_with('\n') {
                        out.html.push('\n');
                    }
                    escape_into(&mut out.html, &value);
                }
            }
            "style" | "script" => {
                // Raw text: escaped only enough to keep the closing tag intact.
                let text = inner_html.unwrap_or_else(|| flatten_text(&children));
                out.html.push_str(&escape_raw_text(tag, &text));
            }
            _ => {
                if let Some(html) = inner_html {
                    if leading_newline_matters(tag) && html.starts_with('\n') {
                        out.html.push('\n');
                    }
                    out.html.push_str(&html);
                } else {
                    if leading_newline_matters(tag) {
                        if let [Node::Text(text)] = children.as_slice() {
                            if text.starts_with('\n') {
                                out.html.push('\n');
                            }
                        }
                    }
                    let child_cx = cx.child(tag, props);
                    for child in children {
                        self.write_node(out, child, &child_cx);
                    }
                }
            }
        }
        out.raw("</");
        out.html.push_str(tag);
        out.html.push('>');
    }
}

impl Encoder for HtmlEncoder {
    fn start(&mut self, mut root: Node) -> String {
        let row = self.flight.row(0, &mut root);
        self.push_flight(&row);
        self.root = Some(root);
        self.flush()
    }

    fn resolve(&mut self, id: u32, result: Result<Node, RenderError>) -> String {
        let row = match result {
            Ok(mut node) => {
                let row = self.flight.row(id, &mut node);
                self.rows.insert(id, Row::Ready(node));
                row
            }
            Err(error) => {
                let digest = self.flight.digest(&error);
                let row = self.flight.error_row(id, &error, &digest);
                let message = self.flight.options().dev.then(|| error.message.clone());
                self.rows
                    .insert(id, Row::Failed(Failure { digest, message }));
                row
            }
        };
        self.push_flight(&row);
        self.flush()
    }

    fn finish(&mut self) -> String {
        let mut out = self.write_ready();
        out.push_str(&self.shell.0.tail);
        out
    }

    fn take_pending(&mut self) -> Vec<(u32, LazyFuture)> {
        self.flight.take_pending()
    }
}

// ---- output ----------------------------------------------------------------

struct Out {
    html: String,
    /// Whether the last thing written was text (the next text needs a separator).
    last_text: bool,
    /// Elements hoisted into `<head>`; `None` once `<head>` has been sent.
    head: Option<String>,
}

impl Out {
    fn shell() -> Self {
        Self {
            html: String::new(),
            last_text: false,
            head: Some(String::new()),
        }
    }

    fn segment() -> Self {
        Self {
            html: String::new(),
            last_text: false,
            head: None,
        }
    }

    fn raw(&mut self, html: &str) {
        self.html.push_str(html);
        self.last_text = false;
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.last_text {
            self.html.push_str("<!-- -->");
        }
        escape_into(&mut self.html, text);
        self.last_text = true;
    }
}

// ---- format context ----------------------------------------------------------

/// Where in the document we are, which decides a few rendering details
/// (React's "format context").
#[derive(Clone)]
struct Cx {
    mode: Mode,
    /// The value of the enclosing `<select>`, to mark its options.
    selected: Option<Vec<String>>,
    in_noscript: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Html,
    Svg,
    MathMl,
    Table,
    TableBody,
    TableRow,
    ColGroup,
}

impl Mode {
    /// The hidden container a streamed boundary is sent in: it must be valid
    /// where the boundary is, so tables and SVG need their own.
    fn segment_wrapper(self) -> (&'static str, &'static str) {
        match self {
            Mode::Html => ("<div hidden id=\"", "</div>"),
            Mode::Svg => (
                "<svg aria-hidden=\"true\" style=\"display:none\" id=\"",
                "</svg>",
            ),
            Mode::MathMl => (
                "<math aria-hidden=\"true\" style=\"display:none\" id=\"",
                "</math>",
            ),
            Mode::Table => ("<table hidden id=\"", "</table>"),
            Mode::TableBody => ("<table hidden><tbody id=\"", "</tbody></table>"),
            Mode::TableRow => ("<table hidden><tr id=\"", "</tr></table>"),
            Mode::ColGroup => ("<table hidden><colgroup id=\"", "</colgroup></table>"),
        }
    }

    fn is_table(self) -> bool {
        matches!(
            self,
            Mode::Table | Mode::TableBody | Mode::TableRow | Mode::ColGroup
        )
    }
}

impl Cx {
    fn root() -> Self {
        Self {
            mode: Mode::Html,
            selected: None,
            in_noscript: false,
        }
    }

    fn child(&self, tag: &str, props: &Props) -> Self {
        let with_mode = |mode| Self {
            mode,
            selected: None,
            in_noscript: self.in_noscript,
        };
        match tag {
            "noscript" => Self {
                in_noscript: true,
                ..with_mode(Mode::Html)
            },
            "select" => Self {
                selected: props
                    .get("value")
                    .filter(|v| !is_nullish(v))
                    .or_else(|| props.get("defaultValue"))
                    .filter(|v| !is_nullish(v))
                    .map(|value| match value {
                        Value::Array(items) => items.iter().map(js_string).collect(),
                        value => vec![js_string(value)],
                    }),
                ..with_mode(Mode::Html)
            },
            "svg" => with_mode(Mode::Svg),
            "math" => with_mode(Mode::MathMl),
            "foreignObject" | "picture" => with_mode(Mode::Html),
            "table" => with_mode(Mode::Table),
            "thead" | "tbody" | "tfoot" => with_mode(Mode::TableBody),
            "colgroup" => with_mode(Mode::ColGroup),
            "tr" => with_mode(Mode::TableRow),
            _ if self.mode.is_table() => with_mode(Mode::Html),
            _ => self.clone(),
        }
    }

    /// React renders these into `<head>` wherever they appear.
    fn is_hoistable(&self, tag: &str, props: &Props) -> bool {
        matches!(tag, "title" | "meta" | "link")
            && matches!(self.mode, Mode::Html)
            && !self.in_noscript
            && props.get("itemProp").is_none_or(is_nullish)
    }
}

// ---- attributes --------------------------------------------------------------

/// Write all attributes except `children`, `dangerouslySetInnerHTML` and `skip`.
fn write_attributes(html: &mut String, props: &Props, skip: &[&str]) {
    for (name, value) in props.iter() {
        if name != "dangerouslySetInnerHTML" && !skip.contains(&name) {
            write_attribute(html, name, value);
        }
    }
}

/// `<input>`: like React, `name`, form attributes, `checked` and `value` come
/// last, and the `default*` props become the plain attributes.
fn write_input_attributes(html: &mut String, props: &Props) {
    const LATE: [&str; 9] = [
        "name",
        "formAction",
        "formEncType",
        "formMethod",
        "formTarget",
        "checked",
        "defaultChecked",
        "value",
        "defaultValue",
    ];
    write_attributes(html, props, &LATE);
    for name in &LATE[..5] {
        if let Some(value) = props.get(name) {
            write_attribute(html, name, value);
        }
    }
    let present = |name| props.get(name).filter(|v| !is_nullish(v));
    if let Some(checked) = present("checked").or_else(|| present("defaultChecked")) {
        if js_truthy(checked) {
            html.push_str(" checked=\"\"");
        }
    }
    if let Some(value) = present("value").or_else(|| present("defaultValue")) {
        write_attribute(html, "value", value);
    }
}

fn write_option_attributes(html: &mut String, props: &Props, children: &[Node], cx: &Cx) {
    write_attributes(html, props, &["selected"]);
    let selected = match &cx.selected {
        Some(selected) => {
            let value = props
                .get("value")
                .filter(|v| !is_nullish(v))
                .map(js_string)
                .unwrap_or_else(|| flatten_text(children));
            selected.contains(&value)
        }
        None => props.get("selected").is_some_and(js_truthy),
    };
    if selected {
        html.push_str(" selected=\"\"");
    }
}

/// One attribute, following React's `pushAttribute`.
fn write_attribute(html: &mut String, name: &str, value: &Value) {
    if is_nullish(value) || name == "children" {
        return;
    }
    match name {
        "className" => string_attribute(html, "class", value),
        "tabIndex" => string_attribute(html, "tabindex", value),
        "dir" | "role" | "viewBox" | "width" | "height" => string_attribute(html, name, value),
        "style" => style_attribute(html, value),
        "src" | "href" if matches!(value, Value::String(s) if s.is_empty()) => {}
        "src" | "href" | "action" | "formAction" => url_attribute(html, name, value),
        "xlinkHref" => url_attribute(html, "xlink:href", value),
        "defaultValue"
        | "defaultChecked"
        | "innerHTML"
        | "suppressContentEditableWarning"
        | "suppressHydrationWarning"
        | "ref" => {}
        "autoFocus" | "multiple" | "muted" => {
            boolean_attribute(html, &name.to_ascii_lowercase(), value)
        }
        "contentEditable"
        | "spellCheck"
        | "draggable"
        | "value"
        | "autoReverse"
        | "externalResourcesRequired"
        | "focusable"
        | "preserveAlpha" => plain_attribute(html, name, &js_string(value)),
        "capture" | "download" => match value {
            Value::Bool(true) => boolean_attribute(html, name, value),
            Value::Bool(false) => {}
            _ => plain_attribute(html, name, &js_string(value)),
        },
        "cols" | "rows" | "size" | "span" => {
            if js_to_number(value) >= 1.0 {
                plain_attribute(html, name, &js_string(value));
            }
        }
        "rowSpan" | "start" => {
            if !js_to_number(value).is_nan() {
                plain_attribute(html, name, &js_string(value));
            }
        }
        _ if BOOLEAN_ATTRIBUTES.contains(&name) => boolean_attribute(html, name, value),
        _ => {
            if let Some(xml_name) = xml_attribute_name(name) {
                return string_attribute(html, xml_name, value);
            }
            // Event handlers can't come from the server.
            if name.len() > 2 && name[..2].eq_ignore_ascii_case("on") {
                return;
            }
            let name = alias(name);
            if !is_safe_attribute_name(name) {
                return;
            }
            if let Value::Bool(_) = value {
                let prefix = name.get(..5).map(str::to_ascii_lowercase);
                if !matches!(prefix.as_deref(), Some("data-" | "aria-")) {
                    return;
                }
            }
            plain_attribute(html, name, &js_string(value));
        }
    }
}

fn plain_attribute(html: &mut String, name: &str, value: &str) {
    html.push(' ');
    html.push_str(name);
    html.push_str("=\"");
    escape_into(html, value);
    html.push('"');
}

fn string_attribute(html: &mut String, name: &str, value: &Value) {
    if !matches!(value, Value::Bool(_)) {
        plain_attribute(html, name, &js_string(value));
    }
}

fn boolean_attribute(html: &mut String, name: &str, value: &Value) {
    if js_truthy(value) {
        html.push(' ');
        html.push_str(name);
        html.push_str("=\"\"");
    }
}

fn url_attribute(html: &mut String, name: &str, value: &Value) {
    if !matches!(value, Value::Bool(_)) {
        plain_attribute(html, name, &sanitize_url(js_string(value)));
    }
}

/// React replaces `javascript:` URLs with one that throws.
fn sanitize_url(url: String) -> String {
    let mut chars = url.chars().skip_while(|&c| c <= '\u{1f}' || c == ' ');
    let mut expected = "javascript:".chars().peekable();
    while let Some(want) = expected.peek().copied() {
        match chars.next() {
            Some(c) if c.eq_ignore_ascii_case(&want) => {
                expected.next();
            }
            Some('\r' | '\n' | '\t') => {}
            _ => return url,
        }
    }
    "javascript:throw new Error('React has blocked a javascript: URL as a security precaution.')"
        .to_string()
}

fn style_attribute(html: &mut String, value: &Value) {
    let Value::Object(style) = value else {
        return; // React throws on string styles; rendering nothing is the safe equivalent
    };
    let mut first = true;
    for (name, value) in style.iter() {
        if is_nullish(value)
            || matches!(value, Value::Bool(_))
            || matches!(value, Value::String(s) if s.is_empty())
        {
            continue;
        }
        let (name, value) = if name.starts_with("--") {
            (name.to_string(), js_string(value).trim().to_string())
        } else {
            let value = match value {
                Value::Int(_) | Value::Float(_) => {
                    let n = js_to_number(value);
                    if n == 0.0 || UNITLESS_STYLES.contains(&name) {
                        js_number(n)
                    } else {
                        format!("{}px", js_number(n))
                    }
                }
                _ => js_string(value).trim().to_string(),
            };
            (hyphenate_style_name(name), value)
        };
        html.push_str(if first { " style=\"" } else { ";" });
        first = false;
        escape_into(html, &name);
        html.push(':');
        escape_into(html, &value);
    }
    if !first {
        html.push('"');
    }
}

fn hyphenate_style_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
        }
        out.extend(c.to_lowercase());
    }
    match out.strip_prefix("ms-") {
        Some(rest) => format!("-ms-{rest}"),
        None => out,
    }
}

fn alias(name: &str) -> &str {
    ATTRIBUTE_ALIASES
        .iter()
        .find(|(react, _)| *react == name)
        .map_or(name, |(_, html)| html)
}

fn xml_attribute_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "xlinkActuate" => "xlink:actuate",
        "xlinkArcrole" => "xlink:arcrole",
        "xlinkRole" => "xlink:role",
        "xlinkShow" => "xlink:show",
        "xlinkTitle" => "xlink:title",
        "xlinkType" => "xlink:type",
        "xmlBase" => "xml:base",
        "xmlLang" => "xml:lang",
        "xmlSpace" => "xml:space",
        _ => return None,
    })
}

/// React's `isAttributeNameSafe`: XML name characters only.
fn is_safe_attribute_name(name: &str) -> bool {
    fn is_start(c: char) -> bool {
        matches!(c, ':' | 'A'..='Z' | '_' | 'a'..='z'
            | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
            | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
            | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}')
    }
    fn is_name(c: char) -> bool {
        is_start(c)
            || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
    }
    let mut chars = name.chars();
    chars.next().is_some_and(is_start) && chars.all(is_name)
}

/// React's `VALID_TAG_REGEX`. Anything else could inject markup.
fn is_valid_tag(tag: &str) -> bool {
    let mut chars = tag.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '-'))
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Browsers drop a newline right after these opening tags, so React writes
/// an extra one when the content starts with a newline.
fn leading_newline_matters(tag: &str) -> bool {
    matches!(tag, "pre" | "listing")
}

const BOOLEAN_ATTRIBUTES: &[&str] = &[
    "inert",
    "allowFullScreen",
    "async",
    "autoPlay",
    "controls",
    "credentialless",
    "default",
    "defer",
    "disabled",
    "disablePictureInPicture",
    "disableRemotePlayback",
    "formNoValidate",
    "hidden",
    "loop",
    "noModule",
    "noValidate",
    "open",
    "playsInline",
    "readOnly",
    "required",
    "reversed",
    "scoped",
    "seamless",
    "itemScope",
];

const UNITLESS_STYLES: &[&str] = &[
    "animationIterationCount",
    "aspectRatio",
    "borderImageOutset",
    "borderImageSlice",
    "borderImageWidth",
    "boxFlex",
    "boxFlexGroup",
    "boxOrdinalGroup",
    "columnCount",
    "columns",
    "flex",
    "flexGrow",
    "flexPositive",
    "flexShrink",
    "flexNegative",
    "flexOrder",
    "gridArea",
    "gridRow",
    "gridRowEnd",
    "gridRowSpan",
    "gridRowStart",
    "gridColumn",
    "gridColumnEnd",
    "gridColumnSpan",
    "gridColumnStart",
    "fontWeight",
    "lineClamp",
    "lineHeight",
    "opacity",
    "order",
    "orphans",
    "scale",
    "tabSize",
    "widows",
    "zIndex",
    "zoom",
    "fillOpacity",
    "floodOpacity",
    "stopOpacity",
    "strokeDasharray",
    "strokeDashoffset",
    "strokeMiterlimit",
    "strokeOpacity",
    "strokeWidth",
    "MozAnimationIterationCount",
    "MozBoxFlex",
    "MozBoxFlexGroup",
    "MozLineClamp",
    "msAnimationIterationCount",
    "msFlex",
    "msZoom",
    "msFlexGrow",
    "msFlexNegative",
    "msFlexOrder",
    "msFlexPositive",
    "msFlexShrink",
    "msGridColumn",
    "msGridColumnSpan",
    "msGridRow",
    "msGridRowSpan",
    "WebkitAnimationIterationCount",
    "WebkitBoxFlex",
    "WebKitBoxFlexGroup",
    "WebkitBoxOrdinalGroup",
    "WebkitColumnCount",
    "WebkitColumns",
    "WebkitFlex",
    "WebkitFlexGrow",
    "WebkitFlexPositive",
    "WebkitFlexShrink",
    "WebkitLineClamp",
];

const ATTRIBUTE_ALIASES: &[(&str, &str)] = &[
    ("acceptCharset", "accept-charset"),
    ("htmlFor", "for"),
    ("httpEquiv", "http-equiv"),
    ("crossOrigin", "crossorigin"),
    ("accentHeight", "accent-height"),
    ("alignmentBaseline", "alignment-baseline"),
    ("arabicForm", "arabic-form"),
    ("baselineShift", "baseline-shift"),
    ("capHeight", "cap-height"),
    ("clipPath", "clip-path"),
    ("clipRule", "clip-rule"),
    ("colorInterpolation", "color-interpolation"),
    ("colorInterpolationFilters", "color-interpolation-filters"),
    ("colorProfile", "color-profile"),
    ("colorRendering", "color-rendering"),
    ("dominantBaseline", "dominant-baseline"),
    ("enableBackground", "enable-background"),
    ("fillOpacity", "fill-opacity"),
    ("fillRule", "fill-rule"),
    ("floodColor", "flood-color"),
    ("floodOpacity", "flood-opacity"),
    ("fontFamily", "font-family"),
    ("fontSize", "font-size"),
    ("fontSizeAdjust", "font-size-adjust"),
    ("fontStretch", "font-stretch"),
    ("fontStyle", "font-style"),
    ("fontVariant", "font-variant"),
    ("fontWeight", "font-weight"),
    ("glyphName", "glyph-name"),
    ("glyphOrientationHorizontal", "glyph-orientation-horizontal"),
    ("glyphOrientationVertical", "glyph-orientation-vertical"),
    ("horizAdvX", "horiz-adv-x"),
    ("horizOriginX", "horiz-origin-x"),
    ("imageRendering", "image-rendering"),
    ("letterSpacing", "letter-spacing"),
    ("lightingColor", "lighting-color"),
    ("markerEnd", "marker-end"),
    ("markerMid", "marker-mid"),
    ("markerStart", "marker-start"),
    ("maskType", "mask-type"),
    ("overlinePosition", "overline-position"),
    ("overlineThickness", "overline-thickness"),
    ("paintOrder", "paint-order"),
    ("panose-1", "panose-1"),
    ("pointerEvents", "pointer-events"),
    ("renderingIntent", "rendering-intent"),
    ("shapeRendering", "shape-rendering"),
    ("stopColor", "stop-color"),
    ("stopOpacity", "stop-opacity"),
    ("strikethroughPosition", "strikethrough-position"),
    ("strikethroughThickness", "strikethrough-thickness"),
    ("strokeDasharray", "stroke-dasharray"),
    ("strokeDashoffset", "stroke-dashoffset"),
    ("strokeLinecap", "stroke-linecap"),
    ("strokeLinejoin", "stroke-linejoin"),
    ("strokeMiterlimit", "stroke-miterlimit"),
    ("strokeOpacity", "stroke-opacity"),
    ("strokeWidth", "stroke-width"),
    ("textAnchor", "text-anchor"),
    ("textDecoration", "text-decoration"),
    ("textRendering", "text-rendering"),
    ("transformOrigin", "transform-origin"),
    ("underlinePosition", "underline-position"),
    ("underlineThickness", "underline-thickness"),
    ("unicodeBidi", "unicode-bidi"),
    ("unicodeRange", "unicode-range"),
    ("unitsPerEm", "units-per-em"),
    ("vAlphabetic", "v-alphabetic"),
    ("vHanging", "v-hanging"),
    ("vIdeographic", "v-ideographic"),
    ("vMathematical", "v-mathematical"),
    ("vectorEffect", "vector-effect"),
    ("vertAdvY", "vert-adv-y"),
    ("vertOriginX", "vert-origin-x"),
    ("vertOriginY", "vert-origin-y"),
    ("wordSpacing", "word-spacing"),
    ("writingMode", "writing-mode"),
    ("xmlnsXlink", "xmlns:xlink"),
    ("xHeight", "x-height"),
];

// ---- JavaScript semantics ----------------------------------------------------
//
// React builds attribute and text values with JavaScript's string conversion
// (`"" + value`), so these mirror it.

fn is_nullish(value: &Value) -> bool {
    matches!(value, Value::Null | Value::Undefined)
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null | Value::Undefined => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0 && !f.is_nan(),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) | Value::Node(_) => true,
    }
}

fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Undefined => "undefined".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => js_number(*f),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                if is_nullish(item) {
                    String::new()
                } else {
                    js_string(item)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) | Value::Node(_) => "[object Object]".to_string(),
    }
}

fn js_to_number(value: &Value) -> f64 {
    match value {
        Value::Int(i) => *i as f64,
        Value::Float(f) => *f,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() {
                0.0
            } else {
                s.parse().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

/// JavaScript's `Number.prototype.toString()`.
fn js_number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }
    let abs = n.abs();
    if (1e-6..1e21).contains(&abs) {
        format!("{n}")
    } else {
        // Exponent form; JavaScript writes a `+` on positive exponents.
        let s = format!("{n:e}");
        match s.split_once('e') {
            Some((mantissa, exp)) if !exp.starts_with('-') => format!("{mantissa}e+{exp}"),
            _ => s,
        }
    }
}

/// Text content of option-like children, like `React.Children` would join it.
fn flatten_text(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Number(n) => out.push_str(&js_number(*n)),
            Node::Fragment(nodes) | Node::List(nodes) => out.push_str(&flatten_text(nodes)),
            _ => {}
        }
    }
    out
}

fn value_into_node(value: Value) -> Option<Node> {
    match value {
        Value::String(s) => Some(Node::Text(s)),
        Value::Int(i) => Some(Node::Number(i as f64)),
        Value::Float(f) => Some(Node::Number(f)),
        Value::Node(node) => Some(node),
        _ => None,
    }
}

// ---- escaping ----------------------------------------------------------------

/// React's `escapeTextForBrowser`.
fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#x27;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

/// `<style>` and `<script>` content is raw text; React only breaks up
/// sequences that would end the element early.
fn escape_raw_text(tag: &str, text: &str) -> String {
    // The escaped `s` / `S` of `<style` / `<script` (CSS and JS escapes).
    let (lower_s, upper_s) = match tag {
        "style" => ("\\73 ", "\\53 "),
        _ => ("\\u0073", "\\u0053"),
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        if let Some(after) = rest.strip_prefix('/') {
            out.push('/');
            rest = after;
        }
        if rest
            .get(..tag.len())
            .is_some_and(|word| word.eq_ignore_ascii_case(tag))
        {
            out.push_str(if rest.starts_with('s') {
                lower_s
            } else {
                upper_s
            });
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// A JavaScript string literal that is safe inside a `<script>` tag.
fn script_string(value: &str) -> String {
    serde_json::to_string(value)
        .expect("strings always serialize")
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_like_javascript() {
        assert_eq!(js_number(4.5), "4.5");
        assert_eq!(js_number(100.0), "100");
        assert_eq!(js_number(-0.0), "0");
        assert_eq!(js_number(1e21), "1e+21");
        assert_eq!(js_number(1.5e-7), "1.5e-7");
        assert_eq!(js_number(0.000001), "0.000001");
    }

    #[test]
    fn javascript_urls_are_blocked() {
        assert!(sanitize_url(" java\tscript:alert(1)".into()).contains("blocked"));
        assert_eq!(sanitize_url("/venues?q=1".into()), "/venues?q=1");
    }

    #[test]
    fn raw_text_cannot_close_its_element() {
        assert_eq!(
            escape_raw_text("style", "a>b{}</style>"),
            "a>b{}</\\73 tyle>"
        );
        assert_eq!(escape_raw_text("script", "x</SCRIPT>"), "x</\\u0053CRIPT>");
    }

    #[test]
    fn shell_splits_around_the_marker() {
        let shell =
            HtmlShell::new("<html><head></head><body><div><!--rust-rsc--></div></body></html>")
                .expect("valid shell");
        assert_eq!(shell.0.head, "<html><head>");
        assert_eq!(shell.0.body_start, "</head><body><div>");
        assert_eq!(shell.0.body_end, "</div>");
        assert_eq!(shell.0.tail, "</body></html>");
        assert!(HtmlShell::new("<div></div>").is_err());
    }
}
