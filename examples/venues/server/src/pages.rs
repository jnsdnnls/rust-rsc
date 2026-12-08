//! Server components for the venues page, written in Rust.

use rust_rsc::{client, client_with_children, el, list, props, suspense, Node};

use crate::data::{self, Venue};

/// The whole page for a search query.
pub fn venues_page(query: &str) -> Node {
    let venues = data::search(query);
    el(
        "main",
        props! { className: "page" },
        (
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
                    client("SearchBox", props! { query: query }),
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

/// A `VenueCard` client component (it keeps the favorite state in the
/// browser) whose reviews are rendered on the server and stream in later.
fn venue_card(venue: &'static Venue) -> Node {
    client_with_children(
        "VenueCard",
        props! { key: venue.id, name: venue.name, city: venue.city, capacity: venue.capacity },
        suspense(
            el(
                "p",
                props! { className: "rating muted" },
                "Loading reviews…",
            ),
            reviews(venue),
        ),
    )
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
