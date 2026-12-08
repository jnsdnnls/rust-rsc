//! Venues example: an Axum server that streams React Server Components
//! written in Rust. See `examples/venues/README.md`.

mod data;
mod pages;

use axum::extract::Query;
use axum::routing::get;
use axum::Router;
use rust_rsc::{render_with, RenderOptions, RscStream};
use serde::Deserialize;
use tower_http::services::{ServeDir, ServeFile};

const ADDR: &str = "127.0.0.1:3001";
/// The built web app (`npm run build` in `examples/venues/web`).
const WEB_DIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/dist");

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
}

async fn venues(Query(params): Query<SearchParams>) -> RscStream {
    let options = RenderOptions::new()
        .dev(cfg!(debug_assertions))
        .on_error(|error| {
            eprintln!("render error: {error}");
            None
        });
    render_with(pages::venues_page(&params.q), options)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let web_app =
        ServeDir::new(WEB_DIST).fallback(ServeFile::new(format!("{WEB_DIST}/index.html")));
    let app = Router::new()
        .route("/rsc/venues", get(venues))
        .fallback_service(web_app);

    let listener = tokio::net::TcpListener::bind(ADDR).await?;
    println!("venues example on http://{ADDR} (Flight stream at /rsc/venues)");
    axum::serve(listener, app).await
}
