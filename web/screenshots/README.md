# Production screenshots

Real-browser captures of the production frontend against the local Nagoya
Rust backend + PostgreSQL lab database, at 1440×900 (`desktop/`) and
390×844 (`mobile/`). Captured with `npm run capture:screens`
(Playwright/Chromium, reduced motion, full page).

- `desktop/`: home, news, news article, beatmaps, beatmap details (public
  auth-state and signed-in leaderboard), rankings, country rankings, player
  profile, multiplayer discovery, multiplayer room, status, login, register,
  settings (sessions), moderation (open report queue), error 404.
- `mobile/`: home, news, news article, beatmaps, beatmap details, rankings,
  player profile, multiplayer discovery, multiplayer room, status, login,
  settings.

The approved component-gallery references remain at
`../prototype/screenshots/`. Automated geometry/token assertions live in
`../e2e/visual.spec.ts`; screenshots are evidence for human visual review,
not a substitute for visual acceptance.
