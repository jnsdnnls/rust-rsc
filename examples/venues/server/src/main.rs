//! Venues example: an Axum server that renders React Server Components
//! written in Rust, as HTML on page loads and as Flight on navigations.
//! See `examples/venues/README.md`.

mod data;
mod pages;
mod shell;

use axum::extract::{Query, State};
use axum::http::header::ACCEPT;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::Router;
use rust_rsc::{render_page, HtmlShell, RenderOptions, RscStream};
use serde::Deserialize;
use tower_http::services::ServeDir;

const ADDR: &str = "127.0.0.1:3001";

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
}

async fn venues(
    State(shell): State<HtmlShell>,
    Query(params): Query<SearchParams>,
    headers: HeaderMap,
) -> RscStream {
    let accept = headers.get(ACCEPT).and_then(|value| value.to_str().ok());
    let options = RenderOptions::new()
        .dev(cfg!(debug_assertions))
        .on_error(|error| {
            eprintln!("render error: {error}");
            None
        });
    render_page(pages::venues_page(&params.q), &shell, accept, options)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let shell = shell::load()?;
    let app = Router::new()
        .route("/", get(venues))
        .with_state(shell)
        .fallback_service(ServeDir::new(shell::WEB_DIST));

    let listener = tokio::net::TcpListener::bind(ADDR).await?;
    println!("venues example on http://{ADDR}");
    axum::serve(listener, app).await
}
