//! Serialization to React's Flight wire format, with streaming.
//!
//! The output matches what React's own server (`react-server-dom-webpack`,
//! React 19, production mode) produces, so React's official client decodes it
//! unchanged. Format summary:
//!
//! * The response is a list of rows `ID:PAYLOAD\n`, where `ID` is hexadecimal.
//! * Row `0` is the root model.
//! * An element is `["$", type, key, props]`.
//! * `I[id, chunks, export]` rows import client components; they are referenced as `"$L<row>"`.
//! * `"$Sreact.suspense"` rows define the Suspense symbol, referenced as `"$<row>"`.
//! * Content that is not ready yet is a lazy reference `"$L<row>"`; the row follows later.
//! * `E{...}` rows carry errors for lazy content.
//! * Strings starting with `$` are escaped as `$$`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use futures::future::{BoxFuture, FutureExt};
use futures::stream::{FuturesUnordered, Stream, StreamExt};

use crate::node::{ClientReference, Element, ElementType, IntoNode, LazyFuture, Node, RenderError};
use crate::value::Value;

/// The MIME type of a Flight response.
pub const CONTENT_TYPE: &str = "text/x-component";

type ErrorHook = Arc<dyn Fn(&RenderError) -> Option<String> + Send + Sync>;

/// Options for [`render_with`].
#[derive(Clone, Default)]
pub struct RenderOptions {
    dev: bool,
    on_error: Option<ErrorHook>,
}

impl RenderOptions {
    /// Default options: production mode, error messages stay on the server.
    pub fn new() -> Self {
        Self::default()
    }

    /// In dev mode, error messages are sent to the browser so React's error
    /// overlay can show them. Never enable this in production.
    pub fn dev(mut self, dev: bool) -> Self {
        self.dev = dev;
        self
    }

    /// Called for every error in streamed content, for example to log it.
    /// Return a digest (an id sent to the browser as `error.digest`) or `None`
    /// to use the default digest, a hash of the message.
    pub fn on_error<F>(mut self, hook: F) -> Self
    where
        F: Fn(&RenderError) -> Option<String> + Send + Sync + 'static,
    {
        self.on_error = Some(Arc::new(hook));
        self
    }
}

/// Render a node to a stream of Flight chunks.
///
/// The first chunk holds everything that is ready immediately. Each Suspense
/// boundary or lazy block then arrives as its own chunk as soon as it
/// finishes; they run concurrently.
pub fn render(node: impl IntoNode) -> RscStream {
    render_with(node, RenderOptions::default())
}

/// [`render`] with options.
pub fn render_with(node: impl IntoNode, options: RenderOptions) -> RscStream {
    let mut serializer = Serializer::new(options);
    let first = serializer.row(0, node.into_node());
    let state = StreamState {
        serializer,
        first: Some(first),
        pending: FuturesUnordered::new(),
    };
    RscStream {
        inner: Box::pin(futures::stream::unfold(state, next_chunk)),
    }
}

/// Render everything, waiting for all streamed content, and return the full
/// Flight payload as a string. Useful for tests and static generation.
pub async fn render_to_string(node: impl IntoNode) -> String {
    render_to_string_with(node, RenderOptions::default()).await
}

/// [`render_to_string`] with options.
pub async fn render_to_string_with(node: impl IntoNode, options: RenderOptions) -> String {
    let mut stream = render_with(node, options);
    let mut out = String::new();
    while let Some(chunk) = stream.next().await {
        out.push_str(std::str::from_utf8(&chunk).expect("flight output is UTF-8"));
    }
    out
}

/// A stream of Flight chunks. Send it as the body of an HTTP response with
/// the content type [`CONTENT_TYPE`]. With the `axum` feature it implements
/// `IntoResponse` directly.
pub struct RscStream {
    inner: Pin<Box<dyn Stream<Item = Bytes> + Send>>,
}

impl Stream for RscStream {
    type Item = Bytes;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Bytes>> {
        self.inner.as_mut().poll_next(cx)
    }
}

impl std::fmt::Debug for RscStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RscStream")
    }
}

type PendingRow = BoxFuture<'static, (u32, Result<Node, RenderError>)>;

struct StreamState {
    serializer: Serializer,
    first: Option<String>,
    pending: FuturesUnordered<PendingRow>,
}

