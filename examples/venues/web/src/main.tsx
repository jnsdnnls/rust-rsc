import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { lazyComponent, registerClientComponents } from 'rust-rsc';

import { App } from './App';
import SearchBox from './components/SearchBox';
import './styles.css';

// The names the Rust server uses in `client("…", …)`.
registerClientComponents({
  SearchBox,
  // Loaded only when the server first renders a card.
  VenueCard: lazyComponent(() => import('./components/VenueCard')),
});

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
