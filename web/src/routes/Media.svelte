<script lang="ts">
  import { app, send, haptic, artSrc } from '../lib/store.svelte';
  import Fader from '../components/Fader.svelte';
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import SkipBack from '@lucide/svelte/icons/skip-back';
  import SkipForward from '@lucide/svelte/icons/skip-forward';
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import Disc3 from '@lucide/svelte/icons/disc-3';

  let player = $derived(app.media.players.find((p) => p.id === app.media.active) ?? null);
  let now = $state(performance.now());
  $effect(() => { const t = setInterval(() => (now = performance.now()), 500); return () => clearInterval(t); });
  let position = $derived.by(() => {
    if (!player) return 0;
    const extra = player.status === 'Playing' ? (now - app.mediaAt) * 1000 : 0;
    return Math.min(player.length_us || Infinity, player.position_us + extra);
  });
  let art = $derived(player?.art_url ? artSrc(player.art_url) : '');
  let artFailed = $state(false);
  $effect(() => { void art; artFailed = false; });
  let playing = $derived(player?.status === 'Playing');

  // Scrubbing
  let scrub = $state<number | null>(null);
  let bar = $state<HTMLDivElement>();
  function scrubAt(e: PointerEvent) {
    const r = bar!.getBoundingClientRect();
    scrub = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  }
  function scrubDown(e: PointerEvent) { if (!player?.can_seek || !player.length_us) return; bar!.setPointerCapture(e.pointerId); scrubAt(e); }
  function scrubMove(e: PointerEvent) { if (scrub !== null) scrubAt(e); }
  function scrubUp() {
    if (scrub === null || !player) return;
    send({ type: 'media_seek', position_us: Math.round(scrub * player.length_us) });
    const s = scrub; setTimeout(() => { if (scrub === s) scrub = null; }, 600);
  }
  let frac = $derived(scrub ?? (player?.length_us ? position / player.length_us : 0));

  function fmt(us: number) {
    const s = Math.max(0, Math.floor(us / 1e6));
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    return (h ? `${h}:${String(m).padStart(2, '0')}` : `${m}`) + `:${String(sec).padStart(2, '0')}`;
  }
  function act(action: string) { haptic(); send({ type: 'media', action }); }
</script>

