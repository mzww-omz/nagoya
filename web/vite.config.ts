import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// Dev-server proxy target for the Nagoya backend (the Rust server
// defaults to 127.0.0.1:8080). In production the static build is
// served from the same origin as the API, so no proxy is needed.
// `ws: true` forwards WebSocket upgrades (the v0.11.0 browser
// realtime socket lives under /api).
const apiTarget = process.env.NAGOYA_API_TARGET ?? 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: [sveltekit()],
  server: {
    proxy: {
      '/api': { target: apiTarget, ws: true },
      '/oauth': apiTarget,
      '/health': apiTarget,
      '/ready': apiTarget
    }
  }
});
