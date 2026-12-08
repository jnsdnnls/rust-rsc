import {
  createContext,
  createElement,
  use,
  useCallback,
  useEffect,
  useMemo,
  useState,
  useTransition,
  type ReactNode,
} from 'react';
import { createRoot, hydrateRoot, type ErrorInfo } from 'react-dom/client';
import { createFromReadableStream, fetchServerComponent } from './flight.js';

/** Global the Rust HTML renderer pushes inline Flight chunks into. Keep in sync with `html.rs`. */
const FLIGHT_GLOBAL = '__rust_rsc';

/**
 * Digest of the error the server renders in place of client components, which
 * only render in the browser. Hydration recovers from it by design, so it
 * isn't reported. Keep in sync with `html.rs`.
 */
const CLIENT_ONLY_DIGEST = 'rust-rsc:client';

type FlightChunks = { push(chunk: string): unknown } & ArrayLike<string>;

declare global {
  // Written by the inline scripts of a page rendered with `render_html`.
  var __rust_rsc: FlightChunks | undefined;
}

export interface StartServerAppOptions {
  /** Called for errors React recovered from, other than client-only content. Defaults to `reportError`. */
  onRecoverableError?: (error: unknown, errorInfo: ErrorInfo) => void;
}

export interface Navigation {
  /** Load `href` from the server and show it, keeping the current page until it is ready. */
  navigate(href: string, options?: { replace?: boolean }): void;
  /** True while a navigation is loading. */
  isPending: boolean;
}

const NavigationContext = createContext<Navigation | null>(null);

/** The navigation of the app started with `startServerApp`. */
export function useNavigation(): Navigation {
  const navigation = use(NavigationContext);
  if (navigation === null) throw new Error('useNavigation() must be used inside startServerApp()');
  return navigation;
}

/**
 * Start a page rendered by rust-rsc in `container`.
 *
 * When the server rendered HTML (`render_html` or `render_page`), React
 * hydrates it from the Flight payload inlined in the page. Otherwise the page
 * is fetched and rendered in the browser. Register client components first.
 */
export function startServerApp(container: Element, options: StartServerAppOptions = {}): void {
  const inline = globalThis[FLIGHT_GLOBAL];
  if (inline === undefined) {
    createRoot(container).render(app(fetchServerComponent(location.href)));
    return;
  }
  hydrateRoot(container, app(createFromReadableStream<ReactNode>(inlineStream(inline))), {
    onRecoverableError: (error, errorInfo) => {
      if (digestOf(error) === CLIENT_ONLY_DIGEST) return;
      (options.onRecoverableError ?? reportError)(error, errorInfo);
    },
  });
}

function app(initial: Promise<ReactNode>): ReactNode {
  return createElement(ServerApp, { initial });
}

/** Streams the chunks already inlined in the page and those still to come, until the page has loaded. */
function inlineStream(chunks: FlightChunks): ReadableStream<Uint8Array> {
  const encoder = new TextEncoder();
  return new ReadableStream({
    start(controller) {
      const enqueue = (chunk: string) => controller.enqueue(encoder.encode(chunk));
      Array.from(chunks).forEach(enqueue);
      globalThis[FLIGHT_GLOBAL] = { length: 0, push: enqueue };
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => controller.close(), { once: true });
      } else {
        controller.close();
      }
    },
  });
}

function digestOf(error: unknown): unknown {
  return typeof error === 'object' && error !== null && 'digest' in error ? error.digest : undefined;
}

function ServerApp({ initial }: { initial: Promise<ReactNode> }): ReactNode {
  const [page, setPage] = useState(initial);
  const [isPending, startTransition] = useTransition();

  const show = useCallback((href: string) => {
    startTransition(() => setPage(fetchServerComponent(href)));
  }, []);

  const navigate = useCallback(
    (href: string, { replace = false }: { replace?: boolean } = {}) => {
      if (replace) history.replaceState(null, '', href);
      else history.pushState(null, '', href);
      show(href);
    },
    [show],
  );

  useEffect(() => {
    const onPopState = () => show(location.href);
    addEventListener('popstate', onPopState);
    return () => removeEventListener('popstate', onPopState);
  }, [show]);

  const navigation = useMemo(() => ({ navigate, isPending }), [navigate, isPending]);
  return createElement(NavigationContext, { value: navigation }, use(page));
}
