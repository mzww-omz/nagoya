<script lang="ts">
  interface Props {
    title: string;
    artist: string;
    id: number;
    size?: 'sm' | 'md' | 'lg';
    src?: string | null;
  }

  let { title, artist, id, size = 'md', src = null }: Props = $props();
  const accessibleLabel = $derived(`${artist} – ${title}`);
</script>

<div
  class="cover cover--{size}"
  role="img"
  aria-label={src ? accessibleLabel : `No artwork available for ${accessibleLabel}`}
>
  {#if src}
    <img class="cover__image" {src} alt="" loading="lazy" />
  {:else}
    <span class="cover__mark" aria-hidden="true">
      <i></i><i></i><i></i><i></i>
    </span>
  {/if}
</div>

<style>
  .cover {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 64px;
    height: 64px;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--muted);
  }

  .cover--sm {
    width: 44px;
    height: 44px;
    border-radius: var(--radius-xs);
  }

  .cover--md {
    width: 64px;
    height: 64px;
  }

  .cover--lg {
    width: 108px;
    height: 108px;
    border-radius: var(--radius);
  }

  .cover__image {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cover__mark {
    display: flex;
    align-items: flex-end;
    gap: 3px;
    height: 18px;
  }

  .cover--sm .cover__mark {
    height: 13px;
    gap: 2px;
  }

  .cover--lg .cover__mark {
    height: 28px;
    gap: 4px;
  }

  .cover__mark i {
    display: block;
    width: 3px;
    border-radius: 99px;
    background: currentColor;
    opacity: 0.7;
  }

  .cover__mark i:nth-child(1) { height: 42%; }
  .cover__mark i:nth-child(2) { height: 78%; }
  .cover__mark i:nth-child(3) { height: 58%; }
  .cover__mark i:nth-child(4) { height: 100%; }
</style>
