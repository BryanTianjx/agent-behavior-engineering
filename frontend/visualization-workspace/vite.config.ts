import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// The workbench is a pure static read-only site: `base: './'` lets `dist/` be served under any prefix
// (release attachments can be opened directly after extraction), with no runtime CDN dependency (ADR-012 Decision 5).
export default defineConfig({
  plugins: [react()],
  base: './',
  server: {
    port: 5173,
    strictPort: true,
  },
  preview: {
    port: 4173,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    sourcemap: false,
  },
  test: {
    // Bundle validation is a pure-function test; component tests need DOM (jsdom)
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
