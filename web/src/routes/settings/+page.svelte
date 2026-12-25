<script lang="ts">
  import { goto } from '$app/navigation';
  import { onMount } from 'svelte';
  import { api, ApiError, type SessionEntry, type UserPreferences, type WebMeResponse } from '$lib/api';
  import { refreshSession, session } from '$lib/auth';
  import { formatUnix } from '$lib/format';
  import Avatar from '$lib/components/Avatar.svelte';
  import CountryFlag from '$lib/components/CountryFlag.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import ImageUploadField from '$lib/components/ImageUploadField.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let me = $state<WebMeResponse | null>(null);
  let avatarUrl = $state<string | null>(null);
  let coverUrl = $state<string | null>(null);
  let sessions = $state<SessionEntry[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let authRequired = $state(false);

  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let passwordBusy = $state(false);
  let passwordError = $state<string | null>(null);

  let countryCode = $state('');
  let countryBusy = $state(false);

  let prefs = $state<UserPreferences | null>(null);
  let prefsBusy = $state(false);
  let prefsError = $state<string | null>(null);
  let prefsNotice = $state<string | null>(null);

  let showRevoked = $state(false);
  let revokingId = $state<number | null>(null);
  let confirmingLogoutAll = $state(false);
  let loggingOutAll = $state(false);

  const activeSessions = $derived(sessions.filter((item) => item.state === 'active'));
  const revokedSessions = $derived(sessions.filter((item) => item.state !== 'active'));
  const visibleSessions = $derived(showRevoked ? sessions : activeSessions);

  onMount(() => {
    void load();
  });

  async function load() {
    loading = true;
    error = null;
    try {
      me = await api.webMe();
      avatarUrl = me.avatar_url ?? null;
      coverUrl = me.profile_cover_url ?? null;
      countryCode = me.country_code ?? '';
      const list = await api.webSessions();
      sessions = list.sessions;
      try {
        prefs = await api.preferences();
      } catch {
        prefs = null;
      }
      authRequired = false;
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) {
        authRequired = true;
      } else {
        error = err instanceof ApiError ? err.message : 'failed to load settings';
      }
    } finally {
      loading = false;
    }
  }

  async function saveCountry() {
    error = null;
    notice = null;
    const code = countryCode.trim().toUpperCase();
    if (code && !/^[A-Z]{2}$/.test(code)) {
      error = 'Country code must be two letters (ISO 3166-1 alpha-2), for example JP.';
      return;
    }
    countryBusy = true;
    try {
      const response = await api.webSetCountry(code === '' ? null : code);
      countryCode = response.country_code ?? '';
      notice = code === '' ? 'Country cleared from your profile.' : `Country set to ${code}.`;
      await refreshSession();
      me = await api.webMe();
      avatarUrl = me.avatar_url ?? null;
      coverUrl = me.profile_cover_url ?? null;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'country update failed';
    } finally {
      countryBusy = false;
    }
  }

  async function savePreferences() {
    if (!prefs) return;
    prefsBusy = true;
    prefsError = null;
    prefsNotice = null;
    try {
      prefs = await api.updatePreferences(prefs);
      prefsNotice = 'Preferences saved.';
    } catch (err) {
      prefsError = err instanceof ApiError ? err.message : 'failed to save preferences';
    } finally {
      prefsBusy = false;
    }
  }

  async function changePassword() {
    passwordError = null;
    error = null;
    notice = null;
    if (newPassword.length < 8) {
      passwordError = 'New password must be at least 8 characters.';
      return;
    }
    if (newPassword !== confirmPassword) {
      passwordError = 'New passwords do not match.';
      return;
    }
    passwordBusy = true;
    try {
      await api.webChangePassword(currentPassword, newPassword);
      notice = 'Password changed. Other sessions were revoked.';
      currentPassword = '';
      newPassword = '';
      confirmPassword = '';
      const list = await api.webSessions();
      sessions = list.sessions;
    } catch (err) {
      passwordError = err instanceof ApiError ? err.message : 'password change failed';
    } finally {
      passwordBusy = false;
    }
  }

  async function revokeSession(id: number) {
    error = null;
    notice = null;
    revokingId = id;
    try {
      await api.webRevokeSession(id);
      notice = 'Session revoked.';
      const list = await api.webSessions();
      sessions = list.sessions;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to revoke session';
    } finally {
      revokingId = null;
    }
  }

  async function logoutAll() {
    error = null;
    notice = null;
    loggingOutAll = true;
    try {
      await api.webLogoutAll();
      await refreshSession();
      await goto('/login');
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'logout failed';
      loggingOutAll = false;
      confirmingLogoutAll = false;
    }
  }