async fn next_chunk(mut state: StreamState) -> Option<(Bytes, StreamState)> {
    let chunk = if let Some(first) = state.first.take() {
        first
    } else {
        let (id, result) = state.pending.next().await?;
        match result {
            Ok(node) => state.serializer.row(id, node),
            Err(error) => state.serializer.error_row(id, &error),
        }
    };
    for (id, future) in state.serializer.take_pending() {
        state.pending.push(
            AssertUnwindSafe(future)
                .catch_unwind()
                .map(move |result| {
                    let result = result.unwrap_or_else(|panic| {
                        let message = panic
                            .downcast_ref::<&str>()
                            .map(|s| s.to_string())
                            .or_else(|| panic.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "server component panicked".to_string());
                        Err(RenderError::new(message))
                    });
                    (id, result)
                })
                .boxed(),
        );
    }
    Some((Bytes::from(chunk), state))
}

struct Serializer {
    options: RenderOptions,
    next_id: u32,
    imports: HashMap<ClientReference, u32>,
    suspense_symbol: Option<u32>,
    /// Rows that must be written before the row currently being serialized.
    head: String,
    pending: Vec<(u32, LazyFuture)>,
}

impl Serializer {
    fn new(options: RenderOptions) -> Self {
        Self {
            options,
            next_id: 1,
            imports: HashMap::new(),
            suspense_symbol: None,
            head: String::new(),
            pending: Vec::new(),
        }
    }

    fn take_pending(&mut self) -> Vec<(u32, LazyFuture)> {
        std::mem::take(&mut self.pending)
    }

    fn alloc(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Serialize a model row, preceded by any import/symbol rows it needs.
    fn row(&mut self, id: u32, node: Node) -> String {
        let mut body = String::new();
        self.write_node(&mut body, node, VALIDATED);
        let mut out = std::mem::take(&mut self.head);
        let _ = write!(out, "{id:x}:");
        out.push_str(&body);
        out.push('\n');
        out
    }

    fn error_row(&mut self, id: u32, error: &RenderError) -> String {
        let hook_digest = self.options.on_error.as_ref().and_then(|hook| hook(error));
        let digest = error
            .digest
            .clone()
            .or(hook_digest)
            .unwrap_or_else(|| default_digest(&error.message));
        let message = if self.options.dev {
            error.message.as_str()
        } else {
            ""
        };
        // `name`, `message`, `stack` and `env` keep React's development client
        // happy; the production client only reads `digest`.
        let mut out = String::new();
        let _ = write!(out, "{id:x}:E{{\"digest\":");
        write_json_string(&mut out, &digest);
        out.push_str(",\"name\":\"Error\",\"message\":");
        write_json_string(&mut out, message);
        out.push_str(",\"stack\":[],\"env\":\"Server\"}\n");
        out
    }

    /// `validated` is React's dev-only flag on an element: `1` when it was
    /// passed as a fixed child (no key needed), `0` when it is an item of a
    /// dynamic list (React warns if it has no key).
    fn write_node(&mut self, out: &mut String, node: Node, validated: u8) {
        match node {
            Node::Empty => out.push_str("null"),
            Node::Text(text) => write_flight_string(out, &text),
            Node::Number(n) => write_number(out, n),
            Node::Fragment(children) => self.write_array(out, children, VALIDATED),
            Node::List(items) => self.write_array(out, items, IN_LIST),
            Node::Element(element) => self.write_element(out, *element, validated),
            Node::Suspense(boundary) => {
                let symbol = self.suspense_symbol();
                out.push_str("[\"$\",");
                let _ = write!(out, "\"${symbol:x}\",");
                write_key(out, boundary.key.as_deref());
                out.push_str(",{\"fallback\":");
                self.write_node(out, boundary.fallback, VALIDATED);
                out.push_str(",\"children\":");
                self.write_node(out, boundary.content, VALIDATED);
                out.push('}');
                self.write_dev_fields(out, validated);
                out.push(']');
            }
            Node::Lazy(lazy) => {
                let id = self.alloc();
                self.pending.push((id, lazy.0));
                let _ = write!(out, "\"$L{id:x}\"");
            }
        }
    }

    fn write_array(&mut self, out: &mut String, nodes: Vec<Node>, validated: u8) {
        out.push('[');
        for (i, node) in nodes.into_iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            self.write_node(out, node, validated);
        }
        out.push(']');
    }

    /// In dev mode, elements carry `owner`, `stack` and `validated` like the
    /// output of React's development server, so React's development client
    /// doesn't warn about missing keys on fixed children.
    fn write_dev_fields(&self, out: &mut String, validated: u8) {
        if self.options.dev {
            let _ = write!(out, ",null,null,{validated}");
        }
    }

