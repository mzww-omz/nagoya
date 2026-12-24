<script lang="ts">
  import {
    beatmapsetLong,
    beatmapsetShort,
    newsLong,
    newsShort,
    sampleDifficulties,
    sampleProfile,
    sampleRanking,
    sampleScores,
    userLong,
    userNoCountry,
    userShort
  } from './fixtures';
  import type { RulesetMode } from '$lib/api';
  import ThemeProvider from '$lib/ui/foundation/ThemeProvider.svelte';
  import Surface from '$lib/ui/foundation/Surface.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import { SECTION_THEMES } from '$lib/ui/foundation/theme';
  import Button from '$lib/ui/controls/Button.svelte';
  import IconButton from '$lib/ui/controls/IconButton.svelte';
  import Dropdown from '$lib/ui/controls/Dropdown.svelte';
  import Tooltip from '$lib/ui/controls/Tooltip.svelte';
  import Toggle from '$lib/ui/controls/Toggle.svelte';
  import SearchInput from '$lib/ui/controls/SearchInput.svelte';
  import Select from '$lib/ui/controls/Select.svelte';
  import SectionTabs from '$lib/ui/navigation/SectionTabs.svelte';
  import Breadcrumbs from '$lib/ui/navigation/Breadcrumbs.svelte';
  import Pagination from '$lib/ui/navigation/Pagination.svelte';
  import CommunityPage from '$lib/ui/layouts/CommunityPage.svelte';
  import ListingLayout from '$lib/ui/layouts/ListingLayout.svelte';
  import ArticleLayout from '$lib/ui/layouts/ArticleLayout.svelte';
  import ProfileLayout from '$lib/ui/layouts/ProfileLayout.svelte';
  import Avatar from '$lib/ui/community/Avatar.svelte';
  import CountryFlag from '$lib/ui/community/CountryFlag.svelte';
  import PlayerIdentity from '$lib/ui/community/PlayerIdentity.svelte';
  import RankingRow from '$lib/ui/community/RankingRow.svelte';
  import NewsPreview from '$lib/ui/community/NewsPreview.svelte';
  import ProfileHeader from '$lib/ui/community/ProfileHeader.svelte';
  import Markdown from '$lib/ui/community/Markdown.svelte';
  import BeatmapCard from '$lib/ui/gameplay/BeatmapCard.svelte';
  import DifficultyIndicator from '$lib/ui/gameplay/DifficultyIndicator.svelte';
  import DifficultySelector from '$lib/ui/gameplay/DifficultySelector.svelte';
  import RulesetIndicator from '$lib/ui/gameplay/RulesetIndicator.svelte';
  import GradeIndicator from '$lib/ui/gameplay/GradeIndicator.svelte';
  import ModIndicator from '$lib/ui/gameplay/ModIndicator.svelte';
  import ScoreTable from '$lib/ui/gameplay/ScoreTable.svelte';

  const isDev = import.meta.env.DEV;
  const themes = [...SECTION_THEMES];
  const themeLabels: Record<string, string> = {
    home: 'Home · violet',
    beatmaps: 'Beatmaps · sky',
    users: 'Players · rose',
    rankings: 'Rankings · mint',
    multiplayer: 'Multiplayer · indigo',
    news: 'News · amber',
    settings: 'Settings · neutral',
    status: 'Status · teal'
  };
  const modes: { id: RulesetMode; label: string }[] = [
    { id: 'osu', label: 'osu!' },
    { id: 'taiko', label: 'taiko' },
    { id: 'fruits', label: 'catch' },
    { id: 'mania', label: 'mania' }
  ];
  const tabOptions = [
    { id: 'overview', label: 'Overview', count: 12 },
    { id: 'scores', label: 'Scores' },
    { id: 'history', label: 'History' }
  ];
  const selects = [
    { value: 'any', label: 'Any status' },
    { value: 'ranked', label: 'Ranked' },
    { value: 'loved', label: 'Loved' }
  ];
  const grades = ['X', 'S', 'A', 'B', 'C', 'D', 'F'];

  let themeTab = $state('overview');
  let galleryTab = $state('overview');
  let page = $state(2);
  let selectedDifficulty = $state<number | null>(sampleDifficulties[2].id);
  let toggleA = $state(false);
  let toggleB = $state(true);
  let searchValue = $state('');
  let selectValue = $state('any');
  let submitNote = $state('');
