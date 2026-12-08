//! Rendering entry points and the streaming driver they share.
//!
//! A render serializes the tree once, then runs its async parts concurrently.
//! Each part that finishes is handed to an [`Encoder`] (Flight, or HTML with
//! Flight inside), which turns it into the next chunk of the response.

use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use futures::future::{BoxFuture, FutureExt};
use futures::stream::{FuturesUnordered, Stream, StreamExt};

use crate::flight::{FlightEncoder, FlightWriter, CONTENT_TYPE};
use crate::html::{HtmlEncoder, HtmlShell, HTML_CONTENT_TYPE};
use crate::node::{IntoNode, LazyFuture, Node, RenderError};

type ErrorHook = Arc<dyn Fn(&RenderError) -> Option<String> + Send + Sync>;

/// Options for [`render_with`] and the HTML renderers.
#[derive(Clone, Default)]
pub struct RenderOptions {
    pub(crate) dev: bool,
    pub(crate) on_error: Option<ErrorHook>,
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
    let encoder = FlightEncoder(FlightWriter::new(options));
    RscStream::new(CONTENT_TYPE, encoder, node.into_node())
}

/// Render everything, waiting for all streamed content, and return the full
/// Flight payload as a string. Useful for tests and static generation.
pub async fn render_to_string(node: impl IntoNode) -> String {
    render_to_string_with(node, RenderOptions::default()).await
}

/// [`render_to_string`] with options.
pub async fn render_to_string_with(node: impl IntoNode, options: RenderOptions) -> String {
    render_with(node, options).into_string().await
}

/// Render a node as an HTML page for the first page load.
///
/// The page is `shell` (your `index.html`) with the rendered markup in place
/// of its `<!--rust-rsc-->` marker. The markup is what React's own server
/// renderer would produce, so the `rust-rsc` npm package hydrates it instead
/// of rendering it again. Suspense boundaries stream in as they finish, and
/// the Flight payload is inlined in `<script>` tags, so the browser doesn't
/// fetch it a second time.
///
/// `<title>`, `<meta>` and `<link>` elements outside Suspense boundaries move
/// into the shell's `<head>`, like in React. Client components render in the
/// browser; until then their fallback is shown (see [`client`](crate::client)).
pub fn render_html(node: impl IntoNode, shell: &HtmlShell, options: RenderOptions) -> RscStream {
    let encoder = HtmlEncoder::new(FlightWriter::new(options), shell.clone(), true);
    RscStream::new(HTML_CONTENT_TYPE, encoder, node.into_node())
}

/// Render a complete HTML page, waiting for all streamed content so every
/// Suspense boundary is already filled in. Useful for static generation and tests.
pub async fn render_html_to_string(
    node: impl IntoNode,
    shell: &HtmlShell,
    options: RenderOptions,
) -> String {
    let encoder = HtmlEncoder::new(FlightWriter::new(options), shell.clone(), false);
    RscStream::new(HTML_CONTENT_TYPE, encoder, node.into_node())
        .into_string()
        .await
}

/// Render a page as HTML for a normal page load, or as Flight when the
/// request asks for it with `Accept: text/x-component` (what the npm
/// package's navigation sends). One route then serves both.
///
/// ```ignore
/// async fn page(headers: HeaderMap, State(shell): State<HtmlShell>) -> RscStream {
///     let accept = headers.get(ACCEPT).and_then(|v| v.to_str().ok());
///     render_page(venues_page().await, &shell, accept, RenderOptions::new())
/// }
/// ```
pub fn render_page(
    node: impl IntoNode,
    shell: &HtmlShell,
    accept: Option<&str>,
    options: RenderOptions,
) -> RscStream {
    if accept.is_some_and(|accept| accept.contains(CONTENT_TYPE)) {
        render_with(node, options)
    } else {
        render_html(node, shell, options)
    }
}

/// Turns a render into response chunks. See the module docs.
pub(crate) trait Encoder: Send + 'static {
    /// The first chunk, for the root node.
    fn start(&mut self, root: Node) -> String;
    /// The chunk for a lazy row that finished.
    fn resolve(&mut self, id: u32, result: Result<Node, RenderError>) -> String;
    /// The last chunk, after every row has finished.
    fn finish(&mut self) -> String;
    /// Futures for the lazy rows serialized since the last call.
    fn take_pending(&mut self) -> Vec<(u32, LazyFuture)>;
}

/// A stream of response chunks: Flight from [`render`], or HTML from
/// [`render_html`]. Send it as the body of an HTTP response with
/// [`content_type`](Self::content_type). With the `axum` feature it
/// implements `IntoResponse` directly.
pub struct RscStream {
    content_type: &'static str,
    inner: Pin<Box<dyn Stream<Item = Bytes> + Send>>,
}

impl RscStream {
    fn new(content_type: &'static str, encoder: impl Encoder, root: Node) -> Self {
        let state = DriverState {
            encoder,
            root: Some(root),
            pending: FuturesUnordered::new(),
            finished: false,
        };
        Self {
            content_type,
            inner: Box::pin(futures::stream::unfold(state, next_chunk)),
        }
    }

    /// The `Content-Type` of the response: `text/x-component` for Flight,
    /// `text/html; charset=utf-8` for HTML.
    pub fn content_type(&self) -> &'static str {
        self.content_type
    }

    /// Wait for the whole response and return it as a string.
    pub async fn into_string(mut self) -> String {
        let mut out = String::new();
        while let Some(chunk) = self.next().await {
            out.push_str(std::str::from_utf8(&chunk).expect("rendered output is UTF-8"));
        }
        out
    }
}

impl Stream for RscStream {
    type Item = Bytes;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Bytes>> {
        self.inner.as_mut().poll_next(cx)
    }
}

impl std::fmt::Debug for RscStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RscStream")
            .field("content_type", &self.content_type)
            .finish_non_exhaustive()
    }
}

type PendingRow = BoxFuture<'static, (u32, Result<Node, RenderError>)>;

struct DriverState<E> {
    encoder: E,
    root: Option<Node>,
    pending: FuturesUnordered<PendingRow>,
    finished: bool,
}

async fn next_chunk<E: Encoder>(mut state: DriverState<E>) -> Option<(Bytes, DriverState<E>)> {
    loop {
        let chunk = if let Some(root) = state.root.take() {
            state.encoder.start(root)
        } else if let Some((id, result)) = state.pending.next().await {
            state.encoder.resolve(id, result)
        } else if !state.finished {
            state.finished = true;
            state.encoder.finish()
        } else {
            return None;
        };
        for (id, future) in state.encoder.take_pending() {
            state.pending.push(contain_panics(id, future));
        }
        // An encoder may hold output back (HTML waits for its shell).
        if !chunk.is_empty() {
            return Some((Bytes::from(chunk), state));
        }
    }
}

/// A panic in a server component becomes a render error for its row instead
/// of taking down the whole response.
fn contain_panics(id: u32, future: LazyFuture) -> PendingRow {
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
        .boxed()
}
