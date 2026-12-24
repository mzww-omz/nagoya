<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    ApiError,
    type ModReport,
    type ModAction,
    type ModOverview
  } from '$lib/api';
  import { session } from '$lib/auth';

  let overview = $state<ModOverview | null>(null);
  let reports = $state<ModReport[]>([]);
  let actions = $state<ModAction[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let activeTab = $state<'reports' | 'actions'>('reports');
  let reportFilter = $state<string>('open');

  // Resolve form state
  let resolvingId = $state<number | null>(null);
  let resolveNote = $state('');

  onMount(async () => {
    await load();
  });

  async function load() {
    loading = true;
    error = null;
    try {
      overview = await api.modOverview();
      await loadReports();
      await loadActions();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load moderation data';
    } finally {
      loading = false;
    }
  }

  async function loadReports() {
    const result = await api.modReports(reportFilter || undefined);
    reports = result.reports;
  }

  async function loadActions() {
    const result = await api.modActions();
    actions = result.actions;
  }

  async function resolveReport(id: number, status: 'resolved' | 'dismissed') {
    error = null;
    notice = null;
    if (!resolveNote.trim()) {
      error = 'Resolution note is required.';
      return;
    }
    try {
      await api.modResolveReport(id, status, resolveNote.trim());
      notice = `Report #${id} ${status}.`;
      resolvingId = null;
      resolveNote = '';
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to resolve report';
    }
  }

  async function restrictUser(userId: number) {
    const reason = prompt('Restrict reason:');
    if (!reason) return;
    error = null;
    try {
      await api.modRestrict(userId, reason);
      notice = `User #${userId} restricted.`;
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to restrict user';
    }
  }

  async function silenceUser(userId: number) {
    const durationRaw = prompt('Silence duration (seconds):');
    if (!durationRaw) return;
    const duration = parseInt(durationRaw, 10);
    if (isNaN(duration) || duration <= 0) {
      error = 'Invalid duration.';
      return;
    }
    const reason = prompt('Silence reason:');
    if (!reason) return;
    error = null;
    try {
      await api.modSilence(userId, duration, reason);
      notice = `User #${userId} silenced for ${duration}s.`;
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to silence user';
    }
  }

  function formatTime(unix: number | null): string {
    if (unix === null) return '—';
    return new Date(unix * 1000).toLocaleString();
  }
</script>

<svelte:head>
  <title>Moderation — Nagoya</title>
</svelte:head>

{#if $session.loaded && !$session.user?.is_moderator}
  <div class="panel">
    <h1>Moderation</h1>
    <p class="notice error" role="alert">
      Moderator privilege required. This page is not a substitute for server-side
      authorization — the API enforces permissions independently.
    </p>
  </div>
{:else}
  <span class="label">Moderation</span>
  <h1>Moderation dashboard</h1>

  {#if error}
    <p class="notice error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="notice ok" role="status">{notice}</p>
  {/if}

  {#if loading}
    <p class="muted">Loading…</p>
  {:else if overview}
    <div class="stats-row">
      <div class="stat panel">
        <span class="stat-value num">{overview.open_reports}</span>
        <span class="stat-label">Open reports</span>
      </div>
      <div class="stat panel">
        <span class="stat-value num">{overview.total_reports}</span>
        <span class="stat-label">Total reports</span>
      </div>
      <div class="stat panel">
        <span class="stat-value num">{overview.recent_moderation_actions}</span>
        <span class="stat-label">Recent actions</span>
      </div>
      <div class="stat panel">
        <span class="stat-value num">{overview.online_users}</span>
        <span class="stat-label">Online now</span>
      </div>
    </div>

    <div class="tabs" role="tablist">
      <button
        role="tab"
        aria-selected={activeTab === 'reports'}
        class={activeTab === 'reports' ? 'active' : ''}
        onclick={() => (activeTab = 'reports')}
      >
        Reports
      </button>
      <button
        role="tab"
        aria-selected={activeTab === 'actions'}
        class={activeTab === 'actions' ? 'active' : ''}
        onclick={() => (activeTab = 'actions')}
      >
        Audit log
      </button>
    </div>

    {#if activeTab === 'reports'}
      <section class="panel">
        <div class="section-header">
          <h2>Report queue</h2>
          <select bind:value={reportFilter} onchange={loadReports} aria-label="Filter by status">
            <option value="open">Open</option>
            <option value="resolved">Resolved</option>
            <option value="dismissed">Dismissed</option>
            <option value="">All</option>
          </select>
        </div>

        {#if reports.length === 0}
          <p class="muted">No {reportFilter || ''} reports.</p>
        {:else}
          <table class="data-table">
            <thead>
              <tr>
                <th>ID</th>
                <th>Reporter</th>
                <th>Target</th>
                <th>Reason</th>
                <th>Status</th>
                <th>Created</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {#each reports as report (report.id)}
                <tr>
                  <td class="num">{report.id}</td>
                  <td class="num">{report.reporter_id}</td>
                  <td class="num">{report.target_id}</td>
                  <td>{report.reason}</td>
                  <td><span class="badge {report.status}">{report.status}</span></td>
                  <td class="num">{formatTime(report.created_at)}</td>
                  <td class="actions-cell">
                    {#if report.status === 'open'}
                      {#if resolvingId === report.id}
                        <input
                          type="text"
                          bind:value={resolveNote}
                          placeholder="Resolution note"
                          aria-label="Resolution note"
                        />
                        <button onclick={() => resolveReport(report.id, 'resolved')}>
                          Resolve
                        </button>
                        <button onclick={() => resolveReport(report.id, 'dismissed')}>
                          Dismiss
                        </button>
                        <button onclick={() => (resolvingId = null)}>Cancel</button>
                      {:else}
                        <button onclick={() => (resolvingId = report.id)}>Resolve…</button>
                      {/if}
                      <button onclick={() => restrictUser(report.target_id)}>Restrict</button>
                      <button onclick={() => silenceUser(report.target_id)}>Silence</button>
                    {:else}
                      <span class="muted small">{report.resolution ?? ''}</span>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    {:else}
      <section class="panel">
        <h2>Moderation audit log</h2>
        {#if actions.length === 0}
          <p class="muted">No moderation actions recorded.</p>
        {:else}
          <table class="data-table">
            <thead>
              <tr>
                <th>ID</th>
                <th>Moderator</th>
                <th>Target</th>
                <th>Action</th>
                <th>Reason</th>
                <th>Created</th>
                <th>Expires</th>
              </tr>
            </thead>
            <tbody>
              {#each actions as action (action.id)}
                <tr>
                  <td class="num">{action.id}</td>
                  <td class="num">{action.moderator_id}</td>
                  <td class="num">{action.target_id}</td>
                  <td>{action.kind}</td>
                  <td>{action.reason}</td>
                  <td class="num">{formatTime(action.created_at)}</td>
                  <td class="num">{formatTime(action.expires_at)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    {/if}
  {/if}
{/if}

<style>
  .stats-row {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 12px;
    margin: 16px 0;
  }

  .stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 16px;
  }

  .stat-value {
    font-size: 28px;
    font-weight: 700;
  }

  .stat-label {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--muted);
  }

  .tabs {
    display: flex;
    gap: 4px;
    margin: 16px 0;
    border-bottom: 1px solid var(--line);
  }

  .tabs button {
    padding: 8px 16px;
    border: 0;
    background: none;
    font-weight: 700;
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    cursor: pointer;
    color: var(--muted);
  }

  .tabs button.active {
    color: var(--ink);
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .section-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 12px;
  }

  .section-header h2 {
    margin: 0;
  }

  h2 {
    font-size: 14px;
    text-transform: uppercase;
    letter-spacing: 0.1em;
  }

  .badge {
    display: inline-block;
    padding: 2px 8px;
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    border: 1px solid var(--line);
  }

  .badge.open {
    color: var(--danger, #b3261e);
    border-color: var(--danger, #b3261e);
  }

  .badge.resolved {
    color: var(--ok, #1a7f37);
    border-color: var(--ok, #1a7f37);
  }

  .actions-cell {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    align-items: center;
  }

  .actions-cell button {
    font-size: 12px;
    padding: 4px 8px;
  }

  .actions-cell input {
    font-size: 12px;
    padding: 4px 8px;
    max-width: 200px;
  }
</style>
