import { useState } from 'react';

/** The favorite toggle of a venue card. The card itself is rendered in Rust. */
export default function FavoriteButton({ name }: { name: string }) {
  const [favorite, setFavorite] = useState(false);
  return (
    <button
      className="favorite"
      aria-pressed={favorite}
      aria-label={favorite ? `Remove ${name} from favorites` : `Add ${name} to favorites`}
      onClick={() => setFavorite(!favorite)}
    >
      {favorite ? '♥' : '♡'}
    </button>
  );
}
