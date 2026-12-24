<script lang="ts">
  import BrandMark from '../foundation/BrandMark.svelte';

  const year = new Date().getFullYear();
</script>

<footer class="site-footer">
  <div class="container site-footer__inner">
    <div class="site-footer__brand">
      <a href="/" class="site-footer__logo">
        <BrandMark size={20} />
        <span>NAGOYA</span>
      </a>
      <p class="small muted">
        Independent, open-source osu!stable and osu!lazer interoperability server.
      </p>
      <p class="tiny muted">
        AGPL-3.0-only · Not affiliated with ppy Pty Ltd · © {year} Nagoya contributors
      </p>
    </div>

    <nav class="site-footer__nav" aria-label="Footer">
      <div>
        <span class="site-footer__heading">Play</span>
        <a href="/rankings">Rankings</a>
        <a href="/beatmaps">Beatmaps</a>
        <a href="/multiplayer">Multiplayer</a>
      </div>
      <div>
        <span class="site-footer__heading">Community</span>
        <a href="/news">News</a>
        <a href="/status">Server status</a>
        <a href="/register">Register</a>
      </div>
      <div>
        <span class="site-footer__heading">API</span>
        <a href="/api/v2/openapi.json">OpenAPI document</a>
        <a href="/api/v2/status">Status JSON</a>
        <a href="/health">Health probe</a>
      </div>
    </nav>
  </div>
</footer>

<style>
  .site-footer {
    margin-top: var(--space-6);
    border-top: 1px solid var(--line);
    background: var(--bg-deep);
  }

  .site-footer__inner {
    display: flex;
    justify-content: space-between;
    gap: var(--space-8);
    padding-top: var(--space-6);
    padding-bottom: var(--space-6);
  }

  .site-footer__brand {
    max-width: 420px;
  }

  .site-footer__logo {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
    color: var(--ink);
    font-family: var(--font-num);
    font-size: 14px;
    font-weight: 600;
    letter-spacing: 0.1em;
  }

  .site-footer__brand p {
    margin: 0 0 6px;
  }

  .site-footer__nav {
    display: flex;
    gap: clamp(24px, 5vw, 64px);
    flex-wrap: wrap;
  }

  .site-footer__nav > div {
    display: grid;
    align-content: start;
    gap: 7px;
    min-width: 100px;
  }

  .site-footer__heading {
    margin-bottom: 2px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }

  .site-footer__nav a {
    color: var(--ink-soft);
    font-size: 13px;
    font-weight: 400;
    text-decoration: none;
  }

  .site-footer__nav a:hover {
    color: var(--accent-strong);
  }

  @media (max-width: 900px) {
    .site-footer__inner {
      flex-direction: column;
      gap: var(--space-5);
    }
  }
</style>
