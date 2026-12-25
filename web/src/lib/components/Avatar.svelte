<script lang="ts">
  import type { UserCompact } from '$lib/api';

  let {
    user,
    size = 26,
    class: className = ''
  }: { user?: Pick<UserCompact, 'username' | 'avatar_url'> | null; size?: number; class?: string } =
    $props();

  let failed = $state(false);

  // Only load same-origin avatar URLs. The client-contract avatar_url is an
  // external placeholder host; loading it would show unrelated imagery.
  const src = $derived.by(() => {
    const raw = user?.avatar_url;
    if (!raw) return null;
    if (raw.startsWith('/')) return raw;
    if (typeof window === 'undefined') return null;
    try {
      const url = new URL(raw, window.location.href);
      return url.origin === window.location.origin ? raw : null;
    } catch {
      return null;
    }
  });

  const initial = $derived((user?.username?.trim().charAt(0) ?? '?').toUpperCase());
  const hue = $derived.by(() => {
    const name = user?.username ?? '';
    let sum = 0;
    for (const ch of name) sum = (sum * 31 + ch.codePointAt(0)!) % 360;
    return sum;
  });

  $effect(() => {
    src;
    failed = false;
  });
</script>

<span
  class="avatar avatar--fallback {src && !failed ? 'avatar--image' : ''} {className}"
  style="--avatar-size:{size}px;--avatar-hue:{hue}"
  aria-hidden="true"
>
  {#if src && !failed}
    <img
      src={src}
      alt=""
      width={size}
      height={size}
      loading="lazy"
      onerror={() => (failed = true)}
    />
  {:else}
    <span class="avatar__initial">{initial}</span>
  {/if}
</span>

<style>
  .avatar {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: var(--avatar-size);
    height: var(--avatar-size);
    border-radius: 50%;
    overflow: hidden;
    background: linear-gradient(
      145deg,
      hsl(var(--avatar-hue) 42% 44%),
      hsl(calc(var(--avatar-hue) + 32) 36% 24%)
    );
    color: hsl(var(--avatar-hue) 40% 94%);
    font-family: var(--font-display);
    font-weight: 700;
    line-height: 1;
    box-shadow: 0 1px 4px hsl(var(--hue) 30% 4% / 0.3);
    user-select: none;
  }

  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .avatar__initial {
    font-size: calc(var(--avatar-size) * 0.42);
  }
</style>
