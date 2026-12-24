<script lang="ts">
  interface Props {
    size?: number;
  }

  let { size = 24 }: Props = $props();
</script>

<svg class="brand-mark" width={size} height={size} viewBox="0 0 28 28" fill="none" aria-hidden="true">
  <rect x="0.75" y="0.75" width="26.5" height="26.5" rx="6.5" stroke="currentColor" stroke-opacity="0.4" stroke-width="1.5" />
  <path d="M6.5 20V15" stroke="currentColor" stroke-width="2.2" stroke-linecap="square" />
  <path d="M10.5 20V11" stroke="var(--accent)" stroke-width="2.2" stroke-linecap="square" />
  <path d="M14.5 20V7" stroke="var(--accent-strong)" stroke-width="2.2" stroke-linecap="square" />
  <path d="M18.5 20V13" stroke="var(--accent)" stroke-width="2.2" stroke-linecap="square" />
  <path d="M22.5 20V16" stroke="currentColor" stroke-width="2.2" stroke-linecap="square" />
</svg>

<style>
  .brand-mark {
    display: block;
    flex: none;
  }
</style>
