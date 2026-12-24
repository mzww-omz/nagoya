<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, ApiError, type SessionEntry, type WebMeResponse } from '$lib/api';
  import { clearSession, refreshSession, session } from '$lib/auth';
  import Button from '$lib/ui/controls/Button.svelte';
  import Avatar from '$lib/ui/community/Avatar.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import PageHeader from '$lib/ui/navigation/PageHeader.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';
  import {
    formatUnixLocal,
    humanize
  } from '$lib/format';

  let me = $state<WebMeResponse | null>(null);
  let sessions = $state<SessionEntry[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let passwordBusy = $state(false);

  let countryCode = $state('');
  let countryBusy = $state(false);

  let confirmingLogoutAll = $state(false);
  let revokingId = $state<number | null>(null);
  let started = $state(false);

  $effect(() => {
    if (!started && $session.loaded && $session.user) {
      started = true;
      load();
    }
  });

  async function load(keepNotice = false) {
    loading = true;
    error = null;
    if (!keepNotice) notice = null;
    try {
      me = await api.webMe();
      countryCode = me.country_code ?? '';
      const list = await api.webSessions();
      sessions = list.sessions;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load account settings';
    } finally {
      loading = false;
    }
  }

  async function changePassword(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    notice = null;
    if (newPassword.length < 8) {
      error = 'New password must be at least 8 characters.';
      return;
    }
    if (newPassword !== confirmPassword) {
      error = 'New password and confirmation do not match.';
      return;
    }
    passwordBusy = true;
    try {
      await api.webChangePassword(currentPassword, newPassword);
      notice = 'Password changed. Other sessions were revoked.';
      currentPassword = '';
      newPassword = '';
      confirmPassword = '';
      await load(true);
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'password change failed';
    } finally {
      passwordBusy = false;
    }
  }

  async function saveCountry(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    notice = null;
    const code = countryCode.trim().toUpperCase();
    if (code !== '' && !/^[A-Z]{2}$/.test(code)) {
      error = 'Country code must be two letters (ISO 3166-1 alpha-2), or empty to clear.';
      return;
    }
    countryBusy = true;
    try {
      await api.webSetCountry(code === '' ? null : code);
      notice = code === '' ? 'Country cleared.' : `Country set to ${code}.`;
      countryCode = code;
      await refreshSession();
      await load(true);
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'country update failed';
    } finally {
      countryBusy = false;
    }
  }

  async function clearCountry() {
    error = null;
    notice = null;
    countryBusy = true;
    try {
      await api.webSetCountry(null);
      notice = 'Country cleared.';
      countryCode = '';
      await refreshSession();
      await load(true);
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'country update failed';
    } finally {
      countryBusy = false;
    }
  }

  async function revokeSession(id: number) {
    error = null;
    notice = null;
    revokingId = id;
    try {
      await api.webRevokeSession(id);
      notice = 'Session revoked.';
      await load(true);
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to revoke session';
    } finally {
      revokingId = null;
    }
  }

  async function logoutAll() {
    error = null;
    notice = null;
    try {
      await api.webLogoutAll();
      await refreshSession();
      await goto('/');
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'logout failed';
    }
  }

  async function logoutCurrent() {
    try {
      await api.webLogout();
    } catch {
      // Clear local state regardless.
    }
    clearSession();
    await goto('/');
  }

  function roleLabel(user: WebMeResponse): string {
    if (user.is_admin) return 'Administrator';
    if (user.is_moderator) return 'Moderator';
    return 'Player';
  }

  function sessionTone(state: string): 'ok' | 'muted' | 'warn' | 'danger' {
    if (state === 'active') return 'ok';
    if (state === 'expired') return 'warn';
    return 'muted';
  }
</script>

<svelte:head>
  <title>Settings — Nagoya</title>
</svelte:head>

<PageHeader
  title="Settings"
  description="Manage your profile details, country, password and active web sessions."
/>

{#if !$session.loaded}
  <LoadingBlock label="Checking session" lines={4} />
{:else if !$session.user}
  <EmptyState
    title="Sign in to manage your account"
    hint="Settings are only available to signed-in players. Sessions use secure HttpOnly cookies."
  >
    <div class="btn-group">
      <Button href="/login" variant="primary" size="sm">Log in</Button>
      <Button href="/register" variant="secondary" size="sm">Register</Button>
    </div>
  </EmptyState>
{:else if loading && !me}
  <LoadingBlock label="Loading account settings" lines={5} />
{:else if error && !me}
  <ErrorNotice message={error} onretry={() => load()} />
{:else if me}
  <div class="settings-layout">
    <aside class="settings-rail">
      <div class="account-card">
        <Avatar name={me.username} id={me.id} size="md" online={me.is_online} />
        <div class="account-card__text">
          <strong>{me.username}</strong>
          <span class="muted small">{roleLabel(me)}</span>
        </div>
      </div>

      <nav class="settings-nav" aria-label="Settings sections">
        <a href="#profile">Profile</a>
        <a href="#country">Country</a>
        <a href="#password">Password</a>
        <a href="#sessions">Active sessions</a>
      </nav>

      <div class="settings-rail__actions">
        <Button href="/users/{me.id}" variant="secondary" size="sm">View public profile</Button>
        <Button variant="ghost" size="sm" onclick={logoutCurrent}>Log out</Button>
      </div>
    </aside>

    <div class="settings-main">
      {#if error}
        <div class="notice notice-error" role="alert">{error}</div>
      {/if}
      {#if notice}
        <div class="notice notice-ok" role="status">{notice}</div>
      {/if}

      <section id="profile" class="settings-section">
        <div class="settings-section__head">
          <h2>Profile</h2>
          <p class="muted small">Identity shown on profiles, scores and rankings.</p>
        </div>
        <dl class="kv settings-kv">
          <dt>Username</dt>
          <dd>{me.username}</dd>
          <dt>User ID</dt>
          <dd class="num">{me.id}</dd>
          <dt>Role</dt>
          <dd>{roleLabel(me)}</dd>
          <dt>Credential kind</dt>
          <dd>{me.credential_kind === 'raw_password' ? 'Raw password (web / lazer)' : humanize(me.credential_kind)}</dd>
          <dt>Account status</dt>
          <dd>
            {#if me.restricted}
              <Pill tone="danger">Restricted</Pill>
            {:else}
              <Pill tone="ok">Active</Pill>
            {/if}
          </dd>
          <dt>Country</dt>
          <dd>{me.country_code ?? 'Not set'}</dd>
        </dl>
      </section>

      <section id="country" class="settings-section">
        <div class="settings-section__head">
          <h2>Country</h2>
          <p class="muted small">
            Optional ISO 3166-1 alpha-2 code (for example JP, US, DE). Used for country-filtered
            rankings and never inferred from your IP address.
          </p>
        </div>
        <form class="settings-form settings-form--inline" onsubmit={saveCountry}>
          <div class="field">
            <label for="settings-country">Country code</label>
            <input
              id="settings-country"
              class="country-input"
              type="text"
              bind:value={countryCode}
              maxlength="2"
              placeholder="JP"
              autocomplete="off"
            />
          </div>
          <div class="btn-group">
            <Button type="submit" variant="primary" size="sm" disabled={countryBusy}>
              {countryBusy ? 'Saving…' : 'Save country'}
            </Button>
            {#if me.country_code}
              <Button variant="secondary" size="sm" disabled={countryBusy} onclick={clearCountry}>Clear</Button>
            {/if}
          </div>
        </form>
      </section>

      <section id="password" class="settings-section">
        <div class="settings-section__head">
          <h2>Change password</h2>
          <p class="muted small">
            Changing your password revokes all other sessions. Your current session stays active.
          </p>
        </div>
        <form class="settings-form" onsubmit={changePassword}>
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
          <div class="field-row">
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
              <p class="field-hint">At least 8 characters.</p>
            </div>
            <div class="field">
              <label for="confirm-password">Confirm new password</label>
              <input
                id="confirm-password"
                type="password"
                bind:value={confirmPassword}
                required
                minlength="8"
                autocomplete="new-password"
              />
            </div>
          </div>
          <Button type="submit" variant="primary" size="sm" disabled={passwordBusy}>
            {passwordBusy ? 'Changing…' : 'Change password'}
          </Button>
        </form>
      </section>

      <section id="sessions" class="settings-section">
        <div class="settings-section__head">
          <h2>Active sessions</h2>
          <p class="muted small">
            Sessions signed in to the web platform and game clients. Revoke anything you do not
            recognise.
          </p>
        </div>

        {#if sessions.length === 0}
          <EmptyState title="No active sessions" hint="No sessions are currently recorded for this account." />
        {:else}
          <div class="table-scroll">
            <table class="data sessions-table">
              <thead>
                <tr>
                  <th>Client</th>
                  <th>State</th>
                  <th class="hide-sm">Created</th>
                  <th class="hide-sm">Last seen</th>
                  <th class="hide-sm">Expires</th>
                  <th></th>
                </tr>
              </thead>
              <tbody>
                {#each sessions as s (s.id)}
                  <tr class={s.current ? 'current-row' : ''}>
                    <td>
                      <div class="session-client">
                        <span>{humanize(s.client)}</span>
                        {#if s.current}<Pill tone="accent">Current</Pill>{/if}
                      </div>
                    </td>
                    <td>
                      <Pill tone={sessionTone(s.state)}>{humanize(s.state)}</Pill>
                    </td>
                    <td class="num hide-sm">{formatUnixLocal(s.created_at)}</td>
                    <td class="num hide-sm">{formatUnixLocal(s.last_seen_at)}</td>
                    <td class="num hide-sm">{formatUnixLocal(s.expires_at)}</td>
                    <td class="action-cell">
                      {#if !s.current && s.state === 'active'}
                        <Button
                          variant="secondary"
                          size="sm"
                          disabled={revokingId === s.id}
                          onclick={() => revokeSession(s.id)}
                        >
                          {revokingId === s.id ? 'Revoking…' : 'Revoke'}
                        </Button>
                      {:else if s.current}
                        <span class="muted tiny">This device</span>
                      {/if}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}

        <div class="danger-zone">
          <div>
            <h3>Sign out everywhere</h3>
            <p class="muted small">
              Revokes every active session for this account, including the current one.
            </p>
          </div>
          {#if confirmingLogoutAll}
            <div class="btn-group">
              <Button variant="danger" size="sm" onclick={logoutAll}>Yes, log out all</Button>
              <Button variant="secondary" size="sm" onclick={() => (confirmingLogoutAll = false)}>Cancel</Button>
            </div>
          {:else}
            <Button variant="danger" size="sm" onclick={() => (confirmingLogoutAll = true)}>Log out all sessions</Button>
          {/if}
        </div>
      </section>
    </div>
  </div>
{:else}
  <EmptyState title="Settings unavailable" hint="The account settings could not be loaded." />
{/if}

<style>
  .settings-layout {
    display: grid;
    grid-template-columns: 220px minmax(0, 1fr);
    gap: var(--space-8);
    align-items: start;
  }

  .settings-rail {
    display: grid;
    gap: var(--space-4);
    position: sticky;
    top: calc(var(--header-height) + 18px);
  }

  .account-card {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }

  .account-card__text {
    display: grid;
    min-width: 0;
  }

  .account-card__text strong {
    overflow: hidden;
    font-size: 14px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .settings-nav {
    display: grid;
    gap: 2px;
  }

  .settings-nav a {
    padding: 6px 0;
    color: var(--ink-soft);
    font-size: 13px;
    font-weight: 500;
    text-decoration: none;
  }

  .settings-nav a:hover {
    color: var(--accent-strong);
  }

  .settings-rail__actions {
    display: grid;
    gap: 6px;
  }

  .settings-main {
    min-width: 0;
  }

  .settings-section {
    padding-bottom: 22px;
    margin-bottom: 22px;
    border-bottom: 1px solid var(--line-soft);
    scroll-margin-top: calc(var(--header-height) + 16px);
  }

  .settings-section:last-child {
    border-bottom: 0;
    margin-bottom: 0;
  }

  .settings-section__head {
    margin-bottom: var(--space-4);
  }

  .settings-section__head h2 {
    margin-bottom: 3px;
    font-size: 16px;
    font-weight: 600;
  }

  .settings-section__head p {
    margin: 0;
    max-width: 72ch;
  }

  .settings-kv {
    max-width: 520px;
    grid-template-columns: 160px 1fr;
    font-size: 14px;
  }

  .settings-form {
    display: grid;
    gap: 4px;
    max-width: 560px;
  }

  .settings-form--inline {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 12px;
  }

  .settings-form--inline .field {
    margin-bottom: 0;
  }

  .settings-form--inline .btn-group {
    padding-bottom: 1px;
  }

  .country-input {
    width: 84px;
    text-align: center;
    font-family: var(--font-num);
    font-weight: 600;
  }

  .field-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .sessions-table {
    min-width: 640px;
  }

  .current-row {
    background: var(--accent-soft);
  }

  .session-client {
    display: flex;
    align-items: center;
    gap: 7px;
    font-weight: 600;
  }

  .action-cell {
    text-align: right;
    white-space: nowrap;
  }

  .danger-zone {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    margin-top: var(--space-4);
    padding: 12px 14px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius);
    background: var(--danger-soft);
  }

  .danger-zone h3 {
    margin: 0 0 2px;
    font-size: 14px;
  }

  .danger-zone p {
    margin: 0;
  }

  @media (max-width: 860px) {
    .settings-layout {
      grid-template-columns: 1fr;
      gap: var(--space-5);
    }

    .settings-rail {
      position: static;
      grid-template-columns: auto 1fr;
      align-items: center;
    }

    .settings-nav {
      display: flex;
      flex-wrap: wrap;
      justify-content: flex-end;
      column-gap: 16px;
      row-gap: 4px;
    }

    .settings-nav a {
      padding: 4px 0;
    }

    .settings-rail__actions {
      grid-column: 1 / -1;
      display: flex;
      flex-wrap: wrap;
    }
  }

  @media (max-width: 560px) {
    .settings-rail {
      grid-template-columns: 1fr;
    }

    .settings-nav {
      justify-content: flex-start;
    }

    .settings-kv {
      grid-template-columns: 120px 1fr;
    }

    .field-row {
      grid-template-columns: 1fr;
    }

    .hide-sm {
      display: none;
    }

    .sessions-table {
      min-width: 0;
    }
  }
</style>
