<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type StatusResponse } from '$lib/api';
  import { formatDateTime, formatDuration, formatNumber } from '$lib/format';

  let status = $state<StatusResponse | null>(null);
  let error = $state<string | null>(null);
  let health = $state<string | null>(null);
  let ready = $state<string | null>(null);

  onMount(async () => {
    try {
      status = await api.status();
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load server status';
    }
    // Operational probes (plain text, same origin).
    try {
      health = await (await fetch('/health')).text();
    } catch {
      health = null;
    }
    try {
      const response = await fetch('/ready');
      ready = `${response.status} ${await response.text()}`;
    } catch {
      ready = null;
    }
  });
</script>

<svelte:head>
  <title>Server status — Nagoya</title>
</svelte:head>

<span class="label">Operations</span>
<h1>Server status</h1>

{#if error}
  <p class="notice error">{error}</p>
{:else if status}
  <div class="grid cols-2">
    <section class="panel" aria-label="Server">
      <span class="label">Server</span>
      <table class="data">
        <tbody>
          <tr><th>Version</th><td class="num">{status.version}</td></tr>
          <tr><th>Storage</th><td class="num">{status.storage ?? '—'}</td></tr>
          <tr><th>Players online</th><td class="num">{formatNumber(status.online_users)}</td></tr>
          <tr><th>Uptime</th><td class="num">{formatDuration(status.uptime_seconds)}</td></tr>
          <tr><th>Server time</th><td class="num">{formatDateTime(status.time)}</td></tr>
        </tbody>
      </table>
    </section>

    <section class="panel" aria-label="Probes and documentation">
      <span class="label">Probes &amp; documentation</span>
      <table class="data">
        <tbody>
          <tr>
            <th>Liveness <code>/health</code></th>
            <td class="num">{health?.trim() ?? 'unreachable'}</td>
          </tr>
          <tr>
            <th>Readiness <code>/ready</code></th>
            <td class="num">{ready?.trim() ?? 'unreachable'}</td>
          </tr>
          <tr>
            <th>API document</th>
            <td><a href="/api/v2/openapi.json">/api/v2/openapi.json</a></td>
          </tr>
          <tr>
            <th>Status JSON</th>
            <td><a href="/api/v2/status">/api/v2/status</a></td>
          </tr>
        </tbody>
      </table>
      <p class="muted small">
        Readiness answers 503 when the storage backend is unreachable; liveness answers 200 while
        the process serves HTTP.
      </p>
    </section>
  </div>
{:else}
  <p class="muted">Loading…</p>
{/if}
