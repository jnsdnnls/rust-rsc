import { useState, type ReactNode } from 'react';

interface VenueCardProps {
  name: string;
  city: string;
  capacity: number;
  /** Server-rendered content (the reviews, streamed from Rust). */
  children?: ReactNode;
}

/** A venue card. The favorite toggle is client state; the data comes from Rust. */
export default function VenueCard({ name, city, capacity, children }: VenueCardProps) {
  const [favorite, setFavorite] = useState(false);
  return (
    <article className="card">
      <header>
        <h2>{name}</h2>
        <button
          className="favorite"
          aria-pressed={favorite}
          aria-label={favorite ? `Remove ${name} from favorites` : `Add ${name} to favorites`}
          onClick={() => setFavorite(!favorite)}
        >
          {favorite ? '♥' : '♡'}
        </button>
      </header>
      <p className="muted">
        {city} · up to {capacity} guests
      </p>
      {children}
    </article>
  );
}
