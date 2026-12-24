<script lang="ts">
  import Button from './Button.svelte';

  interface Props {
    value?: string;
    label: string;
    placeholder?: string;
    buttonLabel?: string;
    loading?: boolean;
    hideLabel?: boolean;
    onsubmit?: (value: string) => void;
  }

  let {
    value = $bindable(''),
    label,
    placeholder = '',
    buttonLabel = 'Search',
    loading = false,
    hideLabel = false,
    onsubmit
  }: Props = $props();
  const uid = $props.id();

  function submit(event: SubmitEvent) {
    event.preventDefault();
    onsubmit?.(value.trim());
  }
</script>

<form class="ui-search-input" role="search" onsubmit={submit}>
  <label class={hideLabel ? 'visually-hidden' : 'field-label'} for={`${uid}-input`}>{label}</label>
  <div class="ui-search-input__row">
    <input
      id={`${uid}-input`}
      type="search"
      bind:value
      {placeholder}
      autocomplete="off"
    />
    <Button type="submit" variant="primary" disabled={loading}>{loading ? 'Searching…' : buttonLabel}</Button>
  </div>
</form>

<style>
  .ui-search-input {
    display: grid;
    gap: 5px;
    min-width: 0;
  }

  .ui-search-input__row {
    display: flex;
    gap: 8px;
  }

  .ui-search-input__row input {
    flex: 1;
    min-width: 0;
  }
</style>