    fn write_element(&mut self, out: &mut String, element: Element, validated: u8) {
        let Element {
            kind,
            key,
            props,
            children,
        } = element;
        out.push_str("[\"$\",");
        match kind {
            ElementType::Host(tag) => write_flight_string(out, &tag),
            ElementType::Client(reference) => {
                let id = self.import(reference);
                let _ = write!(out, "\"$L{id:x}\"");
            }
        }
        out.push(',');
        write_key(out, key.as_deref());
        out.push_str(",{");
        let mut first = true;
        let has_children = !children.is_empty();
        for (name, value) in props.into_entries() {
            if has_children && name == "children" {
                continue;
            }
            if !first {
                out.push(',');
            }
            first = false;
            write_json_string(out, &name);
            out.push(':');
            self.write_value(out, value);
        }
        if has_children {
            if !first {
                out.push(',');
            }
            out.push_str("\"children\":");
            let mut children = children;
            if children.len() == 1 {
                let only = children.pop().expect("one child");
                self.write_node(out, only, VALIDATED);
            } else {
                self.write_array(out, children, VALIDATED);
            }
        }
        out.push('}');
        self.write_dev_fields(out, validated);
        out.push(']');
    }

    fn write_value(&mut self, out: &mut String, value: Value) {
        match value {
            Value::Null => out.push_str("null"),
            Value::Undefined => out.push_str("\"$undefined\""),
            Value::Bool(b) => out.push_str(if b { "true" } else { "false" }),
            Value::Int(i) => {
                let _ = write!(out, "{i}");
            }
            Value::Float(f) => write_number(out, f),
            Value::String(s) => write_flight_string(out, &s),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.into_iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    self.write_value(out, item);
                }
                out.push(']');
            }
            Value::Object(props) => {
                out.push('{');
                for (i, (name, value)) in props.into_entries().into_iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_json_string(out, &name);
                    out.push(':');
                    self.write_value(out, value);
                }
                out.push('}');
            }
            Value::Node(node) => self.write_node(out, node, VALIDATED),
        }
    }

    fn import(&mut self, reference: ClientReference) -> u32 {
        if let Some(&id) = self.imports.get(&reference) {
            return id;
        }
        let id = self.alloc();
        // The trailing `1` marks the module as async: the browser loads it
        // through a promise, which allows lazy `import()` of client components.
        let _ = write!(self.head, "{id:x}:I[");
        write_json_string(&mut self.head, &reference.id);
        self.head.push_str(",[],");
        write_json_string(&mut self.head, &reference.export);
        self.head.push_str(",1]\n");
        self.imports.insert(reference, id);
        id
    }

    fn suspense_symbol(&mut self) -> u32 {
        if let Some(id) = self.suspense_symbol {
            return id;
        }
        let id = self.alloc();
        let _ = writeln!(self.head, "{id:x}:\"$Sreact.suspense\"");
        self.suspense_symbol = Some(id);
        id
    }
}

const VALIDATED: u8 = 1;
const IN_LIST: u8 = 0;

fn write_key(out: &mut String, key: Option<&str>) {
    match key {
        Some(key) => write_json_string(out, key),
        None => out.push_str("null"),
    }
}

/// A string as Flight expects it: JSON, with a leading `$` escaped as `$$`.
fn write_flight_string(out: &mut String, value: &str) {
    if value.starts_with('$') {
        let mut escaped = String::with_capacity(value.len() + 1);
        escaped.push('$');
        escaped.push_str(value);
        write_json_string(out, &escaped);
    } else {
        write_json_string(out, value);
    }
}

fn write_json_string(out: &mut String, value: &str) {
    out.push_str(&serde_json::to_string(value).expect("strings always serialize"));
}

fn write_number(out: &mut String, n: f64) {
    if n.is_nan() {
        out.push_str("\"$NaN\"");
    } else if n.is_infinite() {
        out.push_str(if n > 0.0 {
            "\"$Infinity\""
        } else {
            "\"$-Infinity\""
        });
    } else if n == 0.0 && n.is_sign_negative() {
        out.push_str("\"$-0\"");
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        let _ = write!(out, "{}", n as i64);
    } else {
        out.push_str(&serde_json::to_string(&n).expect("finite floats serialize"));
    }
}

/// A short, stable id for an error message, so a browser-side digest can be
/// matched with server logs without leaking the message.
fn default_digest(message: &str) -> String {
    // FNV-1a, 32-bit: tiny, stable across Rust versions and platforms.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in message.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}
