<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type StatusResponse } from '$lib/api';
  import { formatDateTime, formatDuration, formatNumber } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let status = $state<StatusResponse | null>(null);
  let error = $state<string | null>(null);
  let health = $state<string | null>(null);
  let ready = $state<{ ok: boolean; body: string } | null>(null);
  let loading = $state(true);

  async function load() {
    loading = true;
    error = null;
    try {
      status = await api.status();
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load server status';
    } finally {
      loading = false;
    }
    try {
      const response = await fetch('/health');
      health = `${response.status} ${(await response.text()).trim()}`;
    } catch {
      health = 'unreachable';
    }
    try {
      const response = await fetch('/ready');
      const body = (await response.text()).trim();
      ready = { ok: response.ok, body: `${response.status} ${body}` };
    } catch {
      ready = { ok: false, body: 'unreachable' };
    }
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:head>
  <title>Server status — Nagoya</title>
</svelte:head>

<PageHeader title="status" icon="status">
  {#snippet actions()}
    <button type="button" class="btn btn--secondary btn--sm" onclick={() => load()}>
      <Icon name="rotate" /> refresh
    </button>
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  <section class="page-section">
    <div class="page-section__head">
      <div class="section-head">
        <h2>server status</h2>
        <p>Version, presence and operational probes for this Nagoya server.</p>
      </div>
      {#if ready}
        <span class="pill {ready.ok ? 'pill--playing' : ''}">
          <Icon name={ready.ok ? 'success' : 'error'} /> {ready.ok ? 'ready' : 'not ready'}
        </span>
      {/if}
    </div>

    {#if loading && !status}
      <StatePanel kind="loading" title="Loading server status…" />
    {:else if error && !status}
      <StatePanel
        kind="error"
        title="Server status unavailable"
        description={error}
        actionLabel="Try again"
        onaction={() => load()}
      />
    {:else if status}
      <div class="stat-strip stat-strip--accent">
        <div class="stat-strip__item">
          <span class="stat-strip__value">{status.version}</span>
          <span class="stat-strip__label">server version</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{formatNumber(status.online_users)}</span>
          <span class="stat-strip__label">players online</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{formatDuration(status.uptime_seconds)}</span>
          <span class="stat-strip__label">uptime</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{status.storage ?? 'memory'}</span>
          <span class="stat-strip__label">storage backend</span>
        </div>
      </div>

      <div class="status-grid status-grid--spaced">
        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>server details</h2>
            {#if error}<span class="pill">{error}</span>{/if}
          </div>
          <div class="info-row">
            <span class="info-row__label">Version</span>
            <span class="info-row__value">{status.version}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Storage</span>
            <span class="info-row__value">{status.storage ?? 'in-memory'}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Players online</span>
            <span class="info-row__value">{formatNumber(status.online_users)}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Uptime</span>
            <span class="info-row__value">{formatDuration(status.uptime_seconds)}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Server time</span>
            <span class="info-row__value">{formatDateTime(status.time)}</span>
          </div>
        </section>

        <section class="surface-panel">
          <div class="surface-panel__head"><h2>probes &amp; API</h2></div>
          <div class="probe-list">
            <div class="probe-row">
              <span class="probe-row__name"><Icon name="check" /> liveness <code>/health</code></span>
              <span class="probe-row__value">{health ?? '…'}</span>
            </div>
            <div class="probe-row">
              <span class="probe-row__name"><Icon name="check" /> readiness <code>/ready</code></span>
              <span class="probe-row__value">{ready?.body ?? '…'}</span>
            </div>
            <div class="probe-row">
              <span class="probe-row__name"><Icon name="file-lines" /> OpenAPI document</span>
              <a class="btn btn--secondary btn--sm" href="/api/v2/openapi.json">open</a>
            </div>
            <div class="probe-row">
              <span class="probe-row__name"><Icon name="link" /> status JSON</span>
              <a class="btn btn--secondary btn--sm" href="/api/v2/status">open</a>
            </div>
          </div>
          <p class="section-head p-small status-note">
            Readiness answers 503 while the storage backend is unreachable. Liveness answers 200
            while the process serves HTTP.
          </p>
        </section>
      </div>
    {/if}
  </section>
</main>

<style>
  .status-grid--spaced {
    margin-top: 14px;
  }

  .status-note {
    margin-top: 10px;
    color: var(--l2);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.5;
  }
</style>
