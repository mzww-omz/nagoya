<script lang="ts">
  import {
    api,
    ApiError,
    type NewsAdminPost
  } from '$lib/api';
  import { session } from '$lib/auth';
  import { formatDateTime, formatNumber, plainPreview } from '$lib/format';
  import { renderMarkdown } from '$lib/markdown';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import SectionTabs from '$lib/components/SectionTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  type NewsFilter = 'all' | 'published' | 'drafts';

  let posts = $state<NewsAdminPost[]>([]);
  let loading = $state(false);
  let loadedFor = $state<number | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let filter = $state<NewsFilter>('all');

  let editorOpen = $state(false);
  let editingId = $state<number | null>(null);
  let title = $state('');
  let slug = $state('');
  let body = $state('');
  let visible = $state(false);
  let saving = $state(false);
  let formError = $state<string | null>(null);

  let artInput: HTMLInputElement | undefined = $state();
  let artBusy = $state(false);
  let artProgress = $state(0);
  let confirmDelete = $state<number | null>(null);
  let rowBusy = $state<number | null>(null);

  const canModerate = $derived(Boolean($session.user?.is_moderator));
  const currentUserId = $derived($session.user?.id ?? null);
  const editingPost = $derived(
    editingId === null ? null : (posts.find((post) => post.id === editingId) ?? null)
  );

  const tabs = $derived([
    { id: 'all', label: 'all', count: posts.length },
    {
      id: 'published',
      label: 'published',
      count: posts.filter((post) => post.visible).length
    },
    { id: 'drafts', label: 'drafts', count: posts.filter((post) => !post.visible).length }
  ]);
  const filteredPosts = $derived(
    posts.filter((post) =>
      filter === 'all' ? true : filter === 'published' ? post.visible : !post.visible
    )
  );

  $effect(() => {
    if (!$session.loaded || !canModerate || currentUserId === null) return;
    if (loadedFor !== currentUserId) {
      loadedFor = currentUserId;
      void load();
    }
  });

  async function load() {
    loading = true;
    error = null;
    try {
      const response = await api.modNews();
      posts = response.posts;
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to load news posts';
    } finally {
      loading = false;
    }
  }

  function resetEditor() {
    editorOpen = false;
    editingId = null;
    title = '';
    slug = '';
    body = '';
    visible = false;
    formError = null;
    artProgress = 0;
    if (artInput) artInput.value = '';
  }

  function startNew() {
    error = null;
    notice = null;
    editingId = null;
    title = '';
    slug = '';
    body = '';
    visible = false;
    formError = null;
    editorOpen = true;
  }

  function startEdit(post: NewsAdminPost) {
    error = null;
    notice = null;
    editingId = post.id;
    title = post.title;
    slug = post.slug;
    body = post.body ?? '';
    visible = post.visible;
    formError = null;
    editorOpen = true;
    if (artInput) artInput.value = '';
  }

  async function save() {
    formError = null;
    error = null;
    notice = null;
    if (!title.trim()) {
      formError = 'A title is required.';
      return;
    }
    if (!body.trim()) {
      formError = 'A Markdown body is required.';
      return;
    }
    saving = true;
    try {
      if (editingId === null) {
        const created = await api.createNews({
          title: title.trim(),
          slug: slug.trim() || undefined,
          body,
          visible
        });
        editingId = created.id;
        slug = created.slug;
        notice = visible ? 'Announcement published.' : 'Draft saved.';
      } else {
        const updated = await api.updateNews(editingId, {
          title: title.trim(),
          slug: slug.trim(),
          body,
          visible
        });
        slug = updated.slug;
        title = updated.title;
        notice = updated.visible ? 'Announcement updated and published.' : 'Draft updated.';
      }
      await load();
    } catch (err) {
      formError = err instanceof ApiError ? err.message : 'failed to save the post';
    } finally {
      saving = false;
    }
  }

  async function toggleVisibility(post: NewsAdminPost) {
    error = null;
    notice = null;
    rowBusy = post.id;
    try {
      const updated = await api.updateNews(post.id, {
        title: post.title,
        slug: post.slug,
        body: post.body ?? '',
        visible: !post.visible
      });
      notice = updated.visible ? `“${updated.title}” published.` : `“${updated.title}” moved to drafts.`;
      if (editingId === post.id) visible = updated.visible;
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to change visibility';
    } finally {
      rowBusy = null;
    }
  }

  async function remove(post: NewsAdminPost) {
    error = null;
    notice = null;
    rowBusy = post.id;
    try {
      await api.deleteNews(post.id);
      notice = `“${post.title}” deleted.`;
      if (editingId === post.id) resetEditor();
      confirmDelete = null;
      await load();
    } catch (err) {
      error = err instanceof ApiError ? err.message : 'failed to delete the post';
    } finally {
      rowBusy = null;
    }
  }

  async function uploadArtwork(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file || editingId === null) return;
    error = null;
    notice = null;
    formError = null;
    if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) {
      formError = 'Artwork must be a JPEG, PNG or WebP image.';
      input.value = '';
      return;
    }
    if (file.size > 8 * 1024 * 1024) {
      formError = 'Artwork is larger than the 8 MB limit.';
      input.value = '';
      return;
    }
    artBusy = true;
    artProgress = 0;
    try {
      await api.uploadNewsArtwork(editingId, file, (percent) => (artProgress = percent));
      notice = 'Artwork updated.';
      await load();
    } catch (err) {
      formError = err instanceof ApiError ? err.message : 'artwork upload failed';
    } finally {
      artBusy = false;
      artProgress = 0;
      input.value = '';
    }
  }

  async function removeArtwork() {
    if (editingId === null) return;
    error = null;
    notice = null;
    artBusy = true;
    try {
      await api.deleteNewsArtwork(editingId);
      notice = 'Artwork removed.';
      await load();
    } catch (err) {
      formError = err instanceof ApiError ? err.message : 'failed to remove artwork';
    } finally {
      artBusy = false;
    }
  }
