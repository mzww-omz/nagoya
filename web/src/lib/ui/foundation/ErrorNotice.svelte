<script lang="ts">
  import Button from '../controls/Button.svelte';
  interface Props {
    message: string;
    onretry?: () => void;
  }

  let { message, onretry }: Props = $props();
</script>

<div class="notice notice-error error-notice" role="alert">
  <span>{message}</span>
  {#if onretry}
    <Button variant="secondary" size="sm" onclick={onretry}>Retry</Button>
  {/if}
</div>

<style>
  .error-notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }
</style>
