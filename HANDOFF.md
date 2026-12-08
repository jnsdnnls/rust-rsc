# rust-rsc: handoff notes (2026-12-08)

## What it is
Open-source library: write **React Server Components in Rust**. A Rust backend
(Axum, Laravel Rust, …) streams React's *Flight* format; React in the browser
renders it. No Node server, no JSON API layer. Two packages: the `rust-rsc`
crate and the `rust-rsc` npm package (names free on crates.io and npm as of 2026-12-08).

How it differs from rari (rari.build): rari runs JS/TS components in embedded V8
on a Rust runtime. rust-rsc lets you write the server components *in Rust*, as a
library inside any Rust backend.

## Decisions made
- Syntax: builder functions first (`el`, `client`, `suspense`, `props!`), JSX-like `rsx!` macro later.
- Frontend target: Vite + React first (Next.js later, maybe).
- v0.1 scope: elements + client components, streaming with Suspense, tests against React's decoder. Server actions later (security-sensitive).
- License: MIT OR Apache-2.0. Target: React 19.3.1.

## Status
| Part | State |
| --- | --- |
| `crates/rust-rsc` | Done. Builder API, Flight serializer, HTML renderer (React Fizz format, streaming and static, `render_page` content negotiation), concurrent Suspense streaming, error rows with digests, panic containment, dev mode, `axum` feature (`RscStream: IntoResponse`). Flight and HTML tests pass, byte-exact vs React's server. |
| `packages/rust-rsc` (npm) | Done, builds. `registerClientComponents`, `lazyComponent`, `startServerApp` (hydration from the inline payload), `useNavigation`, `ServerComponent`, `fetchServerComponent`, `invalidateServerComponent`. |
| `compat/` | Done. 20 cases decoded with React's official client: 20/20 in prod (16 byte-identical) and in dev (0 React warnings). `html.mjs`: Rust HTML identical to React Fizz for 20/20. Run `cd compat && npm install && npm test`. |
| `examples/venues` | Done. Server-rendered with `render_page`, hydrated with `startServerApp`. `web/e2e.mjs` (Chrome via playwright-core) checks no-JS rendering, hydration without errors/warnings, the favorite toggle and search navigation; passes in dev (Vite) and release. |
| README, CI, licenses | Done. Root README, npm README, `.github/workflows/ci.yml` (fmt, clippy, tests, MSRV 1.85, npm build, compat, example build, browser test), LICENSE-MIT/APACHE. |
| Publishing | **Not done.** Repository URLs point to github.com/jnsdnnls/rust-rsc. |

## Key format facts (React 19.3, learned from React's own server)
- Rows `ID:PAYLOAD\n`, IDs in **hex**; row 0 is the root.
- Element: `["$", type, key, props]`; dev mode adds `,owner,stack,validated` (`null,null,1` for fixed children, `0` for list items; otherwise React's dev client warns about keys).
- Client component: row `N:I["Id",[],"default",1]`, referenced as `"$LN"` (trailing `1` = async module, lets the browser lazy-load).
- Suspense: row `N:"$Sreact.suspense"`, used as type `"$N"`; pending content is `"$LM"` and row M arrives later.
- Errors: `M:E{"digest":..}`. We also add `name,message,stack:[],env` because React's dev client crashes without `stack`.
- Strings starting with `$` → `$$`. Special: `$undefined`, `$NaN`, `$Infinity`, `$-Infinity`, `$-0`.
- Browser side: react-server-dom-webpack's client calls `__webpack_require__(id)` and reads `__webpack_require__.u` at import time, so the npm package's `registry.ts` must be imported before the client.

## Next steps
1. ~~Example app~~ (done)
2. ~~README, CI, licenses~~ (done)
3. ~~Push to github.com/jnsdnnls/rust-rsc~~ (done). Publish to crates.io and npm.
4. Later: `rsx!` macro, server actions, Next.js example, Laravel Rust example.

## Learned while building the example
- Suspense boundaries that already exist hold a transition until they resolve. Key query-dependent boundaries (`suspense(..).key(query)`) so a new search shows their fallback right away instead of waiting.
- MSRV is 1.85: current dependencies use edition 2024, which Cargo 1.80 can't parse.
- `compat/` npm scripts use POSIX `NODE_ENV=…` syntax; on Windows run them with Git Bash as the npm script shell.

## Learned while adding HTML rendering
- Every client component is wrapped in its own Suspense boundary (fallback `null` unless `.fallback(..)`), in Flight too, so the server and browser trees match. In HTML it is a client-rendered boundary (`<!--$!-->`, digest `rust-rsc:client`); the npm package doesn't report that recoverable error.
- One tree walk: the Flight writer takes the futures out of lazy nodes (`LazyState::Scheduled(id)`), then the HTML writer walks the same tree and looks up the resolved rows.
- Inline payload: `(self.__rust_rsc=self.__rust_rsc||[]).push("…")` with `<` escaped; the reveal runtimes (`$RC`, `$RX`) are copied from react-dom-server 19.3.
- Known differences from Fizz: no image preload hints; hoistables (`title`, `meta`, `link`) go into `<head>` only from the shell, React adds later ones on hydration.
- Vite's module script runs after the whole HTML stream is parsed, so hydration starts after the last boundary; the inline stream closes on `DOMContentLoaded`.
