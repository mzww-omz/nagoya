<script lang="ts">
  let {
    code,
    name,
    class: className = ''
  }: { code?: string | null; name?: string | null; class?: string } = $props();

  let failed = $state(false);
  const normalized = $derived((code ?? '').trim().toUpperCase());
  const valid = $derived(/^[A-Z]{2}$/.test(normalized));

  $effect(() => {
    normalized;
    failed = false;
  });
</script>

{#if valid && !failed}
  <img
    class="flag {className}"
    src="/assets/img/flags/{normalized.toLowerCase()}.svg"
    alt={name ?? normalized}
    title={name && name !== normalized ? `${name} (${normalized})` : normalized}
    width="21"
    height="16"
    loading="lazy"
    onerror={() => (failed = true)}
  />
{:else if valid}
  <span class="flag flag--chip {className}" title={name ?? normalized} aria-label={name ?? normalized}>
    {normalized}
  </span>
{:else}
  <span class="flag flag--none {className}" aria-label="No country set" title="No country set">
    <svg viewBox="0 0 21 16" aria-hidden="true">
      <rect x="0.5" y="0.5" width="20" height="15" rx="2.5" fill="none" stroke="currentColor" stroke-dasharray="2.5 2.5" opacity="0.5" />
    </svg>
  </span>
{/if}

<style>
  .flag {
    flex: none;
    width: 21px;
    height: 16px;
    border-radius: 2.5px;
    object-fit: cover;
    box-shadow: 0 0 0 1px hsl(var(--hue) 20% 8% / 0.25);
    display: inline-block;
    vertical-align: middle;
  }

  .flag--chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--b2);
    color: var(--l1);
    font-family: var(--font-display);
    font-size: 8px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .flag--none {
    display: inline-flex;
    color: var(--l3);
    box-shadow: none;
  }

  .flag--none svg {
    width: 100%;
    height: 100%;
    display: block;
  }
</style>
