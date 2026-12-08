//! The node tree that server components return, and the builder functions.

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use crate::value::{IntoProps, Props, Value};

/// A future that produces a node later. Used for streaming with Suspense.
pub(crate) type LazyFuture =
    Pin<Box<dyn Future<Output = Result<Node, RenderError>> + Send + 'static>>;

/// A piece of UI: what a server component returns.
///
/// Build nodes with [`el`], [`client`], [`suspense`], [`list`] and friends
/// rather than constructing the variants by hand.
pub enum Node {
    /// Renders nothing (`null`).
    Empty,
    /// A text node.
    Text(String),
    /// A number rendered as text.
    Number(f64),
    /// An HTML element or a client component.
    Element(Box<Element>),
    /// Several nodes side by side, like `<>...</>` in JSX.
    Fragment(Vec<Node>),
    /// A dynamic list of nodes, like `items.map(...)` in JSX. Items should
    /// have keys; React warns about missing keys in development.
    List(Vec<Node>),
    /// A `<Suspense>` boundary.
    Suspense(Box<SuspenseNode>),
    /// Content that is still being produced. It streams in when ready.
    Lazy(Lazy),
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Empty => write!(f, "Empty"),
            Node::Text(t) => write!(f, "Text({t:?})"),
            Node::Number(n) => write!(f, "Number({n})"),
            Node::Element(e) => e.fmt(f),
            Node::Fragment(children) => f.debug_tuple("Fragment").field(children).finish(),
            Node::List(items) => f.debug_tuple("List").field(items).finish(),
            Node::Suspense(s) => s.fmt(f),
            Node::Lazy(_) => write!(f, "Lazy(..)"),
        }
    }
}

/// What kind of element this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElementType {
    /// A plain HTML element such as `div` or `h1`.
    Host(String),
    /// A React client component that the browser renders.
    Client(ClientReference),
}

/// A reference to a client component registered on the React side.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientReference {
    /// The name the component is registered under in the browser.
    pub id: String,
    /// The export to use from that module. Defaults to `"default"`.
    pub export: String,
}

/// An HTML element or client component with its props and children.
#[derive(Debug)]
pub struct Element {
    /// HTML tag or client component reference.
    pub kind: ElementType,
    /// React `key`, used to keep identity in lists.
    pub key: Option<String>,
    /// Props, in order.
    pub props: Props,
    /// Children. One child is sent as a single value, several as an array.
    pub children: Vec<Node>,
}

/// A Suspense boundary: shows `fallback` until `content` has streamed in.
#[derive(Debug)]
pub struct SuspenseNode {
    /// React `key`.
    pub key: Option<String>,
    /// What to show while waiting.
    pub fallback: Node,
    /// The real content, usually a [`Node::Lazy`].
    pub content: Node,
}

/// Content that will be ready later.
pub struct Lazy(pub(crate) LazyState);

/// A lazy node starts out as a future. When it is serialized, the future is
/// handed to the renderer and the node keeps only the row id it streams as.
pub(crate) enum LazyState {
    Future(LazyFuture),
    Scheduled(u32),
}

/// An error raised while producing streamed content.
///
/// The browser only receives a `digest` (a short id you can look up in your
/// logs), never the message itself, unless dev mode is on.
#[derive(Debug, Clone)]
pub struct RenderError {
    /// The full error message. Kept on the server unless dev mode is on.
    pub message: String,
    /// An optional id sent to the browser as `error.digest`.
    pub digest: Option<String>,
}

impl RenderError {
    /// Create an error from a message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            digest: None,
        }
    }

    /// Set the digest the browser receives.
    pub fn with_digest(mut self, digest: impl Into<String>) -> Self {
        self.digest = Some(digest.into());
        self
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RenderError {}

// ---- conversions into Node -------------------------------------------------

/// Anything that can be rendered as a single node: [`Node`], strings, numbers,
/// and `Option`s of those (`None` renders nothing).
pub trait IntoNode {
    /// Convert into a node.
    fn into_node(self) -> Node;
}

impl IntoNode for Node {
    fn into_node(self) -> Node {
        self
    }
}

impl IntoNode for &str {
    fn into_node(self) -> Node {
        Node::Text(self.to_string())
    }
}

impl IntoNode for String {
    fn into_node(self) -> Node {
        Node::Text(self)
    }
}

impl IntoNode for &String {
    fn into_node(self) -> Node {
        Node::Text(self.clone())
    }
}

impl IntoNode for std::borrow::Cow<'_, str> {
    fn into_node(self) -> Node {
        Node::Text(self.into_owned())
    }
}

