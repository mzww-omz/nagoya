<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { api } from '$lib/api';
  import { clearSession, session } from '$lib/auth';
  import CompactNav from './CompactNav.svelte';

  let pinned = $state(false);
  let ticking = false;

  function update() {
    ticking = false;
    pinned = window.scrollY > 28;
    document.documentElement.classList.toggle('is-header-pinned', pinned);
  }

  function requestUpdate() {
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(update);
  }

  onMount(() => {
    update();
    window.addEventListener('scroll', requestUpdate, { passive: true });
    window.addEventListener('resize', requestUpdate);
    return () => {
      window.removeEventListener('scroll', requestUpdate);
      window.removeEventListener('resize', requestUpdate);
      document.documentElement.classList.remove('is-header-pinned');
    };
  });

  async function logout() {
    try {
      await api.webLogout();
    } catch {
      // Even if the request fails, clear local state.
    }
    clearSession();
    await goto('/');
  }
</script>

<div class="nav-hero" id="navigation">
  <div class="nav-hero__bg" aria-hidden="true">
    <div class="nav-hero__art">
      <img src="/assets/img/hero/water-lilies.jpg" alt="" />
      <img src="/assets/img/hero/normandy-train.jpg" alt="" />
      <img src="/assets/img/hero/great-wave.jpg" alt="" />
      <img src="/assets/img/hero/ballet.jpg" alt="" />
    </div>
    <div class="nav-hero__tint"></div>
  </div>
  <div class="nav-hero__inner">
    <CompactNav pathname={page.url.pathname} user={$session.user} {pinned} onlogout={logout} />
  </div>
</div>
