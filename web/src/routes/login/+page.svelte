<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, ApiError } from '$lib/api';
  import { refreshSession } from '$lib/auth';
  import AuthPanel from '$lib/ui/layouts/AuthPanel.svelte';
  import Button from '$lib/ui/controls/Button.svelte';

  let username = $state('');
  let password = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit() {
    error = null;
    busy = true;
    try {
      await api.webLogin(username.trim(), password);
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

<AuthPanel
  title="Log in"
  description="Use your Nagoya account. The same credentials work for osu!lazer through the OAuth password grant."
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
      <label for="login-username">Username</label>
      <input
        id="login-username"
        type="text"
        bind:value={username}
        required
        autocomplete="username"
        autocapitalize="none"
        spellcheck="false"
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
      />
    </div>
    <Button type="submit" variant="primary" disabled={busy}>
      {busy ? 'Logging in…' : 'Log in'}
    </Button>
  </form>

  {#snippet footer()}
    No account yet? <a href="/register">Create one</a>.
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
