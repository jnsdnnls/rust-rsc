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
| `crates/rust-rsc` | Done. Builder API, Flight serializer, concurrent Suspense streaming, error rows with digests, panic containment, dev mode, `axum` feature (`RscStream: IntoResponse`). 16 tests pass, byte-exact vs React's server. |
| `packages/rust-rsc` (npm) | Done, builds. `registerClientComponents`, `lazyComponent`, `ServerComponent`, `fetchServerComponent`, `invalidateServerComponent`. |
| `compat/` | Done. 13 cases decoded with React's official client: 13/13 in prod (10 byte-identical) and in dev (0 React warnings). Run `cd compat && npm install && npm test`. |
| `examples/venues` | Done, verified in Chrome (dev via Vite and release via the Rust server alone): streaming, favorite toggle, search with kept input focus, empty state, no console warnings. |
| README, CI, licenses | Done. Root README, npm README, `.github/workflows/ci.yml` (fmt, clippy, tests, MSRV 1.85, npm build, compat, example build), LICENSE-MIT/APACHE. |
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
3. Push to github.com/jnsdnnls/rust-rsc, then publish to crates.io and npm.
4. Later: `rsx!` macro, server actions, Next.js example, Laravel Rust example.

## Learned while building the example
- Suspense boundaries that already exist hold a transition until they resolve. Key query-dependent boundaries (`suspense(..).key(query)`) so a new search shows their fallback right away instead of waiting.
- MSRV is 1.85: current dependencies use edition 2024, which Cargo 1.80 can't parse.
- `compat/` npm scripts use POSIX `NODE_ENV=…` syntax; on Windows run them with Git Bash as the npm script shell.
