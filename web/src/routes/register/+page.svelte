<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, ApiError } from '$lib/api';
  import { refreshSession } from '$lib/auth';
  import AuthPanel from '$lib/ui/layouts/AuthPanel.svelte';
  import Button from '$lib/ui/controls/Button.svelte';

  let username = $state('');
  let password = $state('');
  let confirm = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit() {
    error = null;
    if (username.trim().length < 2) {
      error = 'Username must be at least 2 characters.';
      return;
    }
    if (password.length < 8) {
      error = 'Password must be at least 8 characters.';
      return;
    }
    if (password !== confirm) {
      error = 'Passwords do not match.';
      return;
    }
    busy = true;
    let registered = false;
    try {
      await api.register(username.trim(), password);
      registered = true;
      // Registration succeeds → log straight in (cookie session).
      await api.webLogin(username.trim(), password);
      await refreshSession();
      await goto('/');
    } catch (err) {
      const message =
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : 'registration failed';
      error = registered
        ? `Account created, but automatic login failed (${message}). Please log in manually.`
        : message;
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head>
  <title>Register — Nagoya</title>
</svelte:head>

<AuthPanel
  title="Register"
  description="Create a Nagoya account. Registered accounts can log in here and in the osu!lazer client; osu!stable uses operator-provisioned credentials."
>
  {#if error}
    <p class="notice notice-error" role="alert">{error}</p>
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
        autocapitalize="none"
        spellcheck="false"
      />
      <p class="field-hint">2–32 characters. Shown on profiles and rankings.</p>
    </div>
    <div class="field">
      <label for="register-password">Password</label>
      <input
        id="register-password"
        type="password"
        bind:value={password}
        required
        minlength="8"
        autocomplete="new-password"
      />
      <p class="field-hint">At least 8 characters.</p>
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
    <Button type="submit" variant="primary" disabled={busy}>
      {busy ? 'Creating account…' : 'Create account'}
    </Button>
  </form>

  {#snippet footer()}
    Already registered? <a href="/login">Log in</a>.
    <span class="footer-note">Sessions use secure HttpOnly cookies.</span>
  {/snippet}
</AuthPanel>

<style>
  .footer-note {
    display: block;
    margin-top: 4px;
    color: var(--muted);
    font-size: 12px;
  }
</style>
