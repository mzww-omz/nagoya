<script lang="ts">
  import { api, ApiError, type ModAction, type ModOverview, type ModReport } from '$lib/api';
  import { session } from '$lib/auth';
  import Button from '$lib/ui/controls/Button.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import PageHeader from '$lib/ui/navigation/PageHeader.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';
  import SectionTabs from '$lib/ui/navigation/SectionTabs.svelte';
  import { formatNumber, formatUnixDateTime, humanize } from '$lib/format';

  let overview = $state<ModOverview | null>(null);
  let reports = $state<ModReport[]>([]);
  let actions = $state<ModAction[]>([]);
  let loading = $state(true);
  let dataLoaded = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  let activeTab = $state<'reports' | 'actions'>('reports');
  let reportFilter = $state<'open' | 'resolved' | 'dismissed' | ''>('open');

  let resolvingId = $state<number | null>(null);
  let resolveNote = $state('');
  let resolveBusy = $state(false);

  let targetId = $state('');
  let actionKind = $state('restrict');
  let actionReason = $state('');
  let actionDuration = $state('3600');
  let actionBusy = $state(false);
  let actionPanel = $state<HTMLElement | null>(null);

  let started = $state(false);

  const isModerator = $derived(Boolean($session.user?.is_moderator));
  const isAdmin = $derived(Boolean($session.user?.is_admin));

  $effect(() => {
    if (!started && $session.loaded && $session.user?.is_moderator) {
      started = true;
      load();
    }
  });

  async function load(keepNotice = false) {
    loading = true;
    error = null;
    if (!keepNotice) notice = null;
    try {
      const [overviewResponse, reportsResponse, actionsResponse] = await Promise.all([
        api.modOverview(),
        api.modReports(reportFilter || undefined, 100),
        api.modActions(undefined, 100)
      ]);
      overview = overviewResponse;
      reports = reportsResponse.reports;
      actions = actionsResponse.actions;
      dataLoaded = true;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load moderation data';
    } finally {
      loading = false;
    }
  }

  async function loadReports() {
    error = null;
    try {
      const response = await api.modReports(reportFilter || undefined, 100);
      reports = response.reports;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load reports';
    }
  }

  async function resolveReport(id: number, status: 'resolved' | 'dismissed') {
    error = null;
    notice = null;
    const note = resolveNote.trim();
    if (!note) {
      error = 'A resolution note is required before resolving or dismissing a report.';
      return;
    }
    resolveBusy = true;
    try {
      await api.modResolveReport(id, status, note);
      notice = `Report #${id} marked ${status}.`;
      resolvingId = null;
      resolveNote = '';
      await load(true);
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to resolve report';
    } finally {
      resolveBusy = false;
    }
  }

  function selectTarget(id: number) {
    targetId = String(id);
    actionPanel?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  }

  async function submitUserAction(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    notice = null;
    const id = Number.parseInt(targetId, 10);
    if (!Number.isFinite(id) || id <= 0) {
      error = 'Enter a valid numeric user ID.';
      return;
    }
    const reason = actionReason.trim();
    if (!reason) {
      error = 'A reason is required for moderation actions.';
      return;
    }
    actionBusy = true;
    try {
      switch (actionKind) {
        case 'restrict': {
          const action = await api.modRestrict(id, reason);
          notice = `User #${id} restricted (action #${action.id}).`;
          break;
        }
        case 'unrestrict': {
          const action = await api.modUnrestrict(id, reason);
          notice = `User #${id} unrestricted (action #${action.id}).`;
          break;
        }
        case 'silence': {
          const duration = Number.parseInt(actionDuration, 10);
          if (!Number.isFinite(duration) || duration <= 0) {
            error = 'Silence duration must be a positive number of seconds.';
            actionBusy = false;
            return;
          }
          const action = await api.modSilence(id, duration, reason);
          notice = `User #${id} silenced for ${duration}s (action #${action.id}).`;
          break;
        }
        case 'unsilence': {
          const action = await api.modUnsilence(id, reason);
          notice = `User #${id} unsilenced (action #${action.id}).`;
          break;
        }
        case 'revoke_sessions': {
          const result = await api.modRevokeSessions(id, reason);
          notice = `Revoked ${result.revoked_sessions} session(s) for user #${id}.`;
          break;
        }
        case 'grant_moderator': {
          const action = await api.modSetModerator(id, true, reason);
          notice = `Moderator granted to user #${id} (action #${action.id}).`;
          break;
        }
        case 'revoke_moderator': {
          const action = await api.modSetModerator(id, false, reason);
          notice = `Moderator revoked from user #${id} (action #${action.id}).`;
          break;
        }
        default:
          error = 'Unknown moderation action.';
      }
      if (!error) {
        actionReason = '';
        await load(true);
      }
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'moderation action failed';
    } finally {
      actionBusy = false;
    }
  }

  function reportTone(status: ModReport['status']): 'warn' | 'ok' | 'muted' {
    if (status === 'open') return 'warn';
    if (status === 'resolved') return 'ok';
    return 'muted';
  }
