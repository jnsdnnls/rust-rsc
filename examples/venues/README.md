# Venues example

A wedding-venue search page whose server components are written in Rust.

- `server/`: an Axum server on port 3001. `GET /rsc/venues?q=…` streams the
  page as React's Flight format (`src/pages.rs` holds the components).
- `web/`: a Vite + React app that renders the stream with `<ServerComponent>`
  and provides the two client components: `VenueCard` (a favorite toggle) and
  `SearchBox` (changes the URL, which re-fetches the page in a transition).

What streams: the page shell arrives first. Each card's reviews stream in on
their own, and "Free this weekend" comes last.

## Run it

Build the npm package once (the web app links to it):

```sh
cd packages/rust-rsc && npm install && npm run build
```

Then, in two terminals:

```sh
cargo run -p venues-example                 # Rust server on :3001
cd examples/venues/web && npm install && npm run dev   # Vite on :5173
```

Open http://localhost:5173. Vite proxies `/rsc` to the Rust server.

To run without Vite, build the web app (`npm run build` in `web/`) and open
http://127.0.0.1:3001: the Rust server also serves `web/dist`.

In debug builds the server runs rust-rsc in dev mode, so error messages reach
the browser. Release builds send only error digests.
