<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    ApiError,
    type ModAction,
    type ModOverview,
    type ModReport,
    type UserCompact
  } from '$lib/api';
  import { session } from '$lib/auth';
  import { formatUnix } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import PlayerIdentity from '$lib/components/PlayerIdentity.svelte';
  import SectionTabs from '$lib/components/SectionTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  type ModTab = 'reports' | 'audit' | 'actions';
  type ReportActionMode = 'resolve' | 'dismiss' | 'restrict' | 'silence';

  let overview = $state<ModOverview | null>(null);
  let reports = $state<ModReport[]>([]);
  let actions = $state<ModAction[]>([]);
  let loading = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let tab = $state<ModTab>('reports');
  let reportFilter = $state('open');

  let expanded = $state<{ reportId: number; mode: ReportActionMode } | null>(null);
  let note = $state('');
  let durationSecs = $state('300');

  let userCache = $state<Record<number, UserCompact | null>>({});
  let pendingUsers = new Set<number>();

  let targetUserId = $state('');
  let selectedAction = $state('restrict');
  let actionReason = $state('');
  let actionDuration = $state('300');

  const tabs = [
    { id: 'reports', label: 'reports', icon: 'flag' },
    { id: 'audit', label: 'audit log', icon: 'list' },
    { id: 'actions', label: 'user actions', icon: 'user' }
  ];

  const canModerate = $derived(Boolean($session.user?.is_moderator));
  const canAdmin = $derived(Boolean($session.user?.is_admin));

  onMount(() => {
    if (canModerate) void load();
  });

  $effect(() => {
    if ($session.loaded && canModerate && !loading && overview === null) void load();
  });

  async function ensureUsers(ids: number[]) {
    const missing = [...new Set(ids)].filter((id) => !(id in userCache) && !pendingUsers.has(id));
    if (missing.length === 0) return;
    for (const id of missing) pendingUsers.add(id);
    const resolved = await Promise.all(
      missing.map(async (id) => {
        try {
          const user = await api.user(String(id));
          return [id, user] as const;
        } catch {
          return [id, null] as const;
        }
      })
    );
    const next = { ...userCache };
    for (const [id, user] of resolved) {
      next[id] = user;
      pendingUsers.delete(id);
    }
    userCache = next;
  }

  async function load() {
    if (!canModerate) return;
    loading = true;
    error = null;
    try {
      overview = await api.modOverview();
      const reportResponse = await api.modReports(reportFilter || undefined);
      reports = reportResponse.reports;
      const actionResponse = await api.modActions();
      actions = actionResponse.actions;
      void ensureUsers([
        ...reports.flatMap((report) => [report.reporter_id, report.target_id]),
        ...actions.flatMap((action) => [action.moderator_id, action.target_id])
      ]);
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load moderation data';
    } finally {
      loading = false;
    }
  }

  async function refreshReports() {
    error = null;
    try {
      const response = await api.modReports(reportFilter || undefined);
      reports = response.reports;
      void ensureUsers(reports.flatMap((report) => [report.reporter_id, report.target_id]));
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load reports';
    }
  }

  function openReportAction(reportId: number, mode: ReportActionMode) {
    expanded = { reportId, mode };
    note = '';
    durationSecs = '300';
    error = null;
    notice = null;
  }

  async function submitReportAction(report: ModReport) {
    if (!expanded || expanded.reportId !== report.id) return;
    error = null;
    notice = null;
    if (!note.trim()) {
      error = 'A reason or resolution note is required.';
      return;
    }
    if (expanded.mode === 'silence') {
      const secs = Number(durationSecs);
      if (!Number.isFinite(secs) || secs <= 0) {
        error = 'Silence duration must be a positive number of seconds.';
        return;
      }
    }
    busy = true;
    try {
      if (expanded.mode === 'resolve') {
        await api.modResolveReport(report.id, 'resolved', note.trim());
        notice = `Report #${report.id} resolved.`;
      } else if (expanded.mode === 'dismiss') {
        await api.modResolveReport(report.id, 'dismissed', note.trim());
        notice = `Report #${report.id} dismissed.`;
      } else if (expanded.mode === 'restrict') {
        await api.modRestrict(report.target_id, note.trim());
        notice = `User #${report.target_id} restricted.`;
      } else if (expanded.mode === 'silence') {
        await api.modSilence(report.target_id, Number(durationSecs), note.trim());
        notice = `User #${report.target_id} silenced for ${durationSecs}s.`;
      }
      expanded = null;
      note = '';
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'moderation action failed';
    } finally {
      busy = false;
    }
  }

  async function submitUserAction() {
    error = null;
    notice = null;
    const id = Number(targetUserId);
    if (!Number.isFinite(id) || id <= 0) {
      error = 'Enter a positive numeric target user ID.';
      return;
    }
    if (!actionReason.trim()) {
      error = 'A reason is required for every moderation action.';
      return;
    }
    const adminOnly = selectedAction === 'grant-moderator' || selectedAction === 'revoke-moderator';
    if (adminOnly && !canAdmin) {
      error = 'Only administrators can grant or revoke the moderator role.';
      return;
    }
    busy = true;
    try {
      if (selectedAction === 'restrict') {
        await api.modRestrict(id, actionReason.trim());
        notice = `User #${id} restricted.`;
      } else if (selectedAction === 'unrestrict') {
        await api.modUnrestrict(id, actionReason.trim());
        notice = `User #${id} unrestricted.`;
      } else if (selectedAction === 'silence') {
        const secs = Number(actionDuration);
        if (!Number.isFinite(secs) || secs <= 0) throw new Error('Enter a positive silence duration in seconds.');
        await api.modSilence(id, secs, actionReason.trim());
        notice = `User #${id} silenced for ${secs}s.`;
      } else if (selectedAction === 'unsilence') {
        await api.modUnsilence(id, actionReason.trim());
        notice = `User #${id} unsilenced.`;
      } else if (selectedAction === 'revoke-sessions') {
        const result = await api.modRevokeSessions(id, actionReason.trim());
        notice = `Revoked ${result.revoked_sessions} session(s) for user #${id}.`;
      } else if (selectedAction === 'grant-moderator') {
        await api.modSetModerator(id, true, actionReason.trim());
        notice = `Moderator role granted to user #${id}.`;
      } else if (selectedAction === 'revoke-moderator') {
        await api.modSetModerator(id, false, actionReason.trim());
        notice = `Moderator role revoked from user #${id}.`;
      }
      actionReason = '';
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : err instanceof Error ? err.message : 'action failed';
    } finally {
      busy = false;
    }
  }

  function reportStatusClass(status: string): string {
    return status === 'open' ? 'pill pill--idle' : status === 'resolved' ? 'pill pill--playing' : 'pill';
  }