</script>

<svelte:head>
  <title>News management — Nagoya</title>
</svelte:head>

<PageHeader title="news management" icon="news">
  {#snippet actions()}
    <a class="btn btn--secondary btn--sm" href="/mod">
      <span aria-hidden="true">←</span> moderation
    </a>
    <a class="btn btn--secondary btn--sm" href="/news">public news</a>
    {#if canModerate}
      <button type="button" class="btn btn--primary btn--sm" onclick={startNew}>
        <Icon name="file-lines" /> new post
      </button>
    {/if}
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  {#if !$session.loaded}
    <section class="page-section">
      <StatePanel kind="loading" title="Checking permissions…" />
    </section>
  {:else if !$session.user}
    <section class="page-section">
      <StatePanel
        kind="auth"
        title="Moderator sign-in required"
        description="News management requires a signed-in moderator account. Authorization is enforced by the API for every request."
        actionLabel="Log in"
        href="/login?next=/mod/news"
      />
    </section>
  {:else if !canModerate}
    <section class="page-section">
      <StatePanel
        kind="auth"
        title="Moderator privilege required"
        description="Your account does not hold moderator permissions. This page cannot bypass the server-side checks on news endpoints."
      />
    </section>
  {:else}
    {#if error}
      <p class="notice notice--error page-notice" role="alert">{error}</p>
    {/if}
    {#if notice}
      <p class="notice notice--success page-notice" role="status">{notice}</p>
    {/if}

    {#if editorOpen}
      <section class="page-section" id="news-editor" aria-labelledby="news-editor-heading">
        <div class="page-section__head">
          <div class="section-head">
            <h2 id="news-editor-heading">{editingId === null ? 'new post' : `edit post #${editingId}`}</h2>
            <p>Write safe Markdown, save as a draft or publish immediately. Changes are applied server-side.</p>
          </div>
          <button type="button" class="btn btn--ghost btn--sm" onclick={resetEditor}>close editor</button>
        </div>

        <div class="surface-panel news-editor">
          {#if formError}
            <p class="notice notice--error" role="alert">{formError}</p>
          {/if}
          <form
            class="news-editor__form"
            onsubmit={(event) => {
              event.preventDefault();
              void save();
            }}
          >
            <div class="field-row">
              <div class="field">
                <label for="news-title">Title</label>
                <input id="news-title" type="text" bind:value={title} required maxlength="200" />
              </div>
              <div class="field">
                <label for="news-slug">Slug</label>
                <input
                  id="news-slug"
                  type="text"
                  bind:value={slug}
                  placeholder="auto-generated from title when empty"
                  maxlength="120"
                  autocomplete="off"
                />
              </div>
            </div>

            <div class="field">
              <label for="news-body">Markdown body</label>
              <textarea id="news-body" rows="10" bind:value={body} required></textarea>
              <span class="field__hint">Raw HTML is escaped by the Markdown renderer; headings, lists, links and code blocks are supported.</span>
            </div>

            <div class="news-editor__options">
              <label class="news-check">
                <input type="checkbox" bind:checked={visible} />
                <span>Published (visible on the public news feed)</span>
              </label>
              <div class="form-actions">
                <button type="submit" class="btn btn--primary btn--sm" disabled={saving || artBusy}>
                  {saving
                    ? 'saving…'
                    : editingId === null
                      ? visible
                        ? 'publish post'
                        : 'save draft'
                      : 'save changes'}
                </button>
                {#if editingId !== null}
                  <button
                    type="button"
                    class="btn btn--secondary btn--sm"
                    disabled={rowBusy === editingId}
                    onclick={() => {
                      const post = editingPost;
                      if (post) void toggleVisibility(post);
                    }}
                  >
                    {editingPost?.visible ? 'unpublish' : 'publish now'}
                  </button>
                {/if}
              </div>
            </div>
          </form>

          <div class="news-editor__preview">
            <div class="surface-panel__head"><h3>preview</h3></div>
            {#if body.trim()}
              <div class="markdown-body">{@html renderMarkdown(body)}</div>
            {:else}
              <p class="field__hint">Start typing to preview the rendered Markdown.</p>
            {/if}
          </div>

          <div class="news-editor__artwork">
            <div class="surface-panel__head">
              <h3>artwork</h3>
              {#if editingPost?.artwork_url}
                <span class="surface-panel__meta">attached</span>
              {/if}
            </div>
            {#if editingId === null}
              <p class="field__hint">Save the post first, then upload artwork.</p>
            {:else}
              <div class="news-editor__art-row">
                {#if editingPost?.artwork_url}
                  <div class="news-editor__art-preview">
                    <img src={editingPost.artwork_thumb_url ?? editingPost.artwork_url} alt="Current news artwork" />
                  </div>
                {:else}
                  <div class="news-editor__art-preview news-editor__art-preview--empty">
                    <Icon name="gallery" />
                    <span>typographic fallback</span>
                  </div>
                {/if}
                <div class="news-editor__art-actions">
                  <input
                    bind:this={artInput}
                    id="news-artwork-file"
                    class="sr-only"
                    type="file"
                    accept="image/jpeg,image/png,image/webp"
                    onchange={uploadArtwork}
                    disabled={artBusy}
                  />
                  <label class="btn btn--secondary btn--sm" for="news-artwork-file">
                    <Icon name="download" /> {editingPost?.artwork_url ? 'replace image' : 'upload image'}
                  </label>
                  {#if editingPost?.artwork_url}
                    <button
                      type="button"
                      class="btn btn--danger btn--sm"
                      disabled={artBusy}
                      onclick={removeArtwork}
                    >
                      remove artwork
                    </button>
                  {/if}
                  {#if artBusy}
                    <div
                      class="news-editor__progress"
                      role="progressbar"
                      aria-valuemin="0"
                      aria-valuemax="100"
                      aria-valuenow={artProgress}
                    >
                      <span style="width:{artProgress}%"></span>
                    </div>
                    <span class="field__hint">uploading {artProgress}%</span>
                  {/if}
                  <p class="field__hint">JPEG, PNG or WebP up to 8 MB. Stored at 1600×1200 with a 640px thumbnail; metadata is stripped.</p>
                </div>
              </div>
            {/if}
          </div>
        </div>
      </section>
    {/if}

    <section class="page-section" aria-label="All news posts">
      <div class="surface-panel">
        <div class="news-admin-toolbar">
          <SectionTabs
            {tabs}
            active={filter}
            onchange={(id) => (filter = id as NewsFilter)}
            label="News post filter"
          />
          <button type="button" class="btn btn--secondary btn--sm" disabled={loading} onclick={() => load()}>
            <Icon name="rotate" /> {loading ? 'loading…' : 'refresh'}
          </button>
        </div>

        {#if loading && posts.length === 0}
          <StatePanel kind="loading" title="Loading news posts…" />
        {:else if filteredPosts.length === 0}
          <StatePanel
            kind="empty"
            icon="news"
            title={filter === 'all' ? 'No news posts yet' : `No ${filter} posts`}
            description="Create a post with the “new post” button to get started."
          />
        {:else}
          <div class="news-admin-list">
            {#each filteredPosts as post (post.id)}
              <article class="news-admin-row">
                <div class="news-admin-row__thumb">
                  {#if post.artwork_thumb_url || post.artwork_url}
                    <img src={post.artwork_thumb_url ?? post.artwork_url} alt="" loading="lazy" />
                  {:else}
                    <Icon name="news" />
                  {/if}
                </div>
                <div class="news-admin-row__main">
                  <div class="news-admin-row__title-row">
                    <span class="news-admin-row__title">{post.title}</span>
                    <span class="pill {post.visible ? 'pill--playing' : 'pill--idle'}">{post.status}</span>
                    <span class="surface-panel__meta">#{post.id} · {post.slug}</span>
                  </div>
                  <div class="news-admin-row__meta">
                    <span>by {post.author || 'unknown'}</span>
                    <span aria-hidden="true">·</span>
                    <span>published {formatDateTime(post.published_at)}</span>
                    {#if post.updated_at !== post.published_at}
                      <span aria-hidden="true">·</span>
                      <span>updated {formatDateTime(post.updated_at)}</span>
                    {/if}
                  </div>
                  {#if post.preview}
                    <p class="news-admin-row__preview">{plainPreview(post.preview, 180)}</p>
                  {/if}
                </div>
                <div class="news-admin-row__actions">
                  <button type="button" class="btn btn--secondary btn--sm" onclick={() => startEdit(post)}>
                    edit
                  </button>
                  <button
                    type="button"
                    class="btn btn--ghost btn--sm"
                    disabled={rowBusy === post.id}
                    onclick={() => toggleVisibility(post)}
                  >
                    {rowBusy === post.id ? 'working…' : post.visible ? 'unpublish' : 'publish'}
                  </button>
                  {#if confirmDelete === post.id}
                    <span class="field__hint">Delete permanently?</span>
                    <button
                      type="button"
                      class="btn btn--danger btn--sm"
                      disabled={rowBusy === post.id}
                      onclick={() => remove(post)}
                    >
                      yes, delete
                    </button>
                    <button type="button" class="btn btn--ghost btn--sm" onclick={() => (confirmDelete = null)}>
                      cancel
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="btn btn--ghost btn--sm"
                      disabled={rowBusy === post.id}
                      onclick={() => (confirmDelete = post.id)}
                    >
                      delete
                    </button>
                  {/if}
                </div>
              </article>
            {/each}
          </div>
          <p class="field__hint news-admin-count">
            {formatNumber(filteredPosts.length)} of {formatNumber(posts.length)} posts shown
          </p>
        {/if}
      </div>
    </section>
  {/if}
</main>

<style>
  .page-notice {
    margin-bottom: 10px;
  }

  .news-editor {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .news-editor__form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .news-editor__options {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .news-check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--l1);
    font-family: var(--font);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .news-editor__preview {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .news-editor__preview .markdown-body {
    margin-top: 6px;
  }

  .news-editor__artwork {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .news-editor__art-row {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
    margin-top: 8px;
  }

  .news-editor__art-preview {
    width: 180px;
    aspect-ratio: 4 / 3;
    border-radius: var(--radius-md);
    overflow: hidden;
    background: var(--b4);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .news-editor__art-preview img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .news-editor__art-preview--empty {
    flex-direction: column;
    gap: 4px;
    color: var(--l3);
    font-family: var(--font);
    font-size: 10.5px;
    font-weight: 600;
  }

  .news-editor__art-actions {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    flex: 1 1 200px;
  }

  .news-editor__progress {
    width: 100%;
    height: 5px;
    border-radius: var(--radius-pill);
    background: var(--b4);
    overflow: hidden;
  }

  .news-editor__progress span {
    display: block;
    height: 100%;
    background: var(--h1);
  }

  .news-admin-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 10px;
  }

  .news-admin-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .news-admin-row {
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr) auto;
    gap: 12px;
    align-items: start;
    padding: 10px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .news-admin-row__thumb {
    width: 72px;
    aspect-ratio: 4 / 3;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--b4);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--l3);
  }

  .news-admin-row__thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .news-admin-row__main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .news-admin-row__title-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .news-admin-row__title {
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
    overflow-wrap: anywhere;
  }

  .news-admin-row__meta {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    color: var(--l3);
    font-family: var(--font);
    font-size: 11px;
    font-weight: 600;
  }

  .news-admin-row__preview {
    color: var(--l2);
    font-family: var(--font);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .news-admin-row__actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
    flex-wrap: wrap;
    max-width: 280px;
  }

  .news-admin-count {
    margin-top: 10px;
  }

  @media (max-width: 760px) {
    .news-admin-row {
      grid-template-columns: 56px minmax(0, 1fr);
    }

    .news-admin-row__actions {
      grid-column: 1 / -1;
      justify-content: flex-start;
      max-width: none;
    }
  }
</style>
