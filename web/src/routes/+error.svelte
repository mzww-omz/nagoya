<script lang="ts">
  import { page } from '$app/state';
  import Button from '$lib/ui/controls/Button.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import PageHeader from '$lib/ui/navigation/PageHeader.svelte';
</script>

<svelte:head>
  <title>{page.status} — Nagoya</title>
</svelte:head>

<PageHeader title={String(page.status)} description={page.error?.message ?? 'Something went wrong.'} />

<EmptyState
  title={page.status === 404 ? 'Page not found' : 'Unable to load this page'}
  hint={page.status === 404
    ? 'The page may have moved or the address is incorrect.'
    : 'Try again, or return to the community home page.'}
>
  <div class="btn-group">
    <Button href="/" variant="primary" size="sm">Home</Button>
    <Button href="/rankings" variant="secondary" size="sm">Rankings</Button>
  </div>
</EmptyState>
