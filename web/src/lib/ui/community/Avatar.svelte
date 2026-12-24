<script lang="ts">
  interface Props {
    name: string;
    id?: number;
    size?: 'xs' | 'sm' | 'md' | 'lg' | 'xl';
    online?: boolean;
    src?: string | null;
  }

  let { name, size = 'sm', online = false, src = null }: Props = $props();

  const initials = $derived.by(() => {
    const parts = name.trim().split(/[\s_.-]+/).filter(Boolean);
    if (parts.length === 0) return '?';
    if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
    return `${parts[0][0]}${parts[1][0]}`.toUpperCase();
  });
</script>

<span class="avatar avatar--{size}" aria-hidden="true">
  {#if src}
    <img class="avatar__image" {src} alt="" loading="lazy" />
  {:else}
    <span class="avatar__initials">{initials}</span>
  {/if}
  {#if online}
    <span class="avatar__online"></span>
  {/if}
</span>

<style>
  .avatar {
    position: relative;
    display: inline-grid;
    place-items: center;
    flex: none;
    width: var(--avatar-size);
    height: var(--avatar-size);
    overflow: visible;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    background: var(--surface-3);
    color: var(--accent-strong);
    font-family: var(--font-num);
    font-weight: 600;
    line-height: 1;
    user-select: none;
  }

  .avatar__image {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }

  .avatar__initials {
    font-size: calc(var(--avatar-size) * 0.36);
    letter-spacing: 0;
  }

  .avatar--xs {
    --avatar-size: 22px;
  }

  .avatar--sm {
    --avatar-size: 28px;
  }

  .avatar--md {
    --avatar-size: 38px;
  }

  .avatar--lg {
    --avatar-size: 64px;
  }

  .avatar--xl {
    --avatar-size: 92px;
    border-width: 2px;
  }

  .avatar__online {
    position: absolute;
    right: -1px;
    bottom: -1px;
    width: 10px;
    height: 10px;
    border: 2px solid var(--bg);
    border-radius: 50%;
    background: var(--ok);
  }
</style>
