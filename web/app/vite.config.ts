import { fileURLToPath, URL } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import { wavlyDirectProxyPlugin } from './wavlyProxy.mjs';

export default defineConfig({
  plugins: [react(), tailwindcss(), wavlyDirectProxyPlugin()],
  define: {
    DEV_EXTENSION_ID: JSON.stringify(''),
  },
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  // AutoMix's analysis worker (playback/automix): essentia.js's 2021-era
  // Emscripten glue breaks under dep pre-bundling, and the worker is a module.
  optimizeDeps: { exclude: ['essentia.js'] },
  worker: { format: 'es' },
  server: {
    port: 5173,
    strictPort: true,
  },
});
