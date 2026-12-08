import { lazyComponent, registerClientComponents, startServerApp } from 'rust-rsc';

import SearchBox from './components/SearchBox';
import './styles.css';

// The names the Rust server uses in `client("…", …)`.
registerClientComponents({
  SearchBox,
  // Loaded only when the server first renders a card.
  FavoriteButton: lazyComponent(() => import('./components/FavoriteButton')),
});

// Hydrates the HTML the Rust server rendered into #root.
startServerApp(document.getElementById('root')!);
