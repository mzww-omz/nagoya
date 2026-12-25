<script lang="ts">
  import { tick } from 'svelte';
  import { api, ApiError } from '$lib/api';
  import { refreshSession } from '$lib/auth';
  import Icon from './Icon.svelte';

  let {
    kind,
    title,
    currentUrl,
    onchange
  }: {
    kind: 'avatar' | 'profile_cover';
    title: string;
    currentUrl?: string | null;
    onchange: (url: string | null) => void;
  } = $props();

  const inputId = $props.id();
  const isAvatar = $derived(kind === 'avatar');
  const outputWidth = $derived(isAvatar ? 512 : 1600);
  const outputHeight = $derived(isAvatar ? 512 : 600);
  const previewWidth = $derived(isAvatar ? 360 : 480);
  const previewHeight = $derived(isAvatar ? 360 : 270);

  let fileInput: HTMLInputElement | undefined = $state();
  let previewCanvas: HTMLCanvasElement | undefined = $state();
  let sourceUrl = $state<string | null>(null);
  let image: HTMLImageElement | null = null;
  let imageReady = $state(false);
  let fileName = $state('');
  let zoom = $state(1);
  let offsetX = $state(0);
  let offsetY = $state(0);
  let busy = $state(false);
  let progress = $state(0);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  function clearSource() {
    if (sourceUrl) URL.revokeObjectURL(sourceUrl);
    sourceUrl = null;
    image = null;
    imageReady = false;
    fileName = '';
    zoom = 1;
    offsetX = 0;
    offsetY = 0;
    if (fileInput) fileInput.value = '';
  }

  async function onFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    error = null;
    notice = null;
    if (!file) return;
    const allowed = ['image/jpeg', 'image/png', 'image/webp'];
    if (!allowed.includes(file.type)) {
      error = 'Use a JPEG, PNG or WebP image.';
      input.value = '';
      return;
    }
    if (file.size > 8 * 1024 * 1024) {
      error = 'Image is larger than the 8 MB upload limit.';
      input.value = '';
      return;
    }
    clearSource();
    fileName = file.name;
    sourceUrl = URL.createObjectURL(file);
    const loaded = new Image();
    loaded.onload = async () => {
      image = loaded;
      imageReady = true;
      await tick();
      if (previewCanvas) draw(previewCanvas);
    };
    loaded.onerror = () => {
      clearSource();
      error = 'This image could not be decoded.';
    };
    loaded.src = sourceUrl;
  }

  function draw(canvas: HTMLCanvasElement) {
    if (!image || !imageReady) return;
    canvas.width = canvas.clientWidth * Math.min(2, window.devicePixelRatio || 1);
    canvas.height = Math.round(canvas.width * (canvas.clientHeight / Math.max(1, canvas.clientWidth)));
    drawInto(canvas, canvas.width, canvas.height);
  }

  function drawInto(canvas: HTMLCanvasElement, width: number, height: number) {
    if (!image) return;
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, width, height);
    ctx.fillStyle = '#111';
    ctx.fillRect(0, 0, width, height);
    const iw = image.naturalWidth;
    const ih = image.naturalHeight;
    const baseScale = Math.max(width / iw, height / ih);
    const scale = baseScale * zoom;
    const overflowX = Math.max(0, iw * scale - width);
    const overflowY = Math.max(0, ih * scale - height);
    const dx = (width - iw * scale) / 2 + (offsetX / 100) * (overflowX / 2);
    const dy = (height - ih * scale) / 2 + (offsetY / 100) * (overflowY / 2);
    ctx.drawImage(image, dx, dy, iw * scale, ih * scale);
  }

  $effect(() => {
    zoom;
    offsetX;
    offsetY;
    imageReady;
    if (previewCanvas && imageReady) draw(previewCanvas);
  });

  function outputBlob(): Promise<Blob> {
    return new Promise((resolve, reject) => {
      const canvas = document.createElement('canvas');
      drawInto(canvas, outputWidth, outputHeight);
      canvas.toBlob(
        (blob) => (blob ? resolve(blob) : reject(new Error('could not prepare image'))),
        'image/jpeg',
        0.9
      );
    });
  }

  async function save() {
    if (!imageReady || busy) return;
    error = null;
    notice = null;
    busy = true;
    progress = 0;
    try {
      const blob = await outputBlob();
      const name = fileName.replace(/\.[^.]+$/, '') + '.jpg';
      const result = isAvatar
        ? await api.uploadAvatar(blob, (value) => (progress = value))
        : await api.uploadProfileCover(blob, (value) => (progress = value));
      const url = isAvatar ? (result as { avatar_url: string }).avatar_url : (result as { profile_cover_url: string }).profile_cover_url;
      onchange(url);
      clearSource();
      await refreshSession();
      notice = `${title} updated.`;
    } catch (err) {
      error = err instanceof ApiError ? err.message : err instanceof Error ? err.message : 'upload failed';
    } finally {
      busy = false;
      progress = 0;
    }
  }

  async function remove() {
    if (busy) return;
    error = null;
    notice = null;
    busy = true;
    try {
      if (isAvatar) await api.deleteAvatar();
      else await api.deleteProfileCover();
      onchange(null);
      clearSource();
      await refreshSession();
      notice = `${title} removed; default restored.`;
    } catch (err) {
      error = err instanceof ApiError ? err.message : err instanceof Error ? err.message : 'removal failed';
    } finally {
      busy = false;
    }
  }

  function resetPosition() {
    zoom = 1;
    offsetX = 0;
    offsetY = 0;
  }
