import { useState } from 'react';

import { navigate } from '../navigation';

function searchFor(query: string): string {
  const params = new URLSearchParams();
  if (query) params.set('q', query);
  const search = params.toString();
  return search ? `?${search}` : '';
}

/** Search input. Rendered by the Rust server with the current `query`. */
export default function SearchBox({ query }: { query: string }) {
  const [value, setValue] = useState(query);
  return (
    <input
      className="search"
      type="search"
      placeholder="Search by name or city"
      aria-label="Search venues"
      value={value}
      onChange={(event) => {
        setValue(event.target.value);
        navigate(searchFor(event.target.value));
      }}
    />
  );
}
