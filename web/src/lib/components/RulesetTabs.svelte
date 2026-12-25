<script lang="ts">
  import type { RulesetMode } from '$lib/api';
  import { RULESETS } from '$lib/domain';
  import SectionTabs from './SectionTabs.svelte';

  let {
    value,
    onchange,
    includeAll = false,
    allLabel = 'all rulesets',
    label = 'Ruleset'
  }: {
    value: RulesetMode | 'all';
    onchange: (mode: RulesetMode | 'all') => void;
    includeAll?: boolean;
    allLabel?: string;
    label?: string;
  } = $props();

  const tabs = $derived([
    ...(includeAll ? [{ id: 'all', label: allLabel, icon: 'gallery' }] : []),
    ...RULESETS.map((ruleset) => ({ id: ruleset.id, label: ruleset.label, icon: ruleset.icon }))
  ]);
</script>

<SectionTabs {tabs} active={value} {label} variant="pills" onchange={(id) => onchange(id as RulesetMode | 'all')} />