</script>

<div class="image-uploader">
  <div class="image-uploader__preview">
    {#if sourceUrl && imageReady}
      <canvas
        bind:this={previewCanvas}
        class="image-uploader__canvas"
        style="aspect-ratio:{previewWidth}/{previewHeight}"
        aria-label="Preview of cropped {title}"
      ></canvas>
    {:else if currentUrl}
      <img class="image-uploader__current" src={currentUrl} alt="Current {title}" />
    {:else}
      <div class="image-uploader__empty">
        <Icon name={isAvatar ? 'user' : 'gallery'} />
        <span>default {isAvatar ? 'initials avatar' : 'gradient cover'} active</span>
      </div>
    {/if}
  </div>

  <div class="image-uploader__controls">
    <div class="image-uploader__head">
      <h3>{title}</h3>
      {#if fileName}<span class="surface-panel__meta">{fileName}</span>{/if}
    </div>

    {#if error}<p class="notice notice--error" role="alert">{error}</p>{/if}
    {#if notice}<p class="notice notice--success" role="status">{notice}</p>{/if}

    <div class="image-uploader__actions">
      <label class="btn btn--secondary btn--sm" for={inputId}>
        <Icon name="download" /> choose image
      </label>
      <input
        id={inputId}
        bind:this={fileInput}
        class="sr-only"
        type="file"
        accept="image/jpeg,image/png,image/webp"
        onchange={onFile}
        disabled={busy}
      />
      {#if sourceUrl && imageReady}
        <button type="button" class="btn btn--primary btn--sm" onclick={save} disabled={busy}>
          {busy ? `uploading ${progress}%` : 'save image'}
        </button>
        <button type="button" class="btn btn--ghost btn--sm" onclick={() => clearSource()} disabled={busy}>
          cancel
        </button>
        <button type="button" class="btn btn--ghost btn--sm" onclick={resetPosition} disabled={busy}>
          reset crop
        </button>
      {:else if currentUrl}
        <button type="button" class="btn btn--danger btn--sm" onclick={remove} disabled={busy}>
          {busy ? 'removing…' : 'remove'}
        </button>
      {/if}
    </div>

    {#if busy && progress > 0}
      <div class="image-uploader__progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={progress} aria-label="Upload progress">
        <span style="width:{progress}%"></span>
      </div>
    {/if}

    {#if sourceUrl && imageReady}
      <div class="image-uploader__crop">
        <label for="{inputId}-zoom">
          <span>zoom</span>
          <input id="{inputId}-zoom" type="range" min="1" max="3" step="0.02" bind:value={zoom} />
        </label>
        <label for="{inputId}-x">
          <span>horizontal</span>
          <input id="{inputId}-x" type="range" min="-100" max="100" step="1" bind:value={offsetX} />
        </label>
        <label for="{inputId}-y">
          <span>vertical</span>
          <input id="{inputId}-y" type="range" min="-100" max="100" step="1" bind:value={offsetY} />
        </label>
      </div>
    {/if}

    <p class="field__hint">
      JPEG, PNG or WebP · up to 8 MB. The server validates and re-encodes the image (stripping metadata) and generates thumbnails.
      {#if isAvatar}Square crop; {outputWidth}×{outputHeight}.{:else}Wide crop; {outputWidth}×{outputHeight}.{/if}
    </p>
  </div>
</div>

<style>
  .image-uploader {
    display: grid;
    grid-template-columns: minmax(120px, 200px) minmax(0, 1fr);
    gap: 14px;
    align-items: start;
  }

  .image-uploader__preview {
    border-radius: var(--radius-md);
    overflow: hidden;
    background: var(--b3);
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 104px;
  }

  .image-uploader__current,
  .image-uploader__canvas {
    display: block;
    width: 100%;
    height: auto;
    object-fit: cover;
  }

  .image-uploader__empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 14px 8px;
    color: var(--l3);
    font-family: var(--font);
    font-size: 10.5px;
    font-weight: 600;
    text-align: center;
  }

  .image-uploader__empty :global(.icon) {
    width: 22px;
    height: 22px;
    color: var(--l2);
  }

  .image-uploader__controls {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .image-uploader__head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .image-uploader__head h3 {
    margin: 0;
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 700;
    text-transform: capitalize;
  }

  .image-uploader__actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .image-uploader__progress {
    height: 5px;
    border-radius: var(--radius-pill);
    background: var(--b3);
    overflow: hidden;
  }

  .image-uploader__progress span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--h1);
    transition: width 120ms ease;
  }

  .image-uploader__crop {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .image-uploader__crop label {
    display: grid;
    grid-template-columns: 76px minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    color: var(--l2);
    font-family: var(--font);
    font-size: 11px;
    font-weight: 700;
  }

  .image-uploader__crop input[type='range'] {
    width: 100%;
    min-height: 0;
    padding: 0;
    accent-color: var(--h1);
    background: transparent;
    border: 0;
    box-shadow: none;
  }

  @media (max-width: 520px) {
    .image-uploader {
      grid-template-columns: 1fr;
    }

    .image-uploader__preview {
      max-width: 240px;
    }
  }
</style>
