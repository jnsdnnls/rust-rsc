//! Axum integration (enable the `axum` feature).
//!
//! An [`RscStream`] can be returned straight from a handler:
//!
//! ```ignore
//! use axum::{routing::get, Router};
//! use rust_rsc::{el, render};
//!
//! async fn page() -> rust_rsc::RscStream {
//!     render(el("h1", (), "Hello from Rust"))
//! }
//!
//! let app: Router = Router::new().route("/rsc", get(page));
//! ```

use axum::body::Body;
use axum::response::{IntoResponse, Response};
use futures::StreamExt;
use http::header::{CACHE_CONTROL, CONTENT_TYPE, VARY};
use http::HeaderValue;

use crate::render::RscStream;

impl IntoResponse for RscStream {
    fn into_response(self) -> Response {
        let content_type = HeaderValue::from_static(self.content_type());
        let body = Body::from_stream(self.map(Ok::<_, std::convert::Infallible>));
        let mut response = Response::new(body);
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, content_type);
        // Streamed responses must not be buffered or cached by default.
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(VARY, HeaderValue::from_static("Accept"));
        headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
        response
    }
}