</script>

<svelte:head>
  <title>Moderation — Nagoya</title>
</svelte:head>

<PageHeader
  title="Moderation"
  description="Review player reports and record moderation actions. Every action is authorized and audited server-side."
/>

{#if !$session.loaded}
  <LoadingBlock label="Checking permissions" lines={3} />
{:else if !$session.user}
  <EmptyState
    title="Moderator access required"
    hint="Sign in with a moderator account to view the moderation workspace."
  >
    <Button href="/login" variant="primary" size="sm">Log in</Button>
  </EmptyState>
{:else if !isModerator}
  <EmptyState
    title="Moderator access required"
    hint="Your account does not hold the moderator privilege. The API enforces this independently on every moderation endpoint."
  >
    <Button href="/" variant="secondary" size="sm">Back to home</Button>
  </EmptyState>
{:else}
  {#if error}
    <ErrorNotice message={error} onretry={() => load()} />
  {/if}
  {#if notice}
    <p class="notice notice-ok" role="status">{notice}</p>
  {/if}

  {#if loading && !dataLoaded}
    <LoadingBlock label="Loading moderation workspace" lines={6} />
  {:else if overview}
    <div class="mod-stats" aria-label="Moderation overview">
      <div class="mod-stat mod-stat--alert">
        <span class="mod-stat__label">Open reports</span>
        <span class="mod-stat__value num">{formatNumber(overview.open_reports)}</span>
      </div>
      <div class="mod-stat">
        <span class="mod-stat__label">Total reports</span>
        <span class="mod-stat__value num">{formatNumber(overview.total_reports)}</span>
      </div>
      <div class="mod-stat">
        <span class="mod-stat__label">Recent actions</span>
        <span class="mod-stat__value num">{formatNumber(overview.recent_moderation_actions)}</span>
      </div>
      <div class="mod-stat">
        <span class="mod-stat__label">Players online</span>
        <span class="mod-stat__value num">{formatNumber(overview.online_users)}</span>
      </div>
    </div>

    <div class="mod-layout">
      <div class="mod-main">
        <SectionTabs
          label="Moderation view"
          options={[
            { id: 'reports', label: 'Reports', count: overview.open_reports },
            { id: 'actions', label: 'Audit log' }
          ]}
          value={activeTab}
          onchange={(id) => (activeTab = id as 'reports' | 'actions')}
        />

        {#if activeTab === 'reports'}
          <section class="section" aria-labelledby="report-queue-title">
            <div class="section-head">
              <h2 id="report-queue-title" class="section-title">Report queue</h2>
              <div class="filter-inline">
                <label class="visually-hidden" for="report-status-filter">Filter reports by status</label>
                <select
                  id="report-status-filter"
                  class="select input-sm"
                  bind:value={reportFilter}
                  onchange={loadReports}
                >
                  <option value="open">Open</option>
                  <option value="resolved">Resolved</option>
                  <option value="dismissed">Dismissed</option>
                  <option value="">All</option>
                </select>
              </div>
            </div>

            {#if reports.length === 0}
              <EmptyState
                title={`No ${reportFilter || ''} reports`}
                hint="New reports appear here after players submit them through the API."
              />
            {:else}
              <div class="table-scroll">
                <table class="data mod-table">
                  <thead>
                    <tr>
                      <th class="num">ID</th>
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
                        <td class="num">#{report.id}</td>
                        <td>
                          <a href="/users/{report.reporter_id}">User #{report.reporter_id}</a>
                        </td>
                        <td>
                          <a href="/users/{report.target_id}">User #{report.target_id}</a>
                          {#if report.message_id}
                            <span class="muted tiny"> · message #{report.message_id}</span>
                          {/if}
                        </td>
                        <td class="reason-cell">{report.reason}</td>
                        <td><Pill tone={reportTone(report.status)}>{report.status}</Pill></td>
                        <td class="num">{formatUnixDateTime(report.created_at)}</td>
                        <td class="actions-cell">
                          {#if report.status === 'open'}
                            <Button
                              variant="secondary"
                              size="sm"
                              onclick={() => {
                                resolvingId = resolvingId === report.id ? null : report.id;
                                resolveNote = '';
                              }}
                            >
                              {resolvingId === report.id ? 'Close' : 'Resolve…'}
                            </Button>
                            <Button variant="ghost" size="sm" onclick={() => selectTarget(report.target_id)}>
                              Select target
                            </Button>
                          {:else}
                            <span class="muted tiny">
                              {report.resolution ?? humanize(report.status)}
                              {#if report.resolved_at} · {formatUnixDateTime(report.resolved_at)}{/if}
                            </span>
                          {/if}
                        </td>
                      </tr>
                      {#if resolvingId === report.id}
                        <tr class="resolve-row">
                          <td colspan="7">
                            <div class="resolve-editor">
                              <label class="field-label" for={`resolve-note-${report.id}`}>
                                Resolution note for report #{report.id}
                              </label>
                              <div class="resolve-editor__row">
                                <input
                                  id={`resolve-note-${report.id}`}
                                  type="text"
                                  bind:value={resolveNote}
                                  placeholder="Required note explaining the decision"
                                  disabled={resolveBusy}
                                />
                                <Button variant="primary" size="sm" disabled={resolveBusy} onclick={() => resolveReport(report.id, 'resolved')}>
                                  Resolve
                                </Button>
                                <Button variant="secondary" size="sm" disabled={resolveBusy} onclick={() => resolveReport(report.id, 'dismissed')}>
                                  Dismiss
                                </Button>
                                <Button variant="ghost" size="sm" disabled={resolveBusy} onclick={() => (resolvingId = null)}>
                                  Cancel
                                </Button>
                              </div>
                            </div>
                          </td>
                        </tr>
                      {/if}
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          </section>
        {:else}
          <section class="section" aria-labelledby="audit-title">
            <div class="section-head">
              <h2 id="audit-title" class="section-title">Moderation audit log</h2>
              <span class="muted tiny">{actions.length} entries</span>
            </div>

            {#if actions.length === 0}
              <EmptyState title="No moderation actions recorded" hint="Recorded actions appear here with moderator, target and reason." />
            {:else}
              <div class="table-scroll">
                <table class="data mod-table">
                  <thead>
                    <tr>
                      <th class="num">ID</th>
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
                        <td class="num">#{action.id}</td>
                        <td><a href="/users/{action.moderator_id}">User #{action.moderator_id}</a></td>
                        <td><a href="/users/{action.target_id}">User #{action.target_id}</a></td>
                        <td><Pill tone="accent">{humanize(action.kind)}</Pill></td>
                        <td class="reason-cell">{action.reason}</td>
                        <td class="num">{formatUnixDateTime(action.created_at)}</td>
                        <td class="num">{action.expires_at ? formatUnixDateTime(action.expires_at) : '—'}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          </section>
        {/if}
      </div>

      <aside class="mod-rail" bind:this={actionPanel}>
        <section class="action-panel">
          <div class="section-head">
            <h2 class="section-title">User action</h2>
          </div>
          <p class="muted small">
            Apply a moderation action to a numeric user ID. All actions require a reason and are
            recorded in the audit log.
          </p>

          <form onsubmit={submitUserAction}>
            <div class="field">
              <label for="action-target">Target user ID</label>
              <div class="target-row">
                <input
                  id="action-target"
                  type="number"
                  min="1"
                  step="1"
                  bind:value={targetId}
                  placeholder="e.g. 42"
                  required
                />
                {#if targetId && Number.parseInt(targetId, 10) > 0}
                  <Button href="/users/{targetId}" variant="ghost" size="sm">Profile</Button>
                {/if}
              </div>
            </div>

            <div class="field">
              <label for="action-kind">Action</label>
              <select id="action-kind" class="select" bind:value={actionKind}>
                <option value="restrict">Restrict account</option>
                <option value="unrestrict">Unrestrict account</option>
                <option value="silence">Silence user</option>
                <option value="unsilence">Unsilence user</option>
                <option value="revoke_sessions">Revoke all sessions</option>
                {#if isAdmin}
                  <option value="grant_moderator">Grant moderator</option>
                  <option value="revoke_moderator">Revoke moderator</option>
                {/if}
              </select>
            </div>

            {#if actionKind === 'silence'}
              <div class="field">
                <label for="action-duration">Duration (seconds)</label>
                <input
                  id="action-duration"
                  type="number"
                  min="1"
                  step="1"
                  bind:value={actionDuration}
                  required
                />
              </div>
            {/if}

            <div class="field">
              <label for="action-reason">Reason</label>
              <textarea
                id="action-reason"
                rows="3"
                bind:value={actionReason}
                placeholder="Required audit reason"
                required
              ></textarea>
            </div>

            <Button type="submit" variant="primary" size="sm" disabled={actionBusy}>
              {actionBusy ? 'Applying…' : 'Apply action'}
            </Button>
          </form>
        </section>
      </aside>
    </div>
  {:else if !loading}
    <EmptyState title="Moderation data unavailable" hint="The moderation overview could not be loaded." />
  {/if}
{/if}

<style>
  .mod-stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 16px;
    margin-bottom: var(--space-5);
    padding: 12px 0;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .mod-stat {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .mod-stat--alert .mod-stat__value {
    color: var(--warn);
  }

  .mod-stat__label {
    color: var(--muted);
    font-size: 12px;
  }

  .mod-stat__value {
    color: var(--ink);
    font-size: 20px;
    font-weight: 600;
    line-height: 1.2;
  }

  .mod-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    gap: var(--space-6);
    align-items: start;
  }

  .mod-main {
    min-width: 0;
  }

  .mod-rail {
    position: sticky;
    top: calc(var(--header-height) + 18px);
    scroll-margin-top: calc(var(--header-height) + 16px);
  }

  .action-panel {
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }

  .action-panel .section-head {
    margin-bottom: 8px;
  }

  .action-panel p {
    margin-bottom: 12px;
  }

  .action-panel textarea {
    resize: vertical;
  }

  .target-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .target-row input {
    flex: 1;
    min-width: 0;
  }

  .filter-inline select {
    width: 140px;
  }

  .mod-table {
    min-width: 820px;
  }

  .reason-cell {
    max-width: 240px;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .actions-cell {
    white-space: nowrap;
  }

  .resolve-row td {
    background: var(--surface-2);
    padding: 0 !important;
  }

  .resolve-editor {
    padding: 12px 14px;
    border-left: 2px solid var(--accent);
  }

  .resolve-editor__row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }

  .resolve-editor__row input {
    flex: 1 1 220px;
    min-width: 0;
  }

  @media (max-width: 1000px) {
    .mod-layout {
      grid-template-columns: 1fr;
    }

    .mod-rail {
      position: static;
    }

    .action-panel {
      max-width: 520px;
    }
  }

  @media (max-width: 680px) {
    .mod-stats {
      grid-template-columns: repeat(2, 1fr);
    }

    .mod-stat__value {
      font-size: 22px;
    }
  }
</style>
