// Minimal types for React's Flight client, which ships without its own.
declare module 'react-server-dom-webpack/client' {
  export function createFromFetch<T>(response: Promise<Response>, options?: unknown): Promise<T>;
  export function createFromReadableStream<T>(
    stream: ReadableStream<Uint8Array>,
    options?: unknown,
  ): Promise<T>;
}
