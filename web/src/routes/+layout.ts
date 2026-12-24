// The web platform is a client-rendered SPA: every page loads real
// data from the Nagoya API in the browser. Disabling SSR keeps the
// build output plain static files (adapter-static with an index.html
// fallback) that any web server can serve next to the Rust backend.
export const ssr = false;

export const prerender = false;
