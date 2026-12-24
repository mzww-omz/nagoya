<script lang="ts">
  import { rulesetLabel } from '$lib/format';

  interface Props {
    mode: string | number;
    label?: string;
  }

  let { mode, label }: Props = $props();

  function modeKey(value: string | number): 'osu' | 'taiko' | 'fruits' | 'mania' | 'other' {
    const key = String(value);
    if (key === '0' || key === 'osu') return 'osu';
    if (key === '1' || key === 'taiko') return 'taiko';
    if (key === '2' || key === 'fruits' || key === 'catch') return 'fruits';
    if (key === '3' || key === 'mania') return 'mania';
    return 'other';
  }

  const key = $derived(modeKey(mode));
</script>

<span class={`ruleset-indicator ruleset-indicator--${key}`}>
  <span class="ruleset-indicator__dot" aria-hidden="true"></span>
  {label ?? rulesetLabel(mode)}
</span>

<style>
  .ruleset-indicator {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    font-weight: 500;
    color: var(--ink-soft);
    white-space: nowrap;
  }

  .ruleset-indicator__dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--muted);
  }

  .ruleset-indicator--osu .ruleset-indicator__dot { background: var(--mode-osu); }
  .ruleset-indicator--taiko .ruleset-indicator__dot { background: var(--mode-taiko); }
  .ruleset-indicator--fruits .ruleset-indicator__dot { background: var(--mode-fruits); }
  .ruleset-indicator--mania .ruleset-indicator__dot { background: var(--mode-mania); }
</style>
