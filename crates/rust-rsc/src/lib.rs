#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod flight;
mod html;
mod node;
mod render;
mod value;

#[cfg(feature = "axum")]
mod axum;

pub use flight::CONTENT_TYPE;
pub use html::{HtmlShell, ShellError};
pub use node::{
    client, client_export, client_with_children, el, fragment, lazy, list, suspense, text,
    ClientReference, Element, ElementType, IntoChildren, IntoNode, IntoRenderResult, Node,
    RenderError, SuspenseNode,
};
pub use render::{
    render, render_html, render_html_to_string, render_page, render_to_string,
    render_to_string_with, render_with, RenderOptions, RscStream,
};
pub use value::{IntoProps, Props, Value};

/// Build a [`Props`] map with JSX-like syntax.
///
/// Keys are identifiers or string literals; values are anything that converts
/// into a [`Value`] (strings, numbers, booleans, `Option`s, `Vec`s, nodes,
/// nested `props!` objects, or `Value::json(&my_struct)`).
///
/// ```
/// use rust_rsc::props;
///
/// let p = props! {
///     className: "card",
///     capacity: 120,
///     "data-id": "venue-7",
///     r#type: "button",
///     tags: vec!["garden", "castle"],
/// };
/// assert_eq!(p.len(), 5);
/// ```
#[macro_export]
macro_rules! props {
    () => { $crate::Props::new() };
    ($($key:tt : $value:expr),+ $(,)?) => {{
        let mut props = $crate::Props::new();
        $( props.insert($crate::__prop_key!($key), $value); )+
        props
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __prop_key {
    ($key:ident) => {
        stringify!($key)
    };
    ($key:literal) => {
        $key
    };
}