macro_rules! number_node {
    ($($t:ty),*) => {$(
        impl IntoNode for $t {
            fn into_node(self) -> Node { Node::Number(self as f64) }
        }
    )*};
}
number_node!(i8, i16, i32, i64, u8, u16, u32, u64, isize, usize, f32, f64);

impl<T: IntoNode> IntoNode for Option<T> {
    fn into_node(self) -> Node {
        self.map(IntoNode::into_node).unwrap_or(Node::Empty)
    }
}

impl From<&str> for Node {
    fn from(v: &str) -> Self {
        Node::Text(v.to_string())
    }
}

impl From<String> for Node {
    fn from(v: String) -> Self {
        Node::Text(v)
    }
}

/// Anything that can be used as the children argument: `()` for none, a single
/// node or string, an array, a `Vec`, or a tuple of mixed node types.
pub trait IntoChildren {
    /// Convert into a list of children.
    fn into_children(self) -> Vec<Node>;
}

impl IntoChildren for () {
    fn into_children(self) -> Vec<Node> {
        Vec::new()
    }
}

impl<T: IntoNode> IntoChildren for T {
    fn into_children(self) -> Vec<Node> {
        vec![self.into_node()]
    }
}

impl<T: IntoNode, const N: usize> IntoChildren for [T; N] {
    fn into_children(self) -> Vec<Node> {
        self.into_iter().map(IntoNode::into_node).collect()
    }
}

impl<T: IntoNode> IntoChildren for Vec<T> {
    fn into_children(self) -> Vec<Node> {
        self.into_iter().map(IntoNode::into_node).collect()
    }
}

macro_rules! tuple_children {
    ($($name:ident),+) => {
        impl<$($name: IntoNode),+> IntoChildren for ($($name,)+) {
            #[allow(non_snake_case)]
            fn into_children(self) -> Vec<Node> {
                let ($($name,)+) = self;
                vec![$($name.into_node()),+]
            }
        }
    };
}
tuple_children!(A, B);
tuple_children!(A, B, C);
tuple_children!(A, B, C, D);
tuple_children!(A, B, C, D, E);
tuple_children!(A, B, C, D, E, F);
tuple_children!(A, B, C, D, E, F, G);
tuple_children!(A, B, C, D, E, F, G, H);

/// What an async block passed to [`suspense`] or [`lazy`] may return:
/// a node (or string, number…), or a `Result` whose error is shown through
/// the nearest React error boundary.
pub trait IntoRenderResult {
    /// Convert into a render result.
    fn into_render_result(self) -> Result<Node, RenderError>;
}

impl<T: IntoNode> IntoRenderResult for T {
    fn into_render_result(self) -> Result<Node, RenderError> {
        Ok(self.into_node())
    }
}

impl<T: IntoNode, E: fmt::Display + 'static> IntoRenderResult for Result<T, E> {
    fn into_render_result(self) -> Result<Node, RenderError> {
        self.map(IntoNode::into_node).map_err(|e| {
            // Keep the digest when the error already is a RenderError.
            match (&e as &dyn std::any::Any).downcast_ref::<RenderError>() {
                Some(render_error) => render_error.clone(),
                None => RenderError::new(e.to_string()),
            }
        })
    }
}

// ---- builders -------------------------------------------------------------

/// An HTML element.
///
/// ```
/// use rust_rsc::{el, props};
///
/// let node = el("main", props! { className: "grid" }, [
///     el("h1", (), "Venues"),
///     el("p", (), "Find your venue"),
/// ]);
/// ```
///
/// A `key` prop is used as the React key, like in JSX.
pub fn el(tag: impl Into<String>, props: impl IntoProps, children: impl IntoChildren) -> Node {
    Node::Element(Box::new(build_element(
        ElementType::Host(tag.into()),
        props.into_props(),
        children.into_children(),
    )))
}

