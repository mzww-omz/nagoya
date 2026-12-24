<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api } from '$lib/api';
  import { refreshSession } from '$lib/auth';
  import ThemeProvider from '$lib/ui/foundation/ThemeProvider.svelte';
  import { sectionForPath } from '$lib/ui/foundation/theme';
  import GlobalNav from '$lib/ui/navigation/GlobalNav.svelte';
  import SiteFooter from '$lib/ui/navigation/SiteFooter.svelte';

  let { children } = $props();
  let onlineUsers = $state<number | null>(null);

  const section = $derived(sectionForPath(page.url.pathname));

  onMount(async () => {
    const [statusResult] = await Promise.allSettled([api.status(), refreshSession()]);
    if (statusResult.status === 'fulfilled') {
      onlineUsers = statusResult.value.online_users;
    }
  });
</script>

<svelte:head>
  <title>Nagoya</title>
</svelte:head>

<a class="skip-link" href="#main-content">Skip to main content</a>

<ThemeProvider theme={section}>
  <GlobalNav {onlineUsers} />

  <main id="main-content" class="container page">
    {@render children()}
  </main>

  <SiteFooter />
</ThemeProvider>
