<script lang="ts">
  interface Props {
    checked?: boolean;
    label: string;
    disabled?: boolean;
    onchange?: (checked: boolean) => void;
  }

  let { checked = $bindable(false), label, disabled = false, onchange }: Props = $props();

  function toggle() {
    if (disabled) return;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<button
  type="button"
  class="ui-toggle"
  role="switch"
  aria-checked={checked}
  {disabled}
  onclick={toggle}
>
  <span class="ui-toggle__track" aria-hidden="true">
    <span class="ui-toggle__thumb"></span>
  </span>
  <span class="ui-toggle__label">{label}</span>
</button>

<style>
  .ui-toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 2px 0;
    border: 0;
    background: transparent;
    color: var(--ink-soft);
    font-size: 13px;
  }

  .ui-toggle:disabled {
    opacity: 0.45;
  }

  .ui-toggle__track {
    display: inline-flex;
    align-items: center;
    width: 32px;
    height: 18px;
    padding: 2px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    transition: background-color var(--transition-fast);
  }

  .ui-toggle__thumb {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--muted);
    transition:
      transform var(--transition-fast),
      background-color var(--transition-fast);
  }

  .ui-toggle[aria-checked='true'] .ui-toggle__track {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  .ui-toggle[aria-checked='true'] .ui-toggle__thumb {
    background: var(--accent);
    transform: translateX(14px);
  }

  .ui-toggle__label {
    line-height: 1.2;
  }
</style>
