import { useState } from 'react';
import { useNavigation } from 'rust-rsc';

function searchFor(query: string): string {
  const params = new URLSearchParams();
  if (query) params.set('q', query);
  const search = params.toString();
  return search ? `?${search}` : location.pathname;
}

/**
 * Searches as you type: each change loads the page for the new query from the
 * Rust server, keeping the current results visible until it is ready.
 */
export default function SearchBox({ query }: { query: string }) {
  const [value, setValue] = useState(query);
  const { navigate, isPending } = useNavigation();
  return (
    <form method="get" aria-busy={isPending} onSubmit={(event) => event.preventDefault()}>
      <input
        className="search"
        type="search"
        name="q"
        placeholder="Search by name or city"
        aria-label="Search venues"
        value={value}
        onChange={(event) => {
          setValue(event.target.value);
          navigate(searchFor(event.target.value), { replace: true });
        }}
      />
    </form>
  );
}
