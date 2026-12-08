import { ServerComponent } from 'rust-rsc';

import { useLocationSearch } from './navigation';

export function App() {
  const [search, isPending] = useLocationSearch();
  return (
    <div className={isPending ? 'app pending' : 'app'}>
      <ServerComponent url={`/rsc/venues${search}`} fallback={<p className="muted">Loading venues…</p>} />
    </div>
  );
}
