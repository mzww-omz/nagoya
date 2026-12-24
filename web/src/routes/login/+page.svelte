<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, ApiError } from '$lib/api';
  import { refreshSession } from '$lib/auth';

  let username = $state('');
  let password = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit() {
    error = null;
    busy = true;
    try {
      await api.webLogin(username, password);
      await refreshSession();
      await goto('/');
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

<div class="auth-panel panel">
  <span class="label">Account</span>
  <h1>Log in</h1>
  <p class="muted small">
    Use your Nagoya account. The same credentials work for the osu!lazer client (OAuth2
    password grant). Sessions use secure HttpOnly cookies.
  </p>

  {#if error}
    <p class="notice error" role="alert">{error}</p>
  {/if}

  <form
    onsubmit={(event) => {
      event.preventDefault();
      submit();
    }}
  >
    <div class="field">
      <label for="login-username">Username</label>
      <input id="login-username" type="text" bind:value={username} required autocomplete="username" />
    </div>
    <div class="field">
      <label for="login-password">Password</label>
      <input
        id="login-password"
        type="password"
        bind:value={password}
        required
        autocomplete="current-password"
      />
    </div>
    <button type="submit" disabled={busy}>{busy ? 'Logging in…' : 'Log in'}</button>
  </form>

  <p class="muted small alt">
    No account yet? <a href="/register">Register</a>.
  </p>
</div>

<style>
  .auth-panel {
    max-width: 420px;
    margin: 32px auto;
  }

  .alt {
    margin: 16px 0 0;
  }
</style>
