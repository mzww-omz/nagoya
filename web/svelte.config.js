import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/**
 * Nagoya web platform: a static single-page app that talks to the
 * Nagoya server API (same origin in production, proxied in dev).
 * SSR is disabled (see src/routes/+layout.ts): every page renders a
 * shell and loads real data from the API on the client, so the build
 * output is plain static files any web server or reverse proxy can
 * serve next to the Rust backend — no second backend is introduced.
 *
 * @type {import('@sveltejs/kit').Config}
 */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter({
      // SPA fallback for client-side routes (profiles, beatmapsets).
      fallback: 'index.html'
    })
  }
};

export default config;
