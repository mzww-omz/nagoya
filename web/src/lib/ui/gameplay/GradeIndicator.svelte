<script lang="ts">
  import { gradeLabel, gradeToken } from '$lib/format';

  interface Props {
    rank: string | null | undefined;
  }

  let { rank }: Props = $props();
</script>

<span class={`grade grade-${gradeToken(rank)}`} title={rank ?? 'Unranked'}>{gradeLabel(rank)}</span>
