//! In-memory venue data. The async functions stand in for slow database or
//! API calls, so the page has something to stream.

use std::time::Duration;

use tokio::time::sleep;

pub struct Venue {
    pub id: u32,
    pub name: &'static str,
    pub city: &'static str,
    pub capacity: u32,
    rating: f32,
    review_count: u32,
    free_this_weekend: bool,
}

pub struct Reviews {
    pub average: f32,
    pub count: u32,
}

const VENUES: &[Venue] = &[
    Venue {
        id: 1,
        name: "Kasteel Ter Hooie",
        city: "Gent",
        capacity: 180,
        rating: 4.8,
        review_count: 212,
        free_this_weekend: true,
    },
    Venue {
        id: 2,
        name: "Hoeve De Linde",
        city: "Brugge",
        capacity: 120,
        rating: 4.6,
        review_count: 98,
        free_this_weekend: false,
    },
    Venue {
        id: 3,
        name: "Orangerie Groenhof",
        city: "Leuven",
        capacity: 90,
        rating: 4.9,
        review_count: 57,
        free_this_weekend: true,
    },
    Venue {
        id: 4,
        name: "Domein Zilverberk",
        city: "Antwerpen",
        capacity: 250,
        rating: 4.4,
        review_count: 301,
        free_this_weekend: false,
    },
    Venue {
        id: 5,
        name: "Molen van Wilde",
        city: "Mechelen",
        capacity: 60,
        rating: 4.7,
        review_count: 41,
        free_this_weekend: true,
    },
    Venue {
        id: 6,
        name: "Abdij Sint-Rita",
        city: "Brugge",
        capacity: 200,
        rating: 4.5,
        review_count: 166,
        free_this_weekend: true,
    },
];

/// Venues whose name or city contains `query` (case-insensitive).
pub fn search(query: &str) -> Vec<&'static Venue> {
    let query = query.trim().to_lowercase();
    VENUES
        .iter()
        .filter(|v| {
            v.name.to_lowercase().contains(&query) || v.city.to_lowercase().contains(&query)
        })
        .collect()
}

/// Review summary for a venue. Slower for some venues, so they stream in one by one.
pub async fn reviews(venue: &Venue) -> Reviews {
    sleep(Duration::from_millis(300 + 200 * u64::from(venue.id))).await;
    Reviews {
        average: venue.rating,
        count: venue.review_count,
    }
}

/// The venues among `venues` that are still free this weekend.
pub async fn free_this_weekend(venues: Vec<&'static Venue>) -> Vec<&'static Venue> {
    sleep(Duration::from_millis(1500)).await;
    venues.into_iter().filter(|v| v.free_this_weekend).collect()
}