</script>

<svelte:head>
  <title>UI component gallery — Nagoya</title>
</svelte:head>

{#if !isDev}
  <CommunityPage title="UI component gallery" description="This development-only surface is disabled in production builds.">
    <EmptyState title="Development only" hint="Run the Vite dev server to inspect the component gallery." />
  </CommunityPage>
{:else}
  <ListingLayout
    title="UI component gallery"
    description="Development-only gallery of the Nagoya UI system: shared components, section themes, states and responsive layouts using synthetic fixtures."
  >
    {#snippet toolbar()}
      <div class="gallery-intro">
        <span class="gallery-kicker">Nagoya UI system</span>
        <p class="muted small">
          Every component reads semantic tokens and inherits the current section theme. The matrix below renders the
          same primitives across all eight section palettes.
        </p>
        <Breadcrumbs items={[{ label: 'Dev', href: '/dev/ui' }, { label: 'Component gallery' }]} />
      </div>
    {/snippet}

    <section class="gallery-section" aria-labelledby="gallery-themes-title">
      <div class="section-head">
        <h2 id="gallery-themes-title" class="section-title">Theme inheritance matrix</h2>
        <span class="muted tiny">identical components · eight section themes</span>
      </div>

      <div class="theme-grid">
        {#each themes as theme (theme)}
          <ThemeProvider {theme} bare>
            <div class="theme-cell">
              <div class="theme-cell__head">
                <strong>{themeLabels[theme]}</strong>
              </div>
              <div class="swatches" aria-hidden="true">
                <span style="background: var(--bg)" title="canvas"></span>
                <span style="background: var(--surface)" title="surface"></span>
                <span style="background: var(--surface-2)" title="raised"></span>
                <span style="background: var(--accent)" title="accent"></span>
                <span style="background: var(--ink)" title="primary text"></span>
                <span style="background: var(--muted)" title="muted text"></span>
              </div>
              <div class="theme-cell__row">
                <Button variant="primary" size="sm">Primary</Button>
                <Button variant="secondary" size="sm">Secondary</Button>
                <Button variant="ghost" size="sm">Ghost</Button>
                <Button variant="primary" size="sm" disabled>Disabled</Button>
              </div>
              <SectionTabs
                label={`${theme} sample tabs`}
                options={tabOptions}
                value={themeTab}
                onchange={(id) => (themeTab = id)}
              />
              <div class="theme-cell__row">
                <Pill tone="accent">Accent</Pill>
                <Pill tone="ok">Active</Pill>
                <Pill tone="gold">Top play</Pill>
                <Pill tone="muted">Neutral</Pill>
              </div>
              <div class="theme-cell__row">
                <DifficultyIndicator rating={3.42} label="Hard" mode="osu" />
                <DifficultyIndicator rating={5.93} label="Expert" mode="taiko" />
                <GradeIndicator rank="S" />
                <GradeIndicator rank="A" />
              </div>
              <div class="theme-cell__row">
                <PlayerIdentity user={userShort} size="xs" />
                <CountryFlag code="JP" name="Japan" />
                <RulesetIndicator mode="fruits" />
              </div>
            </div>
          </ThemeProvider>
        {/each}
      </div>
    </section>

    <section class="gallery-section" aria-labelledby="gallery-controls-title">
      <div class="section-head">
        <h2 id="gallery-controls-title" class="section-title">Controls and feedback</h2>
        <span class="muted tiny">interactive states · disabled · selected · open</span>
      </div>

      <div class="gallery-grid gallery-grid--two">
        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Buttons</h3>
          <div class="gallery-row">
            <Button variant="primary">Primary</Button>
            <Button variant="secondary">Secondary</Button>
            <Button variant="ghost">Ghost</Button>
            <Button variant="danger">Danger</Button>
            <Button variant="primary" disabled>Disabled</Button>
            <Button variant="secondary" size="sm">Small</Button>
          </div>
          <div class="gallery-row">
            <IconButton label="Sample icon button">
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <path d="M8 3V13M3 8H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
              </svg>
            </IconButton>
            <Button href="#gallery-controls-title" variant="secondary" size="sm">Link button</Button>
          </div>
        </div>

        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Dropdown and tooltip</h3>
          <div class="gallery-row gallery-row--tall">
            <div class="gallery-open-menu">
              <Dropdown label="Sample dropdown" forceOpen>
                {#snippet trigger()}
                  <span>Open menu</span>
                {/snippet}
                {#snippet children({ close })}
                  <a role="menuitem" href="#gallery-controls-title" onclick={close}>First menu item</a>
                  <a role="menuitem" href="#gallery-controls-title" onclick={close}>Second menu item</a>
                  <button role="menuitem" type="button" onclick={close}>Action item</button>
                {/snippet}
              </Dropdown>
            </div>
            <Tooltip content="Tooltip text shown on hover or focus" open>
              <span class="gallery-trigger">Tooltip target</span>
            </Tooltip>
            <Tooltip content="Compact tooltip">
              <span class="gallery-trigger">Hover me</span>
            </Tooltip>
          </div>
          <p class="gallery-note">Dropdown supports click-outside and Escape dismissal; tooltip supports hover and focus.</p>
        </div>

        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Form controls</h3>
          <div class="gallery-grid gallery-grid--two">
            <SearchInput label="Search fixture" bind:value={searchValue} onsubmit={(value) => (submitNote = `Submitted: ${value || '(empty)'}`)} />
            <Select label="Status" options={selects} bind:value={selectValue} />
          </div>
          <div class="gallery-row">
            <Toggle label="Unchecked" bind:checked={toggleA} />
            <Toggle label="Checked" bind:checked={toggleB} />
            <Toggle label="Disabled" disabled />
          </div>
          <p class="gallery-note">{submitNote || 'Inputs show default, selected and disabled states.'}</p>
        </div>

        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Feedback and surfaces</h3>
          <div class="gallery-stack">
            <Surface padded>
              <strong>Base surface</strong>
              <p class="muted small">Used for grouped content such as tables and forms.</p>
            </Surface>
            <Surface tone="raised" padded>
              <strong>Raised surface</strong>
              <p class="muted small">Used inside base surfaces for nested controls.</p>
            </Surface>
            <Surface tone="interactive" padded>
              <strong>Interactive surface</strong>
              <p class="muted small">Hover changes background and border only.</p>
            </Surface>
          </div>
          <div class="gallery-stack">
            <LoadingBlock label="Loading sample" lines={2} />
            <ErrorNotice message="Synthetic error state for layout verification" />
            <EmptyState title="Empty state fixture" hint="Secondary explanation text lives here.">
              <Button variant="secondary" size="sm">Sample action</Button>
            </EmptyState>
          </div>
        </div>
      </div>
    </section>

    <section class="gallery-section" aria-labelledby="gallery-nav-title">
      <div class="section-head">
        <h2 id="gallery-nav-title" class="section-title">Navigation primitives</h2>
      </div>
      <div class="gallery-grid gallery-grid--two">
        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Breadcrumbs</h3>
          <Breadcrumbs items={[{ label: 'Beatmaps', href: '/beatmaps' }, { label: 'Sample Set' }, { label: 'Hard' }]} />
          <h3 class="gallery-panel__title">Section tabs</h3>
          <SectionTabs label="Gallery section tabs" options={tabOptions} value={galleryTab} onchange={(id) => (galleryTab = id)} />
          <p class="gallery-note">Arrow keys, Home and End move the selected tab.</p>
        </div>
        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Pagination</h3>
          <Pagination {page} totalPages={5} hasNext={page < 5} onchange={(next) => (page = next)} />
          <Pagination page={1} totalPages={3} hasNext={true} onchange={() => {}} label="First page sample" />
          <Pagination page={3} totalPages={3} hasNext={false} onchange={() => {}} label="Last page sample" />
        </div>
      </div>
    </section>

    <section class="gallery-section" aria-labelledby="gallery-gameplay-title">
      <div class="section-head">
        <h2 id="gallery-gameplay-title" class="section-title">Gameplay components</h2>
        <span class="muted tiny">beatmap browser theme</span>
      </div>

      <ThemeProvider theme="beatmaps" bare>
        <div class="gallery-theme-surface">
          <div class="gallery-grid gallery-grid--two">
            <div class="gallery-panel">
              <h3 class="gallery-panel__title">Beatmap cards (missing artwork fallback)</h3>
              <div class="ui-list">
                <BeatmapCard set={beatmapsetShort} variant="row" maxDifficulties={4} showSource />
                <BeatmapCard set={beatmapsetLong} variant="row" maxDifficulties={2} showSource />
              </div>
            </div>
            <div class="gallery-panel">
              <h3 class="gallery-panel__title">Compact and search variants</h3>
              <div class="ui-list">
                <BeatmapCard set={beatmapsetShort} variant="compact" maxDifficulties={2} />
                <BeatmapCard set={beatmapsetShort} variant="compact" maxDifficulties={2} showStatus={false} />
              </div>
              <div class="ui-list gallery-spaced">
                <BeatmapCard set={beatmapsetLong} variant="search" maxDifficulties={2} />
              </div>
            </div>
          </div>

          <div class="gallery-grid gallery-grid--two gallery-spaced">
            <div class="gallery-panel">
              <h3 class="gallery-panel__title">Difficulty and ruleset indicators</h3>
              <div class="gallery-row">
                <DifficultyIndicator rating={1.62} label="Easy" mode="osu" />
                <DifficultyIndicator rating={3.42} label="Hard" mode="taiko" />
                <DifficultyIndicator rating={4.55} label="Insane" mode="fruits" />
                <DifficultyIndicator rating={5.93} label="Expert" mode="mania" />
                <DifficultyIndicator rating={6.71} label="Expert+" />
              </div>
              <div class="gallery-row">
                <RulesetIndicator mode="osu" />
                <RulesetIndicator mode="taiko" />
                <RulesetIndicator mode="fruits" />
                <RulesetIndicator mode="mania" />
              </div>
              <div class="gallery-row">
                <DifficultySelector
                  beatmaps={sampleDifficulties}
                  value={selectedDifficulty}
                  onchange={(id) => (selectedDifficulty = id)}
                />
              </div>
            </div>
            <div class="gallery-panel">
              <h3 class="gallery-panel__title">Grade and mod indicators</h3>
              <div class="gallery-row">
                {#each grades as grade (grade)}
                  <GradeIndicator rank={grade} />
                {/each}
              </div>
              <div class="gallery-row">
                <ModIndicator mods={[]} />
                <ModIndicator mods={[{ acronym: 'HD' }]} />
                <ModIndicator mods={[{ acronym: 'HD' }, { acronym: 'HR' }, { acronym: 'DT' }]} />
                <ModIndicator mods={['EZ', 'NF']} />
              </div>
            </div>
          </div>

          <div class="gallery-panel gallery-spaced">
            <h3 class="gallery-panel__title">Score rows and score table</h3>
            <ScoreTable scores={sampleScores} showPosition showUser />
          </div>
        </div>
      </ThemeProvider>
    </section>

    <section class="gallery-section" aria-labelledby="gallery-community-title">
      <div class="section-head">
        <h2 id="gallery-community-title" class="section-title">Community components</h2>
      </div>
      <div class="gallery-grid gallery-grid--two">
        <div class="gallery-panel">
          <h3 class="gallery-panel__title">Avatars, flags and player identity</h3>
          <div class="gallery-row gallery-row--align-end">
            <Avatar name={userShort.username} id={userShort.id} size="xs" />
            <Avatar name={userShort.username} id={userShort.id} size="sm" online />
            <Avatar name={userLong.username} id={userLong.id} size="md" />
            <Avatar name={userNoCountry.username} id={userNoCountry.id} size="lg" />
            <CountryFlag code="JP" name="Japan" />
            <CountryFlag code="CA" name="Canada" />
            <CountryFlag code={null} />
          </div>
          <div class="gallery-stack gallery-spaced">
            <PlayerIdentity user={userShort} size="sm" />
            <PlayerIdentity user={userLong} size="sm" meta="98.12% acc · 12,345 plays" />
            <PlayerIdentity user={userNoCountry} size="sm" />
          </div>
        </div>
        <div class="gallery-panel">
          <h3 class="gallery-panel__title">News preview</h3>
          <NewsPreview post={newsShort} variant="compact" showReadMore={false} />
          <NewsPreview post={newsLong} variant="full" />
        </div>
      </div>

      <div class="gallery-spaced">
        <ThemeProvider theme="rankings" bare>
          <div class="gallery-theme-surface">
            <h3 class="gallery-panel__title">Ranking rows (rankings theme)</h3>
            <div class="table-scroll">
              <table class="data gallery-ranking-table">
                <thead>
                  <tr>
                    <th class="num">Rank</th>
                    <th>Player</th>
                    <th class="num">pp</th>
                    <th class="num">Ranked score</th>
                    <th class="num gallery-ranking-table__hide-sm">Accuracy</th>
                    <th class="num gallery-ranking-table__hide-sm">Plays</th>
                  </tr>
                </thead>
                <tbody>
                  {#each sampleRanking as entry, index (entry.user?.id ?? index)}
                    <RankingRow {entry} {index} pageNumber={1} type="performance" countryFilter={index === 0} />
                  {/each}
                </tbody>
              </table>
            </div>
          </div>
        </ThemeProvider>
      </div>

      <div class="gallery-spaced">
        <ThemeProvider theme="users" bare>
          <div class="gallery-theme-surface">
            <ProfileLayout>
              {#snippet header()}
                <ProfileHeader profile={sampleProfile} mode="osu" />
              {/snippet}
              {#snippet navigation()}
                <SectionTabs
                  label="Fixture rulesets"
                  options={modes}
                  value="osu"
                  onchange={() => {}}
                />
              {/snippet}
              {#snippet summary()}
                <dl class="gallery-profile-summary">
                  <div><dt>Global rank</dt><dd class="num">#14</dd></div>
                  <div><dt>Performance</dt><dd class="num">2,319 pp</dd></div>
                  <div><dt>Accuracy</dt><dd class="num">97.42%</dd></div>
                  <div><dt>Play count</dt><dd class="num">7,421</dd></div>
                </dl>
              {/snippet}
              {#snippet main()}
                <section class="section">
                  <div class="section-head">
                    <h2 class="section-title">Best scores</h2>
                  </div>
                  <ScoreTable scores={sampleScores} />
                </section>
              {/snippet}
              {#snippet aside()}
                <section class="gallery-panel">
                  <h3 class="gallery-panel__title">Details</h3>
                  <dl class="kv">
                    <dt>Country</dt>
                    <dd>JP</dd>
                    <dt>Joined</dt>
                    <dd class="num">2024-03-18</dd>
                    <dt>Status</dt>
                    <dd>Online</dd>
                  </dl>
                </section>
              {/snippet}
            </ProfileLayout>
          </div>
        </ThemeProvider>
      </div>
    </section>

    <section class="gallery-section" aria-labelledby="gallery-layouts-title">
      <div class="section-head">
        <h2 id="gallery-layouts-title" class="section-title">Article layout and content</h2>
        <span class="muted tiny">news theme</span>
      </div>
      <ThemeProvider theme="news" bare>
        <div class="gallery-theme-surface">
          <ArticleLayout>
            {#snippet sidebar()}
              <div class="gallery-panel">
                <h3 class="gallery-panel__title">Archive</h3>
                <NewsPreview post={newsShort} variant="compact" showReadMore={false} />
                <NewsPreview post={newsLong} variant="compact" showReadMore={false} />
              </div>
            {/snippet}
            <article class="gallery-article">
              <h1>Sample article fixture</h1>
              <p class="muted small">Synthetic content for the ArticleLayout and Markdown component.</p>
              <Markdown
                markdown={'## Section heading\n\nA short paragraph with **bold text**, an [example link](/beatmaps) and a list:\n\n- First item\n- Second item\n\n> A blockquote used to test reading rhythm.'}
              />
            </article>
          </ArticleLayout>
        </div>
      </ThemeProvider>
    </section>
  </ListingLayout>
{/if}

<style>
  .gallery-intro {
    display: grid;
    gap: 7px;
  }

  .gallery-intro p {
    margin: 0;
    max-width: 72ch;
  }

  .gallery-kicker {
    color: var(--accent-strong);
    font-size: 12px;
    font-weight: 600;
  }

  .gallery-section {
    margin-bottom: var(--space-8);
  }

  .theme-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
  }

  .theme-cell {
    display: grid;
    align-content: start;
    gap: 10px;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg);
    color: var(--ink);
  }

  .theme-cell__head {
    font-size: 13px;
  }

  .swatches {
    display: flex;
    gap: 4px;
  }

  .swatches span {
    width: 18px;
    height: 18px;
    border: 1px solid var(--line);
    border-radius: var(--radius-xs);
  }

  .theme-cell__row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .theme-cell :global(.section-tabs) {
    max-width: 100%;
  }

  .gallery-grid {
    display: grid;
    gap: 20px;
  }

  .gallery-grid--two {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .gallery-panel {
    display: grid;
    align-content: start;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }

  .gallery-panel__title {
    margin: 0;
    color: var(--ink-soft);
    font-size: 13px;
    font-weight: 600;
  }

  .gallery-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .gallery-row--tall {
    align-items: flex-start;
    min-height: 46px;
    padding-top: 42px;
  }

  .gallery-open-menu :global(.ui-dropdown__menu) {
    position: static;
    margin-top: 6px;
  }

  .gallery-row--align-end {
    align-items: flex-end;
  }

  .gallery-stack {
    display: grid;
    gap: 8px;
  }

  .gallery-spaced {
    margin-top: 14px;
  }

  .gallery-note {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  .gallery-trigger {
    padding: 5px 9px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--ink-soft);
    font-size: 12px;
  }

  .gallery-theme-surface {
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg);
    color: var(--ink);
  }

  .gallery-profile-summary {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin: 0;
    padding: 12px 0;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .gallery-profile-summary dt {
    color: var(--muted);
    font-size: 12px;
  }

  .gallery-profile-summary dd {
    margin: 2px 0 0;
    color: var(--ink);
    font-size: 15px;
    font-weight: 600;
  }

  .gallery-article {
    max-width: 68ch;
  }

  .gallery-article h1 {
    margin-bottom: 4px;
  }

  @media (max-width: 1000px) {
    .theme-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 760px) {
    .gallery-grid--two {
      grid-template-columns: 1fr;
    }

    .gallery-profile-summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 700px) {
    .gallery-ranking-table {
      min-width: 0;
    }

    .gallery-ranking-table__hide-sm {
      display: none;
    }
  }

  @media (max-width: 520px) {
    .theme-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
