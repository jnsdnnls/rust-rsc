// The registry must be imported before the Flight client: it installs the
// globals the client reads when it is first evaluated. Every module reaches
// the Flight client through this one.
import './registry.js';

import type { ReactNode } from 'react';
import { createFromFetch } from 'react-server-dom-webpack/client';

export { createFromReadableStream } from 'react-server-dom-webpack/client';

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
