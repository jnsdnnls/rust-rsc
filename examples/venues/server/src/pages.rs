//! Server components for the venues page, written in Rust.

use rust_rsc::{client, el, list, props, suspense, Node};

use crate::data::{self, Venue};

/// The whole page for a search query.
pub fn venues_page(query: &str) -> Node {
    let venues = data::search(query);
    el(
        "main",
        props! { className: "page" },
        (
            el("title", (), title(query)),
            el(
                "header",
                props! { className: "page-header" },
                (
                    el("h1", (), "Wedding venues"),
                    el(
                        "p",
                        props! { className: "muted" },
                        "Rendered in Rust, streamed to React.",
                    ),
                    search_box(query),
                ),
            ),
            venue_grid(&venues),
            el(
                "aside",
                props! { className: "availability" },
                // Keyed by the query: a new search mounts a new boundary that
                // shows its fallback, instead of React holding the whole
                // search transition until the slow availability check is done.
                suspense(
                    el(
                        "p",
                        props! { className: "muted" },
                        "Checking availability this weekend…",
                    ),
                    availability(venues),
                )
                .key(query),
            ),
        ),
    )
}

fn venue_grid(venues: &[&'static Venue]) -> Node {
    if venues.is_empty() {
        return el(
            "p",
            props! { className: "empty" },
            "No venues match your search.",
        );
    }
    el(
        "section",
        props! { className: "grid" },
        list(venues.iter().copied().map(venue_card)),
    )
}

fn title(query: &str) -> String {
    if query.is_empty() {
        "Wedding venues · rust-rsc".to_string()
    } else {
        format!("“{query}” · Wedding venues · rust-rsc")
    }
}

/// The `SearchBox` client component searches as you type. Until its code has
/// loaded, the page shows a plain form that works without JavaScript.
fn search_box(query: &str) -> Node {
    let input = el(
        "input",
        props! {
            className: "search",
            "type": "search",
            name: "q",
            placeholder: "Search by name or city",
            "aria-label": "Search venues",
            defaultValue: query,
        },
        (),
    );
    client("SearchBox", props! { query: query }).fallback(el(
        "form",
        props! { method: "get" },
        input,
    ))
}

/// A venue card, rendered on the server. Only the favorite toggle is a client
/// component; the reviews stream in later.
fn venue_card(venue: &'static Venue) -> Node {
    el(
        "article",
        props! { key: venue.id, className: "card" },
        (
            el(
                "header",
                (),
                (el("h2", (), venue.name), favorite_button(venue)),
            ),
            el(
                "p",
                props! { className: "muted" },
                format!("{} · up to {} guests", venue.city, venue.capacity),
            ),
            suspense(
                el(
                    "p",
                    props! { className: "rating muted" },
                    "Loading reviews…",
                ),
                reviews(venue),
            ),
        ),
    )
}

/// The `FavoriteButton` client component keeps its state in the browser.
/// Until its code has loaded, the page shows an inactive heart.
fn favorite_button(venue: &'static Venue) -> Node {
    client("FavoriteButton", props! { name: venue.name }).fallback(el(
        "button",
        props! { className: "favorite", disabled: true, "aria-label": "Favorites are loading" },
        "♡",
    ))
}

async fn reviews(venue: &'static Venue) -> Node {
    let reviews = data::reviews(venue).await;
    el(
        "p",
        props! { className: "rating" },
        format!("★ {:.1} · {} reviews", reviews.average, reviews.count),
    )
}

async fn availability(venues: Vec<&'static Venue>) -> Node {
    let free = data::free_this_weekend(venues).await;
    let body = if free.is_empty() {
        el(
            "p",
            props! { className: "muted" },
            "None of these venues is free this weekend.",
        )
    } else {
        el(
            "ul",
            (),
            list(
                free.into_iter()
                    .map(|v| el("li", props! { key: v.id }, v.name)),
            ),
        )
    };
    el("section", (), (el("h2", (), "Free this weekend"), body))
}
