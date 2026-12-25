<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, ApiError } from '$lib/api';
  import { refreshSession } from '$lib/auth';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';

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
      await api.register(username.trim(), password);
      await api.webLogin(username.trim(), password);
      await refreshSession();
      await goto('/settings');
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

<PageHeader title="register" icon="user" />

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
        <h2>Create an account</h2>
        <p class="auth-card__intro">
          Registered accounts log in here and in the osu!lazer client. osu!stable login uses
          operator-provisioned credentials.
        </p>

        {#if error}
          <p class="notice notice--error" role="alert">{error}</p>
        {/if}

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
            placeholder="2–32 characters"
          />
          <span class="field__hint">Letters, numbers and limited punctuation; must be unique.</span>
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
            placeholder="at least 8 characters"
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
            placeholder="repeat your password"
          />
        </div>
        <button type="submit" class="btn btn--primary btn--block" disabled={busy}>
          <Icon name="user" /> {busy ? 'Creating account…' : 'Create account'}
        </button>

        <p class="auth-card__alt">Already registered? <a href="/login">Log in</a>.</p>
      </form>

      <aside class="auth-aside" aria-label="Account information">
        <div class="surface-panel">
          <div class="surface-panel__head"><h2>credential kinds</h2></div>
          <div class="info-row">
            <span class="info-row__label">Web / lazer accounts</span>
            <span class="info-row__value">raw password</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">osu!stable accounts</span>
            <span class="info-row__value">operator provisioned</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Stored password</span>
            <span class="info-row__value">Argon2id hash</span>
          </div>
        </div>
        <div class="surface-panel surface-panel--soft">
          <p class="section-head p-small">
            Registration can be disabled by the server operator. If creation fails, check
            <a href="/status">server status</a> or contact the operator.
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
