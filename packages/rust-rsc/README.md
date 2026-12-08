# rust-rsc (browser side)

Render React Server Components that a Rust backend streams with the
[`rust-rsc` crate](https://crates.io/crates/rust-rsc). This package feeds the
stream into React's official Flight client (`react-server-dom-webpack`) and
connects it to your client components. It doesn't need webpack.

```sh
npm install rust-rsc react react-dom react-server-dom-webpack
```

## Usage

Register the client components the server refers to by name, then start the
app on the element the Rust server rendered the page into:

```tsx
import { lazyComponent, registerClientComponents, startServerApp } from 'rust-rsc';
import SearchBox from './SearchBox';

registerClientComponents({
  SearchBox,
  // Loaded on first use, in its own chunk.
  FavoriteButton: lazyComponent(() => import('./FavoriteButton')),
});

startServerApp(document.getElementById('root')!);
```

When the server rendered HTML (`render_html` or `render_page` in the crate),
React hydrates it from the Flight payload inlined in the page; otherwise the
page is fetched from the current URL and rendered in the browser. On the Rust
side, `client("SearchBox", props! { … })` renders that component with props
from the server.

Client components navigate with `useNavigation()`: the next page is loaded
from the server as Flight inside a transition, so the current page stays
visible until it is ready. Back and forward buttons work the same way.

```tsx
const { navigate, isPending } = useNavigation();
navigate('/?q=gent', { replace: true });
```

To embed a server component in an existing React app instead, render
`<ServerComponent url="/rsc/venues" fallback={<p>Loading…</p>} />`.

## API

| Export | What it does |
| --- | --- |
| `registerClientComponents(map)` | Makes components available under the names the server uses. |
| `lazyComponent(() => import(…))` | Registers a component that is loaded on first use. The default export is used unless the server asks for a named one. |
| `startServerApp(container, options?)` | Hydrates a server-rendered page (or renders it) and handles navigation. `options.onRecoverableError` receives hydration errors. |
| `useNavigation()` | `{ navigate(href, { replace? }), isPending }` inside an app started with `startServerApp`. |
| `<ServerComponent url fallback>` | Fetches and renders a server component. Suspense boundaries inside it keep streaming in. |
| `fetchServerComponent(url, init?)` | The underlying fetch: a promise of the React tree. |
| `loadServerComponent(url)` | Like `fetchServerComponent`, but cached per URL (what `<ServerComponent>` uses). |
| `invalidateServerComponent(url?)` | Drops a cached URL (or all of them) so the next render fetches it again. |

## Notes

- Requires React 19.2 or newer. Tested with React 19.3.1.
- When the package is linked locally (for example `file:`), make sure the
  bundler uses one copy of React. In Vite, set
  `resolve.dedupe: ['react', 'react-dom', 'react-server-dom-webpack']`.

License: MIT OR Apache-2.0.
