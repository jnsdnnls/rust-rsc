// Client component registry.
//
// React's Flight client (react-server-dom-webpack) loads client components
// through webpack's runtime globals. We provide small stand-ins for those
// globals that look components up in a registry you fill with
// `registerClientComponents`. This module must run before the Flight client
// is imported, which is why `index.ts` imports it first.

import type { ComponentType } from 'react';

const LAZY = Symbol.for('rust-rsc.lazy');

/** A client component that is loaded on demand with a dynamic `import()`. */
export interface LazyClientComponent {
  readonly [LAZY]: true;
  readonly load: () => Promise<unknown>;
}

/** What can be registered: a component, or a lazy loader from `lazyComponent`. */
export type ClientComponentEntry = ComponentType<any> | LazyClientComponent;

const registry = new Map<string, ClientComponentEntry>();
const modules = new Map<string, Promise<unknown>>();

function isLazy(entry: ClientComponentEntry): entry is LazyClientComponent {
  return typeof entry === 'object' && entry !== null && (entry as LazyClientComponent)[LAZY] === true;
}

/**
 * Load a client component only when a server component first uses it.
 * The loader is usually a dynamic import, so bundlers split it into its own chunk.
 *
 * ```ts
 * registerClientComponents({
 *   VenueCard: lazyComponent(() => import('./VenueCard')),
 * })
 * ```
 *
 * The module's default export is used, unless the Rust side asked for a
 * named export with `client_export`.
 */
export function lazyComponent(load: () => Promise<unknown>): LazyClientComponent {
  return { [LAZY]: true, load } as LazyClientComponent;
}

/**
 * Make React components available to server components rendered in Rust.
 * The keys are the names used on the Rust side, e.g. `client("VenueCard", ...)`.
 *
 * Calling it again adds to (or replaces entries in) the registry.
 */
export function registerClientComponents(components: Record<string, ClientComponentEntry>): void {
  for (const [name, entry] of Object.entries(components)) {
    if (registry.get(name) !== entry) {
      registry.set(name, entry);
      modules.delete(name);
    }
  }
}

function loadModule(id: string): Promise<unknown> {
  let promise = modules.get(id);
  if (promise === undefined) {
    const entry = registry.get(id);
    if (entry === undefined) {
      const known = [...registry.keys()].join(', ') || 'none';
      promise = Promise.reject(
        new Error(
          `rust-rsc: the server rendered client component "${id}", but it is not registered. ` +
            `Add it with registerClientComponents({ ${id} }). Registered: ${known}.`,
        ),
      );
      // Don't cache failures, so registering later fixes it.
      return promise;
    }
    promise = isLazy(entry) ? entry.load() : Promise.resolve({ default: entry });
    modules.set(id, promise);
  }
  return promise;
}

type WebpackRequire = ((id: string) => unknown) & { u: (chunkId: string) => string };

const globals = globalThis as unknown as {
  __webpack_require__?: WebpackRequire;
  __webpack_chunk_load__?: (chunkId: string) => Promise<unknown>;
};

if (globals.__webpack_require__ === undefined) {
  const require = ((id: string) => loadModule(id)) as WebpackRequire;
  require.u = () => '';
  globals.__webpack_require__ = require;
  globals.__webpack_chunk_load__ = () => Promise.resolve();
}