</script>

<svelte:head>
  <title>Moderation — Nagoya</title>
</svelte:head>

<PageHeader title="moderation" icon="shield-halved">
  {#snippet actions()}
    {#if canModerate}
      <a class="btn btn--secondary btn--sm" href="/mod/news">
        <Icon name="news" /> manage news
      </a>
      <button type="button" class="btn btn--secondary btn--sm" onclick={() => load()} disabled={loading}>
        <Icon name="rotate" /> refresh
      </button>
    {/if}
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  {#if !$session.loaded}
    <section class="page-section">
      <StatePanel kind="loading" title="Checking permissions…" />
    </section>
  {:else if !$session.user}
    <section class="page-section">
      <StatePanel
        kind="auth"
        title="Moderator sign-in required"
        description="Moderation tools require a signed-in moderator account. Permissions are enforced independently by the API."
        actionLabel="Log in"
        href="/login?next=/mod"
      />
    </section>
  {:else if !canModerate}
    <section class="page-section">
      <StatePanel
        kind="auth"
        title="Moderator privilege required"
        description="Your account does not hold moderator permissions. This page is not a substitute for server-side authorization — every API request is checked independently."
      />
    </section>
  {:else}
    {#if error}
      <p class="notice notice--error page-notice" role="alert">{error}</p>
    {/if}
    {#if notice}
      <p class="notice notice--success page-notice" role="status">{notice}</p>
    {/if}

    <section class="page-section" aria-label="Moderation overview">
      {#if loading && !overview}
        <StatePanel kind="loading" title="Loading moderation dashboard…" />
      {:else if overview}
        <div class="stat-strip stat-strip--accent">
          <div class="stat-strip__item">
            <span class="stat-strip__value">{overview.open_reports}</span>
            <span class="stat-strip__label">open reports</span>
          </div>
          <div class="stat-strip__item">
            <span class="stat-strip__value">{overview.total_reports}</span>
            <span class="stat-strip__label">total reports</span>
          </div>
          <div class="stat-strip__item">
            <span class="stat-strip__value">{overview.recent_moderation_actions}</span>
            <span class="stat-strip__label">recent actions</span>
          </div>
          <div class="stat-strip__item">
            <span class="stat-strip__value">{overview.online_users}</span>
            <span class="stat-strip__label">online now</span>
          </div>
        </div>
      {/if}
    </section>

    <section class="page-section">
      <div class="surface-panel">
        <SectionTabs {tabs} active={tab} onchange={(id) => (tab = id as ModTab)} label="Moderation sections" />

        {#if tab === 'reports'}
          <div class="mod-toolbar">
            <label class="toolbar__label" for="report-filter">report status</label>
            <select
              id="report-filter"
              value={reportFilter}
              onchange={(event) => {
                reportFilter = (event.currentTarget as HTMLSelectElement).value;
                void refreshReports();
              }}
            >
              <option value="open">Open</option>
              <option value="resolved">Resolved</option>
              <option value="dismissed">Dismissed</option>
              <option value="">All</option>
            </select>
            <span class="surface-panel__meta">{reports.length} shown</span>
          </div>

          {#if reports.length === 0}
            <StatePanel kind="empty" icon="flag" title="No {reportFilter || 'matching'} reports" description="Nothing to review with this status filter." />
          {:else}
            <div class="report-list">
              {#each reports as report (report.id)}
                <article class="report-card">
                  <div class="report-card__head">
                    <span class="report-card__id">#{report.id}</span>
                    <span class={reportStatusClass(report.status)}>{report.status}</span>
                    <span class="report-card__time">{formatUnix(report.created_at)}</span>
                  </div>
                  <p class="report-card__reason">{report.reason}</p>
                  <div class="report-card__meta">
                    <span class="report-card__person">
                      reporter
                      {#if userCache[report.reporter_id]}
                        <PlayerIdentity user={userCache[report.reporter_id]} href="/users/{report.reporter_id}" size={22} showCountry={false} />
                      {:else}
                        <a href="/users/{report.reporter_id}">#{report.reporter_id}</a>
                      {/if}
                    </span>
                    <span class="report-card__person">
                      target
                      {#if userCache[report.target_id]}
                        <PlayerIdentity user={userCache[report.target_id]} href="/users/{report.target_id}" size={22} showCountry={false} />
                      {:else}
                        <a href="/users/{report.target_id}">#{report.target_id}</a>
                      {/if}
                    </span>
                    {#if report.message_id}<span>message #{report.message_id}</span>{/if}
                  </div>
                  {#if report.status === 'open'}
                    <div class="row-actions">
                      <button type="button" class="btn btn--secondary btn--sm" onclick={() => openReportAction(report.id, 'resolve')}>resolve</button>
                      <button type="button" class="btn btn--secondary btn--sm" onclick={() => openReportAction(report.id, 'dismiss')}>dismiss</button>
                      <button type="button" class="btn btn--secondary btn--sm" onclick={() => openReportAction(report.id, 'restrict')}>restrict target</button>
                      <button type="button" class="btn btn--secondary btn--sm" onclick={() => openReportAction(report.id, 'silence')}>silence target</button>
                    </div>
                  {:else if report.resolution}
                    <p class="report-card__resolution">resolution: {report.resolution}</p>
                  {/if}

                  {#if expanded?.reportId === report.id}
                    <div class="action-expand">
                      <label class="field-label" for="report-action-note-{report.id}">
                        {#if expanded.mode === 'resolve'}resolution note{:else if expanded.mode === 'dismiss'}dismissal note{:else}reason{/if}
                      </label>
                      <input
                        id="report-action-note-{report.id}"
                        type="text"
                        bind:value={note}
                        placeholder="required note"
                      />
                      {#if expanded.mode === 'silence'}
                        <div class="field">
                          <label for="report-silence-duration-{report.id}">duration (seconds)</label>
                          <input id="report-silence-duration-{report.id}" type="number" min="1" bind:value={durationSecs} />
                        </div>
                      {/if}
                      <div class="form-actions">
                        <button type="button" class="btn btn--primary btn--sm" disabled={busy} onclick={() => submitReportAction(report)}>
                          {busy ? 'applying…' : 'apply'}
                        </button>
                        <button type="button" class="btn btn--ghost btn--sm" onclick={() => (expanded = null)}>cancel</button>
                      </div>
                    </div>
                  {/if}
                </article>
              {/each}
            </div>
          {/if}
        {:else if tab === 'audit'}
          {#if actions.length === 0}
            <StatePanel kind="empty" icon="list" title="No moderation actions recorded" description="Audit entries appear after a moderation action is applied." />
          {:else}
            <div class="table-wrap">
              <table class="data-table audit-table">
                <thead>
                  <tr>
                    <th style="width:44px">#</th>
                    <th style="width:86px">moderator</th>
                    <th style="width:80px">target</th>
                    <th style="width:120px">action</th>
                    <th>reason</th>
                    <th style="width:150px">created</th>
                  </tr>
                </thead>
                <tbody>
                  {#each actions as action (action.id)}
                    <tr>
                      <td class="is-num">#{action.id}</td>
                      <td>
                        {#if userCache[action.moderator_id]}
                          <PlayerIdentity user={userCache[action.moderator_id]} href="/users/{action.moderator_id}" size={20} showCountry={false} />
                        {:else}
                          <a href="/users/{action.moderator_id}">#{action.moderator_id}</a>
                        {/if}
                      </td>
                      <td>
                        {#if userCache[action.target_id]}
                          <PlayerIdentity user={userCache[action.target_id]} href="/users/{action.target_id}" size={20} showCountry={false} />
                        {:else}
                          <a href="/users/{action.target_id}">#{action.target_id}</a>
                        {/if}
                      </td>
                      <td>{action.kind}</td>
                      <td>{action.reason}</td>
                      <td>{formatUnix(action.created_at)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        {:else}
          <form
            class="mod-user-form"
            onsubmit={(event) => {
              event.preventDefault();
              submitUserAction();
            }}
          >
            <div class="field-row">
              <div class="field">
                <label for="mod-target">Target user ID</label>
                <input id="mod-target" type="number" min="1" bind:value={targetUserId} placeholder="e.g. 12" required />
              </div>
              <div class="field">
                <label for="mod-action">Action</label>
                <select id="mod-action" bind:value={selectedAction}>
                  <option value="restrict">Restrict account</option>
                  <option value="unrestrict">Unrestrict account</option>
                  <option value="silence">Silence (chat)</option>
                  <option value="unsilence">Unsilence</option>
                  <option value="revoke-sessions">Revoke all sessions</option>
                  <option value="grant-moderator" disabled={!canAdmin}>Grant moderator (admin)</option>
                  <option value="revoke-moderator" disabled={!canAdmin}>Revoke moderator (admin)</option>
                </select>
              </div>
            </div>
            {#if selectedAction === 'silence'}
              <div class="field">
                <label for="mod-duration">Silence duration (seconds)</label>
                <input id="mod-duration" type="number" min="1" bind:value={actionDuration} />
              </div>
            {/if}
            <div class="field">
              <label for="mod-reason">Reason</label>
              <input id="mod-reason" type="text" bind:value={actionReason} placeholder="audit reason (required)" required />
            </div>
            <div class="form-actions">
              <button type="submit" class="btn btn--primary" disabled={busy}>
                <Icon name="shield-halved" /> {busy ? 'applying…' : 'apply action'}
              </button>
              {#if !canAdmin}
                <span class="field__hint">Moderator role changes require an administrator account.</span>
              {/if}
            </div>
          </form>
        {/if}
      </div>
    </section>
  {/if}
</main>

<style>
  .page-notice {
    margin-bottom: 10px;
  }

  .mod-toolbar {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    flex-wrap: wrap;
    margin: 12px 0;
  }

  .mod-toolbar select {
    width: auto;
    min-width: 130px;
  }

  .report-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .report-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 11px 12px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .report-card__head {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .report-card__id {
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 12.5px;
    font-weight: 700;
  }

  .report-card__time {
    margin-left: auto;
    color: var(--l3);
    font-family: var(--font);
    font-size: 11.5px;
    font-weight: 600;
  }

  .report-card__reason {
    color: var(--c2);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .report-card__meta {
    display: flex;
    align-items: center;
    gap: 4px 12px;
    flex-wrap: wrap;
    color: var(--l2);
    font-family: var(--font);
    font-size: 11.5px;
    font-weight: 600;
  }

  .report-card__meta a {
    color: var(--h1-soft);
    font-weight: 700;
  }

  .report-card__resolution {
    color: var(--l2);
    font-size: 12px;
    font-weight: 600;
  }

  .mod-user-form {
    margin-top: 12px;
    max-width: 640px;
  }

  .audit-table th,
  .audit-table td {
    padding: 6px 8px;
  }
  .report-card__person {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
