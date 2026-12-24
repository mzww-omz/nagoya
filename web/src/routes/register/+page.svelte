<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, ApiError } from '$lib/api';
  import { setToken } from '$lib/auth';

  let username = $state('');
  let password = $state('');
  let confirm = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit() {
    error = null;
    if (password !== confirm) {
      error = 'passwords do not match';
      return;
    }
    if (password.length < 8) {
      error = 'password must be at least 8 characters';
      return;
    }
    busy = true;
    try {
      await api.register(username, password);
      // Registration succeeds → log straight in (password grant).
      const tokens = await api.login(username, password);
      setToken(tokens.access_token);
      await goto('/');
    } catch (err) {
      error =
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : 'registration failed';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head>
  <title>Register — Nagoya</title>
</svelte:head>

<div class="auth-panel panel">
  <span class="label">Account</span>
  <h1>Register</h1>
  <p class="muted small">
    Create a Nagoya account. Registered accounts log in here and in the osu!lazer client;
    osu!stable login uses operator-provisioned credentials (ADR-0005 credential kinds).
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
      <label for="register-username">Username</label>
      <input
        id="register-username"
        type="text"
        bind:value={username}
        required
        minlength="2"
        maxlength="32"
        autocomplete="username"
      />
    </div>
    <div class="field">
      <label for="register-password">Password (min. 8 characters)</label>
      <input
        id="register-password"
        type="password"
        bind:value={password}
        required
        minlength="8"
        autocomplete="new-password"
      />
    </div>
    <div class="field">
      <label for="register-confirm">Repeat password</label>
      <input
        id="register-confirm"
        type="password"
        bind:value={confirm}
        required
        minlength="8"
        autocomplete="new-password"
      />
    </div>
    <button type="submit" disabled={busy}>{busy ? 'Creating account…' : 'Create account'}</button>
  </form>

  <p class="muted small alt">
    Already registered? <a href="/login">Log in</a>.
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
