<script lang="ts">
  import { page } from '$app/state';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  const status = $derived(page.status ?? 500);
  const message = $derived(
    page.error?.message && page.error.message !== 'Not Found'
      ? page.error.message
      : status === 404
        ? 'This page does not exist or is no longer available.'
        : 'Something went wrong while loading this page.'
  );
</script>

<svelte:head>
  <title>Page not found — Nagoya</title>
</svelte:head>

<PageHeader title={status === 404 ? 'page not found' : 'error'} icon="error" />

<main class="page-content" id="main-content">
  <section class="page-section">
    <StatePanel
      kind="unavailable"
      title="Error {status}"
      description={message}
      actionLabel="Back to home"
      href="/"
    />
    <div class="row-actions">
      <a class="btn btn--secondary btn--sm" href="/beatmaps">browse beatmaps</a>
      <a class="btn btn--secondary btn--sm" href="/rankings">view rankings</a>
      <a class="btn btn--secondary btn--sm" href="/news">read news</a>
    </div>
  </section>
</main>
