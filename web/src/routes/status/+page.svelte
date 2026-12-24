<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type StatusResponse } from '$lib/api';
  import Button from '$lib/ui/controls/Button.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import PageHeader from '$lib/ui/navigation/PageHeader.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';
  import {
    formatDateTime,
    formatDuration,
    formatNumber,
    storageLabel
  } from '$lib/format';

  let status = $state<StatusResponse | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let health = $state<string | null>(null);
  let ready = $state<{ ok: boolean; text: string } | null>(null);

  onMount(() => {
    load();
  });

  async function load() {
    loading = true;
    error = null;
    try {
      status = await api.status();
    } catch (err) {
      status = null;
      error = err instanceof Error ? err.message : 'failed to load server status';
    } finally {
      loading = false;
    }
    // Operational probes (plain text, same origin).
    try {
      const response = await fetch('/health');
      health = response.ok ? (await response.text()).trim() : `HTTP ${response.status}`;
    } catch {
      health = null;
    }
    try {
      const response = await fetch('/ready');
      const text = (await response.text()).trim();
      ready = { ok: response.ok, text: text || `HTTP ${response.status}` };
    } catch {
      ready = null;
    }
  }
</script>

<svelte:head>
  <title>Server status — Nagoya</title>
</svelte:head>

<PageHeader
  title="Server status"
  description="Infrastructure overview for this Nagoya instance: version, storage, uptime, online presence and operational probes."
>
  <Button variant="secondary" size="sm" disabled={loading} onclick={load}>
    {loading ? 'Refreshing…' : 'Refresh status'}
  </Button>
</PageHeader>

{#if error}
  <ErrorNotice message={error} onretry={load} />
{:else if loading && !status}
  <LoadingBlock label="Loading server status" lines={5} />
{:else if status}
  <div class="status-stats">
    <div class="status-stat status-stat--accent">
      <span class="status-stat__label">Players online</span>
      <span class="status-stat__value num">{formatNumber(status.online_users)}</span>
    </div>
    <div class="status-stat">
      <span class="status-stat__label">Version</span>
      <span class="status-stat__value status-stat__value--sm num">{status.version}</span>
    </div>
    <div class="status-stat">
      <span class="status-stat__label">Uptime</span>
      <span class="status-stat__value status-stat__value--sm num">{formatDuration(status.uptime_seconds)}</span>
    </div>
    <div class="status-stat">
      <span class="status-stat__label">Storage</span>
      <span class="status-stat__value status-stat__value--sm">{storageLabel(status.storage)}</span>
    </div>
  </div>

  <div class="status-grid">
    <section class="status-panel" aria-labelledby="status-server-title">
      <h2 id="status-server-title" class="section-title">Server</h2>
      <dl class="kv">
        <dt>Version</dt>
        <dd class="num">{status.version}</dd>
        <dt>Storage</dt>
        <dd>{storageLabel(status.storage)}</dd>
        <dt>Players online</dt>
        <dd class="num">{formatNumber(status.online_users)}</dd>
        <dt>Uptime</dt>
        <dd class="num">{formatDuration(status.uptime_seconds)}</dd>
        <dt>Server time</dt>
        <dd class="num">{formatDateTime(status.time)}</dd>
      </dl>
    </section>

    <section class="status-panel" aria-labelledby="status-probes-title">
      <h2 id="status-probes-title" class="section-title">Probes &amp; documentation</h2>
      <ul class="probe-list">
        <li class="probe-row">
          <div>
            <span class="probe-row__name">Liveness</span>
            <code>/health</code>
          </div>
          {#if health !== null}
            <Pill tone="ok">{health || 'ok'}</Pill>
          {:else}
            <Pill tone="danger">unreachable</Pill>
          {/if}
        </li>
        <li class="probe-row">
          <div>
            <span class="probe-row__name">Readiness</span>
            <code>/ready</code>
          </div>
          {#if ready}
            <Pill tone={ready.ok ? 'ok' : 'danger'}>{ready.text}</Pill>
          {:else}
            <Pill tone="danger">unreachable</Pill>
          {/if}
        </li>
        <li class="probe-row">
          <div>
            <span class="probe-row__name">API document</span>
            <a href="/api/v2/openapi.json">/api/v2/openapi.json</a>
          </div>
          <Button href="/api/v2/openapi.json" variant="ghost" size="sm">Open</Button>
        </li>
        <li class="probe-row">
          <div>
            <span class="probe-row__name">Status JSON</span>
            <a href="/api/v2/status">/api/v2/status</a>
          </div>
          <Button href="/api/v2/status" variant="ghost" size="sm">Open</Button>
        </li>
      </ul>
      <p class="muted small probe-note">
        Readiness answers 503 when the storage backend is unreachable; liveness answers 200 while
        the process serves HTTP.
      </p>
    </section>
  </div>
{:else}
  <p class="muted">Status unavailable.</p>
{/if}

<style>
  .status-stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 16px;
    margin-bottom: var(--space-5);
    padding: 12px 0;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .status-stat {
    display: grid;
    gap: 3px;
  }

  .status-stat__label {
    color: var(--muted);
    font-size: 12px;
  }

  .status-stat__value {
    color: var(--ink);
    font-size: 20px;
    font-weight: 600;
    line-height: 1.2;
  }

  .status-stat--accent .status-stat__value {
    color: var(--accent-strong);
  }

  .status-stat__value--sm {
    font-size: 16px;
    line-height: 1.5;
  }

  .status-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-8);
    align-items: start;
  }

  .status-panel {
    display: grid;
    gap: 12px;
  }

  .status-panel .section-title {
    padding-bottom: 7px;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .status-panel .section-title {
    margin: 0;
  }

  .probe-list {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }

  .probe-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .probe-row:last-child {
    border-bottom: 0;
  }

  .probe-row > div {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 8px;
    min-width: 0;
  }

  .probe-row__name {
    color: var(--ink-soft);
    font-size: 13px;
    font-weight: 600;
  }

  .probe-row a {
    font-size: 12px;
  }

  .probe-note {
    margin: 0;
  }

  @media (max-width: 760px) {
    .status-stats {
      grid-template-columns: repeat(2, 1fr);
    }

    .status-grid {
      grid-template-columns: 1fr;
      gap: var(--space-5);
    }

    .status-stat__value {
      font-size: 23px;
    }
  }
</style>
