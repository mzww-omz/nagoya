<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    description?: string;
    children: Snippet;
    footer?: Snippet;
  }

  let { title, description, children, footer }: Props = $props();
</script>

<div class="auth-wrap">
  <section class="auth-panel">
    <h1>{title}</h1>
    {#if description}
      <p class="page-desc auth-desc">{description}</p>
    {/if}
    <div class="auth-body">
      {@render children()}
    </div>
    {#if footer}
      <div class="auth-footer">
        {@render footer()}
      </div>
    {/if}
  </section>
</div>

<style>
  .auth-wrap {
    display: grid;
    justify-items: center;
    padding: var(--space-6) 0 var(--space-8);
  }

  .auth-panel {
    width: min(100%, 440px);
    padding: var(--space-6);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }

  .auth-panel h1 {
    font-size: clamp(24px, 4vw, 32px);
  }

  .auth-desc {
    margin-bottom: var(--space-5);
  }

  .auth-body :global(.field:last-of-type) {
    margin-bottom: var(--space-4);
  }

  .auth-body :global(button[type='submit']) {
    width: 100%;
  }

  .auth-footer {
    margin-top: var(--space-5);
    padding-top: var(--space-4);
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: 13px;
  }

  @media (max-width: 520px) {
    .auth-wrap {
      padding-top: var(--space-2);
    }

    .auth-panel {
      padding: var(--space-4);
    }
  }
</style>
