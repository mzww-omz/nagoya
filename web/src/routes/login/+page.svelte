<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { api, ApiError } from '$lib/api';
  import { refreshSession } from '$lib/auth';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';

  let username = $state('');
  let password = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  function nextTarget(): string {
    const raw = page.url.searchParams.get('next');
    if (!raw || !raw.startsWith('/') || raw.startsWith('//')) return '/';
    return raw;
  }

  async function submit() {
    error = null;
    busy = true;
    try {
      await api.webLogin(username.trim(), password);
      await refreshSession();
      await goto(nextTarget());
    } catch (err) {
      error =
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : 'login failed';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head>
  <title>Log in — Nagoya</title>
</svelte:head>

<PageHeader title="log in" icon="login" />

<main class="page-content" id="main-content">
  <section class="page-section">
    <div class="auth-layout">
      <form
        class="auth-card"
        onsubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <h2>Welcome back</h2>
        <p class="auth-card__intro">
          Use your Nagoya account. The same credentials work for the osu!lazer client; web
          sessions use HttpOnly cookies.
        </p>

        {#if error}
          <p class="notice notice--error" role="alert">{error}</p>
        {/if}

        <div class="field">
          <label for="login-username">Username</label>
          <input
            id="login-username"
            type="text"
            bind:value={username}
            required
            autocomplete="username"
            placeholder="your username"
          />
        </div>
        <div class="field">
          <label for="login-password">Password</label>
          <input
            id="login-password"
            type="password"
            bind:value={password}
            required
            autocomplete="current-password"
            placeholder="your password"
          />
        </div>
        <button type="submit" class="btn btn--primary btn--block" disabled={busy}>
          <Icon name="login" /> {busy ? 'Logging in…' : 'Log in'}
        </button>

        <p class="auth-card__alt">No account yet? <a href="/register">Register</a>.</p>
      </form>

      <aside class="auth-aside" aria-label="Account information">
        <div class="surface-panel">
          <div class="surface-panel__head"><h2>account access</h2></div>
          <div class="info-row">
            <span class="info-row__label">Web session</span>
            <span class="info-row__value">HttpOnly cookie</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">CSRF protection</span>
            <span class="info-row__value">double-submit token</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">osu!lazer login</span>
            <span class="info-row__value">OAuth2 password grant</span>
          </div>
        </div>
        <div class="surface-panel surface-panel--soft">
          <div class="surface-panel__head"><h2>need help?</h2></div>
          <p class="section-head p-small">
            Check the <a href="/status">server status</a> page for operational information, or
            create an account on the <a href="/register">registration</a> page.
          </p>
        </div>
      </aside>
    </div>
  </section>
</main>

<style>
  .section-head.p-small {
    color: var(--l2);
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.5;
  }

  .p-small a {
    color: var(--h1-soft);
    font-weight: 700;
  }
</style>
