# Nagoya web platform (`web/`)

The first-party web frontend for the Nagoya game server (v0.8.0
foundation). A static single-page app built with **SvelteKit 2 +
Svelte 5 + TypeScript** (`adapter-static`); it talks to the Rust
backend exclusively through its documented HTTP API
(`src/lib/api.ts`) — no second backend, no duplicated business logic,
no mock data.

## Pages

| Route | Data |
|---|---|
| `/` | Server status + latest news |
| `/rankings` | Global rankings per ruleset (performance / ranked score) |
| `/users/[id]` | Profile, statistics, best/recent/firsts/pinned scores |
| `/beatmaps` | Beatmapset search (provider-backed) |
| `/beatmaps/[id]` | Beatmapset details + difficulties |
| `/news/[id]` | Single announcement (markdown body) |
| `/status` | Status document, health/readiness probes, OpenAPI link |
| `/login`, `/register` | OAuth2 password grant / self-service registration |

## Develop

```sh
cd web
npm install
npm run dev        # Vite dev server; proxies /api, /oauth, /health, /ready
                   # to NAGOYA_API_TARGET (default http://127.0.0.1:8080)
```

Run the backend first (`cargo run -p nagoya-server -- run`).

## Verify

```sh
npm run check      # svelte-kit sync + svelte-check (TypeScript)
npm run build      # static build → web/build
```

## Production serving

`npm run build` emits plain static files to `web/build/` (SPA fallback
`index.html`). Serve them from the **same origin** as the API so the
browser calls `/api/...` without CORS, e.g. with a reverse proxy:

```nginx
location /api/  { proxy_pass http://127.0.0.1:8080; }
location /oauth/ { proxy_pass http://127.0.0.1:8080; }
location /health { proxy_pass http://127.0.0.1:8080; }
location /ready  { proxy_pass http://127.0.0.1:8080; }
location /      { root /srv/nagoya/web/build; try_files $uri /index.html; }
```

The WebSocket endpoint (`/api/v2/notifications/ws`) and SignalR hubs
need Upgrade proxying when the game clients connect through the same
proxy (see `docs/self-hosting.md`).

## Configuration (build-time env)

| Variable | Default | Meaning |
|---|---|---|
| `NAGOYA_API_TARGET` | `http://127.0.0.1:8080` | dev-server proxy target |
| `VITE_NAGOYA_API_BASE` | same origin | API base URL override |
| `VITE_NAGOYA_OAUTH_CLIENT_ID` | `5` | OAuth client id for the password grant |
| `VITE_NAGOYA_OAUTH_CLIENT_SECRET` | empty | OAuth client secret (register a public client for production; never ship a confidential client's secret) |

## Design

The production interface below is the current (rejected for redesign)
implementation, preserved on this branch for reference while the new
direction awaits approval.

Original, compact, information-dense interface: Swiss typography
(Helvetica-style grotesque, uppercase tracked micro-labels), modern
Metro influences (dark top bar, pivot tabs), neutral cool grays with a
single cool blue accent, near-zero border radius, thin rules instead
of cards, tabular numbers for all figures. Responsive and keyboard
accessible (labeled inputs, tablist roles, focus outlines). No
proprietary game assets or imitations of official interfaces.

### Component review build

The `prototype/` directory contains a standalone, backend-free component
gallery for the seven components currently in scope: global navigation,
page header, section tabs, beatmap card, ranking row, score row and
pagination. It follows osu!web's design principles closely — one hue per
section drives tinted surfaces, text, header blocks, hover and active
states — with its own circular Nagoya wordmark, Quicksand typography,
Font Awesome Free icons (same icon family as osu!web), DiceBear Lorelei
avatars and credited CC0 cover artwork. It does not import `src/`, call
the API or build a homepage. Run it with the installed Vite:

```sh
cd web/prototype
../node_modules/.bin/vite --port 4173 --host 127.0.0.1
```

See `prototype/README.md`, `prototype/assets/CREDITS.md`,
`docs/research/web-design-direction.md` and the repository-root
`DESIGN.md`. Production migration is blocked on explicit owner approval
after visual review of these components across all five section themes.

## Known foundation limits (v0.8.0)

- Access tokens live in `localStorage` (SPA foundation); httpOnly
  cookie sessions are a deliberate future hardening step.
- Client-rendered only (SSR disabled): pages fetch real API data in
  the browser; there is no server-side rendering or SEO surface yet.
- Beatmap browsing depends on the server's configured content
  provider; without one the search answers an honest error.
