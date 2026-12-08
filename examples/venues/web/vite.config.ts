import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react()],
  resolve: {
    // rust-rsc is linked from packages/rust-rsc, which has its own copy of
    // React in node_modules. Make sure there is only one React in the bundle.
    dedupe: ['react', 'react-dom', 'react-server-dom-webpack'],
  },
  optimizeDeps: {
    // React's Flight client is CommonJS; the linked package isn't pre-bundled,
    // so pre-bundle the client it imports.
    include: ['react-server-dom-webpack/client'],
  },
  server: {
    port: 5173,
    proxy: { '/rsc': 'http://127.0.0.1:3001' },
  },
});