{#if player}
  <section class="now">
    {#if art && !artFailed}<div class="ambient" style="background-image:url('{art}')"></div>{/if}
    <div class="cover">
      {#if art && !artFailed}
        <img src={art} alt="" onerror={() => (artFailed = true)} />
      {:else}
        <Disc3 size={56} strokeWidth={1.25} />
      {/if}
    </div>

    <div class="meta">
      <div class="title truncate">{player.title || 'Nothing playing'}</div>
      <div class="artist truncate">{player.artist || player.name}</div>
    </div>

    {#if player.length_us > 0}
      <div class="scrub" class:live={scrub !== null} bind:this={bar} role="slider" tabindex="-1" aria-label="Position"
        aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(frac * 100)}
        onpointerdown={scrubDown} onpointermove={scrubMove} onpointerup={scrubUp} onpointercancel={scrubUp}>
        <div class="rail"><div class="done" style="width:{frac * 100}%"></div></div>
      </div>
      <div class="times num"><span>{fmt(frac * player.length_us)}</span><span>-{fmt(player.length_us - frac * player.length_us)}</span></div>
    {/if}

    <div class="controls">
      <button class="skip" onclick={() => act('previous')} disabled={!player.can_go_previous} aria-label="Previous"><SkipBack size={26} fill="currentColor" /></button>
      <button class="play" onclick={() => act('play_pause')} aria-label={playing ? 'Pause' : 'Play'}>
        {#if playing}<Pause size={30} fill="currentColor" strokeWidth={0} />{:else}<Play size={30} fill="currentColor" strokeWidth={0} />{/if}
      </button>
      <button class="skip" onclick={() => act('next')} disabled={!player.can_go_next} aria-label="Next"><SkipForward size={26} fill="currentColor" /></button>
    </div>
    <div class="source faint small">{player.name}</div>
  </section>
{:else}
  <section class="now idle">
    <div class="cover"><Disc3 size={56} strokeWidth={1.25} /></div>
    <p class="dim">Nothing is playing</p>
    <p class="faint small">Start music or a video in Brave, Spotify, VLC or any other player.</p>
  </section>
{/if}

{#if app.media.players.length > 1}
  <div class="section">Playing on</div>
  <div class="chips">
    {#each app.media.players as p (p.id)}
      <button class:on={p.id === app.media.active} onclick={() => send({ type: 'media_select', player: p.id })}>
        {#if p.status === 'Playing'}<span class="eq"><i></i><i></i><i></i></span>{/if}{p.name}
      </button>
    {/each}
  </div>
{/if}

<div class="section">Volume</div>
{#if app.audio}
  <Fader value={app.audio.volume} label="Output" muted={app.audio.muted} onchange={(v) => send({ type: 'volume_set', value: v })}
    ontapicon={() => send({ type: 'volume_mute', mute: null })}>
    {#snippet icon()}{#if app.audio?.muted}<VolumeX size={22} />{:else}<Volume2 size={22} />{/if}{/snippet}
  </Fader>
{:else}
  <div class="empty">Waiting for audio…</div>
{/if}

<style>
  .now { position: relative; overflow: hidden; display: flex; flex-direction: column; align-items: center; padding: 26px 20px 18px; border-radius: 28px; background: var(--surface); border: 1px solid var(--line); isolation: isolate; }
  .ambient { position: absolute; inset: -40%; z-index: -1; background-size: cover; background-position: center; filter: blur(60px) saturate(1.4); opacity: .45; }
  .cover { width: min(64vw, 270px); aspect-ratio: 1; border-radius: 18px; overflow: hidden; display: grid; place-items: center; background: var(--surface-2); color: var(--text-3); box-shadow: 0 20px 50px rgba(0, 0, 0, .45); }
  .cover img { width: 100%; height: 100%; object-fit: cover; }
  .meta { width: 100%; margin-top: 22px; }
  .title { font-size: 20px; font-weight: 700; letter-spacing: -.02em; }
  .artist { color: var(--text-2); margin-top: 2px; }
  .scrub { width: 100%; padding: 14px 0 8px; touch-action: none; cursor: pointer; }
  .rail { height: 5px; border-radius: 3px; background: rgba(255, 255, 255, .14); overflow: hidden; transition: height .15s var(--ease); }
  .scrub.live .rail { height: 9px; }
  .done { height: 100%; background: var(--text); }
  .times { width: 100%; display: flex; justify-content: space-between; font-size: 12px; color: var(--text-3); }
  .controls { display: flex; align-items: center; justify-content: center; gap: 28px; margin-top: 14px; }
  .skip { width: 56px; height: 56px; padding: 0; border-radius: 50%; background: transparent; color: var(--text); }
  .play { width: 76px; height: 76px; padding: 0; border-radius: 50%; background: var(--text); color: var(--bg); }
  .source { margin-top: 14px; }
  .idle { padding: 34px 20px; text-align: center; }
  .idle p { margin: 6px 0 0; }
  .idle .cover { width: 120px; margin-bottom: 14px; box-shadow: none; }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; }
  .chips button { padding: 9px 14px; border-radius: 999px; font-size: 13.5px; background: var(--surface); border: 1px solid var(--line); color: var(--text-2); }
  .chips button.on { background: var(--text); color: var(--bg); border-color: transparent; }
  .eq { display: inline-flex; align-items: flex-end; gap: 2px; height: 12px; }
  .eq i { width: 2px; background: currentColor; border-radius: 1px; animation: eq .9s ease-in-out infinite alternate; }
  .eq i:nth-child(2) { animation-delay: -.3s; } .eq i:nth-child(3) { animation-delay: -.6s; }
  @keyframes eq { from { height: 3px; } to { height: 12px; } }
</style>
