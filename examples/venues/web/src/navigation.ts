// A tiny URL-search store: client components change the search with
// `navigate`, and the app re-fetches the server component inside a
// transition, so the current page stays visible while the new one loads.

import { useEffect, useState, useTransition } from 'react';

const listeners = new Set<() => void>();

/** Replace the URL's search string (e.g. `?q=gent`) and notify the app. */
export function navigate(search: string): void {
  history.replaceState(null, '', search || location.pathname);
  for (const listener of listeners) listener();
}

/** The current URL search string, and whether a new one is still loading. */
export function useLocationSearch(): [search: string, isPending: boolean] {
  const [search, setSearch] = useState(location.search);
  const [isPending, startTransition] = useTransition();

  useEffect(() => {
    const update = () => startTransition(() => setSearch(location.search));
    listeners.add(update);
    return () => {
      listeners.delete(update);
    };
  }, []);

  return [search, isPending];
}