</script>

<svelte:head>
  <title>Settings — Nagoya</title>
</svelte:head>

<PageHeader title="settings" icon="settings" />

<main class="page-content" id="main-content">
  {#if loading}
    <section class="page-section">
      <StatePanel kind="loading" title="Loading account settings…" />
    </section>
  {:else if authRequired || (!$session.user && !me)}
    <section class="page-section">
      <StatePanel
        kind="auth"
        title="Log in to manage your account"
        description="Account settings, password changes and session management require a signed-in web session."
        actionLabel="Log in"
        href="/login?next=/settings"
      />
    </section>
  {:else if error && !me}
    <section class="page-section">
      <StatePanel kind="error" title="Settings could not be loaded" description={error} actionLabel="Try again" onaction={() => load()} />
    </section>
  {:else if me}
    <section class="page-section" aria-label="Account summary">
      <div class="profile-hero">
        <div class="profile-hero__body profile-hero__body--settings">
          <div class="profile-hero__avatar">
            <Avatar user={{ username: me.username, avatar_url: avatarUrl ?? undefined }} size={64} />
          </div>
          <div class="profile-hero__identity">
            <div class="profile-hero__name-row">
              <h2 class="profile-hero__name">{me.username}</h2>
              {#if me.is_admin}
                <span class="pill">administrator</span>
              {:else if me.is_moderator}
                <span class="pill">moderator</span>
              {:else}
                <span class="pill pill--soft">member</span>
              {/if}
              {#if me.restricted}<span class="pill">restricted</span>{/if}
            </div>
            <div class="profile-hero__meta">
              <CountryFlag code={me.country_code} />
              <span>user #{me.id}</span>
              <span aria-hidden="true">·</span>
              <span>credential: {me.credential_kind}</span>
              <span aria-hidden="true">·</span>
              <span>joined {formatUnix(me.created_at)}</span>
            </div>
          </div>
          <div class="profile-hero__badges">
            <a class="btn btn--secondary btn--sm" href="/users/{me.id}">view profile</a>
          </div>
        </div>
      </div>
    </section>

    {#if error}
      <p class="notice notice--error page-notice" role="alert">{error}</p>
    {/if}
    {#if notice}
      <p class="notice notice--success page-notice" role="status">{notice}</p>
    {/if}

    <section class="page-section" id="profile-media" aria-labelledby="profile-media-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="profile-media-heading">profile media</h2>
          <p>Upload an avatar and profile cover with a live crop preview. Images are validated, re-encoded without metadata and served from stable media URLs.</p>
        </div>
      </div>
      <div class="surface-panel profile-media-panel">
        <ImageUploadField
          kind="avatar"
          title="avatar"
          currentUrl={avatarUrl}
          onchange={(url) => {
            avatarUrl = url;
            if (me) me = { ...me, avatar_url: url };
          }}
        />
        <div class="profile-media-divider" role="presentation"></div>
        <ImageUploadField
          kind="profile_cover"
          title="profile cover"
          currentUrl={coverUrl}
          onchange={(url) => {
            coverUrl = url;
            if (me) me = { ...me, profile_cover_url: url };
          }}
        />
      </div>
    </section>

    <section class="page-section">
      <div class="page-section__head">
        <div class="section-head">
          <h2>account settings</h2>
          <p>Country and password controls for your Nagoya account.</p>
        </div>
      </div>
      <div class="form-grid">
        <section class="form-panel">
          <h2>Country</h2>
          <p class="form-panel__hint">
            Optional ISO 3166-1 alpha-2 code (e.g. JP, US, DE). Used for country-filtered rankings.
            It is never inferred from your IP address.
          </p>
          <form
            onsubmit={(event) => {
              event.preventDefault();
              saveCountry();
            }}
          >
            <div class="field">
              <label for="country-code">Country code</label>
              <div class="input-group">
                <CountryFlag code={countryCode.trim().toUpperCase()} />
                <input
                  id="country-code"
                  type="text"
                  bind:value={countryCode}
                  maxlength="2"
                  placeholder="JP"
                  autocomplete="off"
                  aria-describedby="country-hint"
                />
              </div>
              <span class="field__hint" id="country-hint">Two letters or empty to clear.</span>
            </div>
            <div class="form-actions">
              <button type="submit" class="btn btn--primary" disabled={countryBusy}>
                {countryBusy ? 'Saving…' : 'Save country'}
              </button>
            </div>
          </form>
        </section>

        <section class="form-panel">
          <h2>Change password</h2>
          <p class="form-panel__hint">
            Changing your password revokes all other sessions. Your current session stays active.
          </p>
          {#if passwordError}
            <p class="notice notice--error" role="alert">{passwordError}</p>
          {/if}
          <form
            onsubmit={(event) => {
              event.preventDefault();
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
              </div>
              <div class="field">
                <label for="confirm-password">Repeat new password</label>
                <input
                  id="confirm-password"
                  type="password"
                  bind:value={confirmPassword}
                  required
                  autocomplete="new-password"
                />
              </div>
            </div>
            <div class="form-actions">
              <button type="submit" class="btn btn--primary" disabled={passwordBusy}>
                {passwordBusy ? 'Changing…' : 'Change password'}
              </button>
            </div>
          </form>
        </section>
      </div>
    </section>

    <section class="page-section" id="notification-preferences" aria-labelledby="notification-preferences-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="notification-preferences-heading">notification preferences</h2>
          <p>Choose which community activity generates notifications for your account. Disabled categories are not generated at all — they never appear in your notification list.</p>
        </div>
      </div>
      {#if prefs}
        <div class="surface-panel prefs-panel">
          {#if prefsError}
            <p class="notice notice--error" role="alert">{prefsError}</p>
          {/if}
          {#if prefsNotice}
            <p class="notice notice--success" role="status">{prefsNotice}</p>
          {/if}
          <label class="prefs-check">
            <input type="checkbox" bind:checked={prefs.notify_private_messages} />
            <span>
              <strong>Direct messages</strong>
              <span class="field__hint">Notify me when someone sends me a private message while I am away.</span>
            </span>
          </label>
          <label class="prefs-check">
            <input type="checkbox" bind:checked={prefs.notify_mentions} />
            <span>
              <strong>Channel mentions</strong>
              <span class="field__hint">Notify me when someone mentions my username in a public channel.</span>
            </span>
          </label>
          <label class="prefs-check">
            <input type="checkbox" bind:checked={prefs.notify_social} />
            <span>
              <strong>Community & moderation</strong>
              <span class="field__hint">Room invitations, report resolutions and moderation updates.</span>
            </span>
          </label>
          <div class="form-actions">
            <button type="button" class="btn btn--primary" disabled={prefsBusy} onclick={savePreferences}>
              {prefsBusy ? 'Saving…' : 'Save notification preferences'}
            </button>
          </div>
        </div>
      {:else}
        <div class="surface-panel">
          <p class="field__hint">Notification preferences are unavailable on this server.</p>
        </div>
      {/if}
    </section>

    <section class="page-section" id="privacy" aria-labelledby="privacy-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="privacy-heading">privacy</h2>
          <p>Control who can see your profile and online state, and who can contact you. Moderators retain access for moderation duties.</p>
        </div>
      </div>
      {#if prefs}
        <div class="surface-panel prefs-panel">
          <div class="field">
            <label for="profile-visibility">Profile visibility</label>
            <select id="profile-visibility" bind:value={prefs.profile_visibility}>
              <option value="public">Everyone (default)</option>
              <option value="friends">Friends only</option>
              <option value="private">Only me (and moderators)</option>
            </select>
            <span class="field__hint">Who can view your profile page. Hidden profiles answer “not found” to everyone else and are excluded from user search.</span>
          </div>
          <div class="field">
            <label for="presence-visibility">Online presence</label>
            <select id="presence-visibility" bind:value={prefs.presence_visibility}>
              <option value="public">Everyone (default)</option>
              <option value="friends">Friends only</option>
              <option value="hidden">Hidden — appear offline</option>
            </select>
            <span class="field__hint">Who sees you as online. You always see your own state.</span>
          </div>
          <div class="field">
            <label for="pm-permissions">Direct messages</label>
            <select id="pm-permissions" bind:value={prefs.pm_permissions}>
              <option value="everyone">Everyone</option>
              <option value="friends">Friends only (default)</option>
              <option value="none">Nobody</option>
            </select>
            <span class="field__hint">Who may send you private messages. Blocked users are always refused regardless of this setting.</span>
          </div>
          <div class="field">
            <label for="invite-permissions">Multiplayer invitations</label>
            <select id="invite-permissions" bind:value={prefs.invite_permissions}>
              <option value="everyone">Everyone (default)</option>
              <option value="friends">Friends only</option>
              <option value="none">Nobody</option>
            </select>
            <span class="field__hint">Who may invite you to multiplayer rooms.</span>
          </div>
          <div class="form-actions">
            <button type="button" class="btn btn--primary" disabled={prefsBusy} onclick={savePreferences}>
              {prefsBusy ? 'Saving…' : 'Save privacy settings'}
            </button>
          </div>
        </div>
      {:else}
        <div class="surface-panel">
          <p class="field__hint">Privacy settings are unavailable on this server.</p>
        </div>
      {/if}
    </section>

    <section class="page-section" id="sessions" aria-labelledby="sessions-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="sessions-heading">active sessions</h2>
          <p>Web, osu!stable and osu!lazer sessions attached to this account. Revoked sessions stay listed for reference.</p>
        </div>
        <span class="surface-panel__meta">
          {activeSessions.length} active{revokedSessions.length > 0 ? ` · ${revokedSessions.length} revoked` : ''}
        </span>
      </div>
      <div class="surface-panel">
        {#if activeSessions.length === 0 && revokedSessions.length === 0}
          <StatePanel kind="empty" icon="key" title="No active sessions" description="No sessions are associated with this account." />
        {:else if visibleSessions.length === 0}
          <StatePanel kind="empty" icon="key" title="No active sessions" description="Only revoked sessions remain." />
        {:else}
          <div class="session-list">
            {#each visibleSessions as item (item.id)}
              <div class="session-row {item.current ? 'is-current' : ''}">
                <div class="session-row__main">
                  <div class="session-row__title">
                    <span>{item.client}</span>
                    {#if item.current}<span class="pill pill--playing">current</span>{/if}
                    <span class="pill pill--soft">{item.state}</span>
                  </div>
                  <span class="session-row__meta">
                    created {formatUnix(item.created_at)} · last seen {formatUnix(item.last_seen_at)} · expires {formatUnix(item.expires_at)}
                  </span>
                </div>
                <div class="session-row__actions">
                  {#if !item.current && item.state === 'active'}
                    <button
                      type="button"
                      class="btn btn--secondary btn--sm"
                      disabled={revokingId === item.id}
                      onclick={() => revokeSession(item.id)}
                    >
                      {revokingId === item.id ? 'revoking…' : 'revoke'}
                    </button>
                  {:else if item.current}
                    <span class="surface-panel__meta">this browser</span>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
        <div class="row-actions sessions-actions">
          {#if revokedSessions.length > 0}
            <button type="button" class="btn btn--ghost btn--sm" onclick={() => (showRevoked = !showRevoked)}>
              {showRevoked ? 'hide revoked sessions' : `show revoked sessions (${revokedSessions.length})`}
            </button>
          {/if}
          {#if confirmingLogoutAll}
            <span class="field__hint">Revoke every session, including this browser?</span>
            <button type="button" class="btn btn--danger btn--sm" disabled={loggingOutAll} onclick={logoutAll}>
              {loggingOutAll ? 'logging out…' : 'yes, log out all sessions'}
            </button>
            <button type="button" class="btn btn--ghost btn--sm" onclick={() => (confirmingLogoutAll = false)}>
              cancel
            </button>
          {:else}
            <button type="button" class="btn btn--danger btn--sm" onclick={() => (confirmingLogoutAll = true)}>
              <Icon name="logout" /> log out all sessions
            </button>
          {/if}
        </div>
      </div>
    </section>
  {/if}
</main>

<style>
  .page-notice {
    margin-bottom: 10px;
  }

  .prefs-panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .prefs-check {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
  }

  .prefs-check input[type='checkbox'] {
    margin-top: 3px;
    width: 15px;
    height: 15px;
    accent-color: var(--h1);
    cursor: pointer;
  }

  .prefs-check span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .prefs-check strong {
    color: var(--c1);
    font-size: 13px;
    font-weight: 700;
  }

  .profile-hero__body--settings {
    margin-top: 0;
    padding-top: 14px;
  }

  .profile-hero__avatar :global(.avatar) {
    width: 64px;
    height: 64px;
  }

  .session-row__actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .sessions-actions {
    margin-top: 12px;
  }

  .profile-media-panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .profile-media-divider {
    height: 1px;
    background: hsl(var(--hue) 20% 60% / 0.14);
  }
</style>
