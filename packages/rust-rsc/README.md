# rust-rsc (browser side)

Render React Server Components that a Rust backend streams with the
[`rust-rsc` crate](https://crates.io/crates/rust-rsc). This package feeds the
stream into React's official Flight client (`react-server-dom-webpack`) and
connects it to your client components. It doesn't need webpack.

```sh
npm install rust-rsc react react-dom react-server-dom-webpack
```

## Usage

Register the client components the server refers to by name, then render a
server route:

```tsx
import { createRoot } from 'react-dom/client';
import { ServerComponent, lazyComponent, registerClientComponents } from 'rust-rsc';
import SearchBox from './SearchBox';

registerClientComponents({
  SearchBox,
  // Loaded on first use, in its own chunk.
  VenueCard: lazyComponent(() => import('./VenueCard')),
});

createRoot(document.getElementById('root')!).render(
  <ServerComponent url="/rsc/venues" fallback={<p>Loading…</p>} />,
);
```

On the Rust side, `client("VenueCard", props! { … })` renders that component
with props from the server.

## API

| Export | What it does |
| --- | --- |
| `registerClientComponents(map)` | Makes components available under the names the server uses. |
| `lazyComponent(() => import(…))` | Registers a component that is loaded on first use. The default export is used unless the server asks for a named one. |
| `<ServerComponent url fallback>` | Fetches and renders a server component. Suspense boundaries inside it keep streaming in. |
| `fetchServerComponent(url, init?)` | The underlying fetch: a promise of the React tree. |
| `loadServerComponent(url)` | Like `fetchServerComponent`, but cached per URL (what `<ServerComponent>` uses). |
| `invalidateServerComponent(url?)` | Drops a cached URL (or all of them) so the next render fetches it again. |

To refresh a page while keeping the current one visible, change the `url`
inside `startTransition`.

## Notes

- Requires React 19.2 or newer. Tested with React 19.3.1.
- When the package is linked locally (for example `file:`), make sure the
  bundler uses one copy of React. In Vite, set
  `resolve.dedupe: ['react', 'react-dom', 'react-server-dom-webpack']`.

License: MIT OR Apache-2.0.