/// A client component: rendered by React in the browser, so it can use state,
/// effects and event handlers.
///
/// The name must match a component registered with `registerClientComponents`
/// in the browser (from the `rust-rsc` npm package).
///
/// ```
/// use rust_rsc::{client, el, props};
///
/// let card = client("VenueCard", props! { name: "Kasteel", capacity: 120 });
///
/// // HTML to show until the component has loaded in the browser:
/// let button = client("FavoriteButton", props! {}).fallback(el("button", (), "♡"));
/// ```
///
/// Client components can only render in the browser, so each one sits in its
/// own Suspense boundary. With server-side HTML ([`render_html`](crate::render_html))
/// the boundary shows its fallback (empty unless set with [`Node::fallback`])
/// until the browser has rendered the component.
pub fn client(name: impl Into<String>, props: impl IntoProps) -> Node {
    client_with_children(name, props, ())
}

/// A client component that also receives children (server-rendered content
/// passed into it, like `props.children` in React).
pub fn client_with_children(
    name: impl Into<String>,
    props: impl IntoProps,
    children: impl IntoChildren,
) -> Node {
    client_export(name, "default", props, children)
}

/// A client component that uses a named export instead of the default one.
pub fn client_export(
    module: impl Into<String>,
    export: impl Into<String>,
    props: impl IntoProps,
    children: impl IntoChildren,
) -> Node {
    let mut element = build_element(
        ElementType::Client(ClientReference {
            id: module.into(),
            export: export.into(),
        }),
        props.into_props(),
        children.into_children(),
    );
    Node::Suspense(Box::new(SuspenseNode {
        key: element.key.take(),
        fallback: Node::Empty,
        content: Node::Element(Box::new(element)),
    }))
}

fn build_element(kind: ElementType, mut props: Props, children: Vec<Node>) -> Element {
    let key = match props.remove("key") {
        Some(Value::String(s)) => Some(s),
        Some(Value::Int(i)) => Some(i.to_string()),
        Some(Value::Float(f)) => Some(f.to_string()),
        _ => None,
    };
    // Refs cannot cross from server to client.
    props.remove("ref");
    Element {
        kind,
        key,
        props,
        children,
    }
}

/// A Suspense boundary. `fallback` shows straight away; `content` is an async
/// block that runs on the server and streams in when it is done.
///
/// ```
/// use rust_rsc::{el, suspense};
///
/// let reviews = suspense(el("p", (), "Loading reviews…"), async {
///     // e.g. a slow database query
///     el("p", (), "4.8 / 5")
/// });
/// ```
///
/// The async block may also return a `Result`; an `Err` is passed to the
/// nearest React error boundary in the browser.
pub fn suspense<F>(fallback: impl IntoNode, content: F) -> Node
where
    F: Future + Send + 'static,
    F::Output: IntoRenderResult,
{
    Node::Suspense(Box::new(SuspenseNode {
        key: None,
        fallback: fallback.into_node(),
        content: lazy(content),
    }))
}

/// Async content without its own Suspense boundary. It suspends the nearest
/// boundary above it (or the whole page if there is none) until it is ready.
pub fn lazy<F>(content: F) -> Node
where
    F: Future + Send + 'static,
    F::Output: IntoRenderResult,
{
    Node::Lazy(Lazy(LazyState::Future(Box::pin(async move {
        content.await.into_render_result()
    }))))
}

/// A list of nodes, for example from an iterator. Give each item a `key`.
///
/// ```
/// use rust_rsc::{el, list, props};
///
/// let names = ["Kasteel", "Hoeve"];
/// let items = list(names.iter().map(|n| el("li", props! { key: *n }, *n)));
/// ```
pub fn list<I>(items: I) -> Node
where
    I: IntoIterator,
    I::Item: IntoNode,
{
    Node::List(items.into_iter().map(IntoNode::into_node).collect())
}

/// Several nodes side by side, like `<>...</>` in JSX.
pub fn fragment(children: impl IntoChildren) -> Node {
    Node::Fragment(children.into_children())
}

/// A text node.
pub fn text(value: impl Into<String>) -> Node {
    Node::Text(value.into())
}

impl Node {
    /// Set the React `key` of an element or Suspense boundary.
    /// Has no effect on other kinds of nodes.
    pub fn key(mut self, key: impl ToString) -> Self {
        match &mut self {
            Node::Element(e) => e.key = Some(key.to_string()),
            Node::Suspense(s) => s.key = Some(key.to_string()),
            _ => {}
        }
        self
    }

    /// Set the fallback of a Suspense boundary, including the boundary around
    /// a client component (see [`client`]). Has no effect on other nodes.
    pub fn fallback(mut self, fallback: impl IntoNode) -> Self {
        if let Node::Suspense(s) = &mut self {
            s.fallback = fallback.into_node();
        }
        self
    }
}
