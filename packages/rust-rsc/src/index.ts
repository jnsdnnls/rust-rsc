// The registry must be imported before the Flight client: it installs the
// globals the client reads when it is first evaluated.
import './registry.js';

import { Suspense, createElement, use, type ReactNode } from 'react';
import { createFromFetch } from 'react-server-dom-webpack/client';

export { lazyComponent, registerClientComponents } from './registry.js';
export type { ClientComponentEntry, LazyClientComponent } from './registry.js';

const cache = new Map<string, Promise<ReactNode>>();

/**
 * Fetch a server component tree rendered by rust-rsc.
 *
 * Returns a promise you can pass to React's `use()`. Content inside Suspense
 * boundaries keeps streaming in after the promise resolves.
 */
export function fetchServerComponent(url: string, init?: RequestInit): Promise<ReactNode> {
  const headers = new Headers(init?.headers);
  if (!headers.has('Accept')) headers.set('Accept', 'text/x-component');
  return createFromFetch<ReactNode>(fetch(url, { ...init, headers }));
}

/**
 * Like `fetchServerComponent`, but remembers the result per URL so React can
 * suspend and retry without fetching twice. Use `invalidateServerComponent`
 * to fetch fresh content.
 */
export function loadServerComponent(url: string): Promise<ReactNode> {
  let promise = cache.get(url);
  if (promise === undefined) {
    promise = fetchServerComponent(url);
    cache.set(url, promise);
  }
  return promise;
}

/**
 * Forget a cached server component, or all of them when no URL is given.
 * The next render of `<ServerComponent url>` fetches it again.
 */
export function invalidateServerComponent(url?: string): void {
  if (url === undefined) cache.clear();
  else cache.delete(url);
}

export interface ServerComponentProps {
  /** URL of a route that returns a rust-rsc stream. */
  url: string;
  /** Shown until the first part of the page arrives. */
  fallback?: ReactNode;
}

function ServerComponentContent({ url }: { url: string }): ReactNode {
  return use(loadServerComponent(url));
}

/**
 * Render a server component from a Rust backend.
 *
 * ```tsx
 * <ServerComponent url="/rsc/venues" fallback={<p>Loading…</p>} />
 * ```
 */
export function ServerComponent({ url, fallback = null }: ServerComponentProps): ReactNode {
  return createElement(Suspense, { fallback }, createElement(ServerComponentContent, { url }));
}
