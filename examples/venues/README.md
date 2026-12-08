# Venues example

A wedding-venue search page whose server components are written in Rust.

- `server/`: an Axum server on port 3001. `GET /?q=…` renders the page as
  HTML for a page load and as React's Flight format for a navigation
  (`render_page`). `src/pages.rs` holds the components; `src/shell.rs` loads
  the web app's `index.html` that the page is rendered into.
- `web/`: a Vite + React app that hydrates the page (`startServerApp`) and
  provides the two client components: `FavoriteButton` (a toggle with state in
  the browser) and `SearchBox` (searches as you type with `useNavigation`).

What streams: the page with the venue cards arrives first, already readable
without JavaScript. Each card's reviews stream in on their own, and "Free this
weekend" comes last. Until the client components have loaded, the server
renders their fallbacks: a disabled heart, and a plain search form that works
without JavaScript.

## Run it

Build the npm package once (the web app links to it):

```sh
cd packages/rust-rsc && npm install && npm run build
```

For development, in two terminals:

```sh
cd examples/venues/web && npm install && npm run dev   # Vite on :5173, for the scripts
cargo run -p venues-example                            # the page on :3001
```

Open http://127.0.0.1:3001. Debug builds render into `web/index.html` and
load the scripts from Vite's dev server, with hot reload.

Release builds render into the built `web/dist/index.html` and serve its
assets themselves:

```sh
cd examples/venues/web && npm run build
cargo run -p venues-example --release
```

In debug builds the server runs rust-rsc in dev mode, so error messages reach
the browser. Release builds send only error digests.

## Browser test

With the server running, `npm run e2e` in `web/` checks in Chrome that the page
works without JavaScript and that React hydrates it without errors or
warnings. CI runs it against the release build.
