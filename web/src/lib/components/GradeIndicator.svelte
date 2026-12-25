<script lang="ts">
  import { GRADE_META, normalizeGrade } from '$lib/domain';
  import Icon from './Icon.svelte';

  let {
    grade,
    size = 'md',
    failed
  }: { grade: string | null | undefined; size?: 'sm' | 'md'; failed?: boolean } = $props();

  const normalized = $derived(normalizeGrade(grade));
  const meta = $derived(GRADE_META[normalized] ?? GRADE_META.F);
  const isFailed = $derived(failed ?? Boolean(meta.failed));
</script>

<span
  class="grade-medal grade-medal--{normalized.toLowerCase()} grade-medal--{size} {isFailed ? 'is-failed' : ''}"
  style="--grade-color:{meta.color};--grade-text:{meta.text};--grade-font:{meta.size}px"
  role="img"
  aria-label="Grade {normalized}"
>
  <span class="grade-medal__letter">{normalized}</span>
  <span class="grade-medal__badge"><Icon name={meta.icon} /></span>
</span>
