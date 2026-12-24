/// <reference types="@sveltejs/kit" />
/// <reference types="vite/client" />

// Environment variables provided to the client bundle:
// - VITE_NAGOYA_API_BASE: API base URL override (default: same origin).
// - VITE_NAGOYA_OAUTH_CLIENT_ID / VITE_NAGOYA_OAUTH_CLIENT_SECRET:
//   OAuth client identity for the password grant (default client_id 5,
//   empty secret — operators register a public client for production).
interface ImportMetaEnv {
  readonly VITE_NAGOYA_API_BASE?: string;
  readonly VITE_NAGOYA_OAUTH_CLIENT_ID?: string;
  readonly VITE_NAGOYA_OAUTH_CLIENT_SECRET?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
