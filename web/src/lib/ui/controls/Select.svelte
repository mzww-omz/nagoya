<script lang="ts">
  interface Option {
    value: string;
    label: string;
  }

  interface Props {
    value?: string;
    label: string;
    options: Option[];
    onchange?: (value: string) => void;
  }

  let { value = $bindable(''), label, options, onchange }: Props = $props();
  const uid = $props.id();
</script>

<div class="ui-select">
  <label class="field-label" for={`${uid}-select`}>{label}</label>
  <select
    id={`${uid}-select`}
    class="select input-sm"
    bind:value
    onchange={() => onchange?.(String(value))}
  >
    {#each options as option (option.value)}
      <option value={option.value}>{option.label}</option>
    {/each}
  </select>
</div>

<style>
  .ui-select {
    display: grid;
    gap: 5px;
    min-width: 0;
  }
</style>
