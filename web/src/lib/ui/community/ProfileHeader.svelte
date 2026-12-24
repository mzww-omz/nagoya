<script lang="ts">
  import type { UserProfile } from '$lib/api';
  import { formatDate, formatNumber, formatPp, rulesetLabel } from '$lib/format';
  import type { RulesetMode } from '$lib/api';
  import Avatar from './Avatar.svelte';
  import CountryFlag from './CountryFlag.svelte';
  import Pill from '../foundation/Pill.svelte';

  interface Props {
    profile: UserProfile;
    mode: RulesetMode;
  }

  let { profile, mode }: Props = $props();
</script>

<section class="profile-header" aria-labelledby="profile-name">
  <div class="profile-header__cover" aria-hidden="true">
    <span class="profile-header__cover-mark"><i></i><i></i><i></i><i></i></span>
  </div>
  <div class="profile-header__content">
    <div class="profile-header__avatar">
      <Avatar name={profile.username} id={profile.id} size="xl" online={profile.is_online} />
    </div>
    <div class="profile-header__identity">
      <div class="profile-header__name-row">
        <h1 id="profile-name">{profile.username}</h1>
        {#if profile.is_online}
          <Pill tone="ok">Online</Pill>
        {/if}
        {#if profile.is_supporter}
          <Pill tone="gold">Supporter</Pill>
        {/if}
      </div>
      <div class="profile-header__meta">
        {#if profile.country}
          <CountryFlag code={profile.country.code} name={profile.country.name} />
        {/if}
        {#if profile.join_date}
          <span>Joined {formatDate(profile.join_date)}</span>
        {/if}
        <span>User #{profile.id}</span>
      </div>
    </div>
    {#if profile.statistics}
      <div class="profile-header__rank">
        <span class="profile-header__rank-value num">
          {profile.statistics.global_rank !== null
            ? `#${formatNumber(profile.statistics.global_rank)}`
            : 'Unranked'}
        </span>
        <span class="profile-header__rank-label">
          {rulesetLabel(mode)} · {formatPp(profile.statistics.pp)} pp
        </span>
      </div>
    {/if}
  </div>
</section>

<style>
  .profile-header {
    margin-bottom: 14px;
  }

  .profile-header__cover {
    display: grid;
    place-items: center;
    height: 112px;
    border: 1px solid var(--line);
    border-bottom: 0;
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
    background: var(--surface-2);
    color: var(--muted);
  }

  .profile-header__cover-mark {
    display: flex;
    align-items: flex-end;
    gap: 4px;
    height: 24px;
    opacity: 0.55;
  }

  .profile-header__cover-mark i {
    display: block;
    width: 4px;
    border-radius: 99px;
    background: currentColor;
  }

  .profile-header__cover-mark i:nth-child(1) { height: 42%; }
  .profile-header__cover-mark i:nth-child(2) { height: 76%; }
  .profile-header__cover-mark i:nth-child(3) { height: 56%; }
  .profile-header__cover-mark i:nth-child(4) { height: 100%; }

  .profile-header__content {
    display: flex;
    align-items: flex-end;
    gap: var(--space-4);
    padding: 0 var(--space-5) var(--space-4);
    border: 1px solid var(--line);
    border-top: 0;
    border-radius: 0 0 var(--radius-lg) var(--radius-lg);
    background: var(--surface);
  }

  .profile-header__avatar {
    flex: none;
    margin-top: -30px;
    padding: 3px;
    border-radius: 50%;
    background: var(--surface);
  }

  .profile-header__identity {
    flex: 1;
    min-width: 0;
    padding-top: 12px;
  }

  .profile-header__name-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .profile-header__name-row h1 {
    margin-right: 4px;
    overflow-wrap: anywhere;
  }

  .profile-header__meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
    margin-top: 4px;
    color: var(--muted);
    font-size: 12px;
  }

  .profile-header__rank {
    flex: none;
    display: grid;
    justify-items: end;
    gap: 1px;
    padding-top: 12px;
  }

  .profile-header__rank-value {
    color: var(--accent-strong);
    font-size: 20px;
    font-weight: 600;
  }

  .profile-header__rank-label {
    color: var(--muted);
    font-size: 12px;
  }

  @media (max-width: 620px) {
    .profile-header__cover {
      height: 88px;
    }

    .profile-header__content {
      flex-wrap: wrap;
      align-items: flex-start;
      gap: 12px;
      padding: 0 var(--space-4) var(--space-4);
    }

    .profile-header__avatar {
      margin-top: -26px;
    }

    .profile-header__avatar :global(.avatar--xl) {
      --avatar-size: 76px;
    }

    .profile-header__rank {
      justify-items: start;
      padding-top: 0;
    }
  }
</style>
