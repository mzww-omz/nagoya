<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, type SessionEntry, type WebMeResponse } from '$lib/api';
  import { session, refreshSession } from '$lib/auth';

  let me = $state<WebMeResponse | null>(null);
  let sessions = $state<SessionEntry[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  // Password change form
  let currentPassword = $state('');
  let newPassword = $state('');
  let passwordBusy = $state(false);

  // Country form
  let countryCode = $state('');
  let countryBusy = $state(false);

  onMount(async () => {
    await load();
  });

  async function load() {
    loading = true;
    error = null;
    try {
      me = await api.webMe();
      countryCode = me.country_code ?? '';
      const list = await api.webSessions();
      sessions = list.sessions;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load settings';
    } finally {
      loading = false;
    }
  }

  async function changePassword() {
    error = null;
    notice = null;
    passwordBusy = true;
    try {
      await api.webChangePassword(currentPassword, newPassword);
      notice = 'Password changed. Other sessions were revoked.';
      currentPassword = '';
      newPassword = '';
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'password change failed';
    } finally {
      passwordBusy = false;
    }
  }

  async function saveCountry() {
    error = null;
    notice = null;
    countryBusy = true;
    try {
      const code = countryCode.trim().toUpperCase();
      await api.webSetCountry(code === '' ? null : code);
      notice = code === '' ? 'Country cleared.' : `Country set to ${code}.`;
      await refreshSession();
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'country update failed';
    } finally {
      countryBusy = false;
    }
  }

  async function revokeSession(id: number) {
    error = null;
    notice = null;
    try {
      await api.webRevokeSession(id);
      notice = 'Session revoked.';
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to revoke session';
    }
  }

  async function logoutAll() {
    error = null;
    try {
      await api.webLogoutAll();
      await refreshSession();
      window.location.href = '/';
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'logout failed';
    }
  }

  function formatTime(unix: number): string {
    return new Date(unix * 1000).toLocaleString();
  }
</script>

<svelte:head>
  <title>Settings — Nagoya</title>
</svelte:head>

{#if $session.loaded && !$session.user}
  <div class="panel">
    <h1>Settings</h1>
    <p class="muted">You must be logged in to view settings. <a href="/login">Log in</a>.</p>
  </div>
{:else}
  <span class="label">Account</span>
  <h1>Settings</h1>

  {#if error}
    <p class="notice error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="notice ok" role="status">{notice}</p>
  {/if}

  {#if loading}
    <p class="muted">Loading…</p>
  {:else if me}
    <div class="grid">
      <!-- Profile section -->
      <section class="panel">
        <h2>Profile</h2>
        <dl class="detail-list">
          <dt>Username</dt>
          <dd>{me.username}</dd>
          <dt>User ID</dt>
          <dd class="num">{me.id}</dd>
          <dt>Moderator</dt>
          <dd>{me.is_moderator ? 'Yes' : 'No'}</dd>
          <dt>Credential kind</dt>
          <dd>{me.credential_kind}</dd>
        </dl>
      </section>

      <!-- Country section -->
      <section class="panel">
        <h2>Country</h2>
        <p class="muted small">
          Optional ISO 3166-1 alpha-2 code (e.g. US, DE, JP). Used for country-filtered
          rankings. Never inferred from your IP address.
        </p>
        <form
          onsubmit={(e) => {
            e.preventDefault();
            saveCountry();
          }}
        >
          <div class="field">
            <label for="country">Country code</label>
            <input
              id="country"
              type="text"
              bind:value={countryCode}
              maxlength="2"
              placeholder="US"
              autocomplete="off"
            />
          </div>
          <button type="submit" disabled={countryBusy}>
            {countryBusy ? 'Saving…' : 'Save country'}
          </button>
        </form>
      </section>

      <!-- Password change section -->
      <section class="panel">
        <h2>Change password</h2>
        <p class="muted small">
          Changing your password revokes all other sessions. Your current session stays
          active.
        </p>
        <form
          onsubmit={(e) => {
            e.preventDefault();
            changePassword();
          }}
        >
          <div class="field">
            <label for="current-password">Current password</label>
            <input
              id="current-password"
              type="password"
              bind:value={currentPassword}
              required
              autocomplete="current-password"
            />
          </div>
          <div class="field">
            <label for="new-password">New password</label>
            <input
              id="new-password"
              type="password"
              bind:value={newPassword}
              required
              minlength="8"
              autocomplete="new-password"
            />
          </div>
          <button type="submit" disabled={passwordBusy}>
            {passwordBusy ? 'Changing…' : 'Change password'}
          </button>
        </form>
      </section>

      <!-- Sessions section -->
      <section class="panel wide">
        <h2>Active sessions</h2>
        {#if sessions.length === 0}
          <p class="muted">No active sessions.</p>
        {:else}
          <table class="data-table">
            <thead>
              <tr>
                <th>Client</th>
                <th>State</th>
                <th>Created</th>
                <th>Last seen</th>
                <th>Expires</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {#each sessions as s (s.id)}
                <tr>
                  <td>{s.client}{s.current ? ' (current)' : ''}</td>
                  <td>{s.state}</td>
                  <td class="num">{formatTime(s.created_at)}</td>
                  <td class="num">{formatTime(s.last_seen_at)}</td>
                  <td class="num">{formatTime(s.expires_at)}</td>
                  <td>
                    {#if !s.current && s.state === 'active'}
                      <button class="link-button" onclick={() => revokeSession(s.id)}>
                        Revoke
                      </button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
        <p class="actions">
          <button class="danger" onclick={logoutAll}>Log out all sessions</button>
        </p>
      </section>
    </div>
  {/if}
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 16px;
    margin-top: 16px;
  }

  .wide {
    grid-column: 1 / -1;
  }

  h2 {
    font-size: 14px;
    text-transform: uppercase;
    letter-spacing: 0.1em;
    margin: 0 0 12px;
  }

  .detail-list {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 16px;
    margin: 0;
    font-size: 14px;
  }

  .detail-list dt {
    color: var(--muted);
    font-weight: 700;
  }

  .detail-list dd {
    margin: 0;
  }

  .actions {
    margin-top: 16px;
  }

  .danger {
    background: var(--danger, #b3261e);
    color: #fff;
  }
</style>
