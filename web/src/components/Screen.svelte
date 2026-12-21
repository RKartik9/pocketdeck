<script lang="ts">
  import { app, send, haptic, onScreenFrame, screenAck } from '../lib/store.svelte';
  import Minimize2 from '@lucide/svelte/icons/minimize-2';
  import Maximize from '@lucide/svelte/icons/maximize';
  import Shrink from '@lucide/svelte/icons/shrink';
  import Keyboard from '@lucide/svelte/icons/keyboard';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';

  let { quality = 'medium', monitor = null }: { quality?: 'low' | 'medium' | 'high'; monitor?: number | null } = $props();

  const PRESETS = {
    low: { max_width: 960, quality: 50, fps: 6 },
    medium: { max_width: 1280, quality: 65, fps: 8 },
    high: { max_width: 1920, quality: 80, fps: 10 },
  } as const;

  let canvas: HTMLCanvasElement;
  let box: HTMLDivElement;
  let wrap: HTMLDivElement;
  let boxW = $state(0);
  let hasFrame = $state(false);
  let visible = $state(document.visibilityState === 'visible');

  // ---- stream: runs while this view is open, the page is visible and the PC is connected ----
  function start() {
    app.screen.error = '';
    send({ type: 'screen_start', ...PRESETS[quality], monitor: monitor ?? undefined });
  }
  $effect(() => {
    // app.conn: a new connection to the PC needs its own screen_start, even if the status
    // stayed 'online' (one socket replacing another).
    if (app.status !== 'online' || !visible || !app.conn) return;
    start();
    return () => send({ type: 'screen_stop' });
  });
  $effect(() => {
    const onVis = () => (visible = document.visibilityState === 'visible');
    document.addEventListener('visibilitychange', onVis);
    return () => document.removeEventListener('visibilitychange', onVis);
  });

  $effect(() => onScreenFrame(async (jpeg) => {
    try {
      const img = await createImageBitmap(jpeg);
      if (canvas.width !== img.width || canvas.height !== img.height) { canvas.width = img.width; canvas.height = img.height; }
      canvas.getContext('2d')!.drawImage(img, 0, 0);
      img.close();
      hasFrame = true;
    } catch { /* a bad frame: wait for the next one */ }
    screenAck();
  }));

  let mon = $derived(app.screen.monitors[app.screen.monitor]);
  let ratio = $derived(mon ? mon.width / mon.height : 16 / 9);

  // ---- full screen: the picture fills the phone (sideways on Android) ----
  let full = $state(false);
  let usedApi = false;
  async function enterFull() {
    full = true;
    resetZoom();
    try {
      if (wrap.requestFullscreen) { await wrap.requestFullscreen({ navigationUI: 'hide' }); usedApi = true; }
      // Only works in full screen, and not on iPhone: there, turn the phone by hand.
      if (ratio > 1) await (screen.orientation as ScreenOrientation & { lock?: (o: string) => Promise<void> }).lock?.('landscape');
    } catch { /* the CSS overlay still fills the page */ }
  }
  function exitFull() {
    full = false;
    typing = false;
    resetZoom();
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    usedApi = false;
  }
  $effect(() => {
    const onFs = () => { if (usedApi && !document.fullscreenElement) exitFull(); };
    document.addEventListener('fullscreenchange', onFs);
    return () => document.removeEventListener('fullscreenchange', onFs);
  });
  $effect(() => {
    if (!full) return;
    const prev = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => { document.body.style.overflow = prev; };
  });

  // ---- typing while in full screen ----
  let typing = $state(false);
  let field = $state<HTMLInputElement>();
  let prevText = '';
  function toggleTyping() {
    typing = !typing;
    if (typing) queueMicrotask(() => field?.focus());
  }
  function oninput() {
    const cur = field!.value;
    let i = 0;
    while (i < prevText.length && i < cur.length && prevText[i] === cur[i]) i++;
    for (let n = 0; n < prevText.length - i; n++) send({ type: 'key', keys: 'backspace' });
    const added = cur.slice(i);
    if (added) send({ type: 'type_text', text: added });
    prevText = cur;
    if (cur.length > 300) { field!.value = ''; prevText = ''; }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') { e.preventDefault(); send({ type: 'key', keys: 'enter' }); field!.value = ''; prevText = ''; }
    else if (e.key === 'Backspace' && field!.value === '') { e.preventDefault(); send({ type: 'key', keys: 'backspace' }); }
  }

  // ---- zoom and pan: the picture is scaled by `scale` and moved by (tx, ty) pixels ----
  let scale = $state(1), tx = $state(0), ty = $state(0);
  function clampPan() {
    const r = box.getBoundingClientRect();
    tx = Math.min(0, Math.max(r.width - r.width * scale, tx));
    ty = Math.min(0, Math.max(r.height - r.height * scale, ty));
  }
  function resetZoom() { scale = 1; tx = ty = 0; }

  // ---- the PC's pointer, drawn over the picture ----
  // Its real size on the PC, but never smaller than MIN_PTR px on the phone.
  const MIN_PTR = 26;
  let ptr = $derived(app.screen.pointer);
  let ptrK = $derived(ptr && mon && boxW ? Math.max(boxW / mon.width, MIN_PTR / (scale * ptr.h)) : 1);

  // ---- gestures ----
  // One finger: tap = click there, hold and lift = right-click there, hold then drag = click-and-drag,
  // drag = the pointer follows the finger (or, when zoomed in, the picture pans).
  // Two fingers: pinch = zoom, move together = scroll the PC under the fingers.
  const pointers = new Map<number, { x: number; y: number; sx: number; sy: number }>();
  let startT = 0, moved = false, multi = false;
  let two: { mode: 'undecided' | 'pinch' | 'scroll'; dist: number; mx: number; my: number; scale: number; tx: number; ty: number; acc: number; accX: number } | null = null;
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  /** The finger was held still long enough: lifting right-clicks, moving drags. */
  let held = false;
  let dragging = $state(false);
  /** One-finger move mode for this touch, decided when it starts moving. */
  let oneMode: 'none' | 'point' | 'drag' | 'pan' = 'none';
  // Pointer moves are sent at most once per animation frame.
  let pendingMove: { x: number; y: number } | null = null;
  let moveRaf = 0;
  function queueMove(cx: number, cy: number) {
    pendingMove = { x: cx, y: cy };
    if (!moveRaf) moveRaf = requestAnimationFrame(() => {
      moveRaf = 0;
      if (pendingMove) { moveTo(pendingMove.x, pendingMove.y); pendingMove = null; }
    });
  }
  function flushMove() {
    cancelAnimationFrame(moveRaf); moveRaf = 0;
    if (pendingMove) { moveTo(pendingMove.x, pendingMove.y); pendingMove = null; }
  }
  const SLOP = 10, SCROLL_STEP = 22;
  const natural = () => localStorage.getItem('pocketdeck.natural') !== '0';

  /** Fractions (0..1) of the PC screen under a point on the phone. */
  function toScreen(cx: number, cy: number) {
    const r = box.getBoundingClientRect();
    return { x: (cx - r.left - tx) / (r.width * scale), y: (cy - r.top - ty) / (r.height * scale) };
  }
  function moveTo(cx: number, cy: number) {
    const p = toScreen(cx, cy);
    if (p.x < 0 || p.x > 1 || p.y < 0 || p.y > 1) return false;
    send({ type: 'mouse_move_to', x: p.x, y: p.y });
    return true;
  }
  function clickAt(cx: number, cy: number, button: 'left' | 'right') {
    if (moveTo(cx, cy)) send({ type: 'mouse_click', button });
  }
  function twoState() {
    const [a, b] = [...pointers.values()];
    const r = box.getBoundingClientRect();
    return { dist: Math.hypot(a.x - b.x, a.y - b.y) || 1, mx: (a.x + b.x) / 2 - r.left, my: (a.y + b.y) / 2 - r.top };
  }

  function down(e: PointerEvent) {
    try { box.setPointerCapture(e.pointerId); } catch { /* not a live pointer */ }
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY, sx: e.clientX, sy: e.clientY });
    clearTimeout(holdTimer);
    if (pointers.size === 1) {
      startT = performance.now(); moved = false; multi = false; held = false; oneMode = 'none';
      holdTimer = setTimeout(() => {
        if (pointers.size === 1 && !moved) { held = true; haptic(25); }
      }, 450);
    } else if (pointers.size === 2) {
      multi = true;
      two = { mode: 'undecided', ...twoState(), scale, tx, ty, acc: 0, accX: 0 };
    }
  }

  function move(e: PointerEvent) {
    const p = pointers.get(e.pointerId);
    if (!p) return;
    const dx = e.clientX - p.x, dy = e.clientY - p.y;
    p.x = e.clientX; p.y = e.clientY;
    if (!moved && Math.hypot(p.x - p.sx, p.y - p.sy) > SLOP) { moved = true; clearTimeout(holdTimer); }
    if (pointers.size === 2 && two) {
      const now = twoState();
      if (two.mode === 'undecided') {
        if (Math.abs(now.dist - two.dist) > 24) two.mode = 'pinch';
        else if (Math.hypot(now.mx - two.mx, now.my - two.my) > 14) {
          two.mode = 'scroll';
          const r = box.getBoundingClientRect();
          moveTo(r.left + now.mx, r.top + now.my);
        }
      }
      if (two.mode === 'pinch') {
        // Keep the point under the fingers' midpoint fixed while zooming.
        const s = Math.min(6, Math.max(1, two.scale * now.dist / two.dist));
        const cx = (two.mx - two.tx) / two.scale, cy = (two.my - two.ty) / two.scale;
        scale = s; tx = now.mx - cx * s; ty = now.my - cy * s;
        clampPan();
      } else if (two.mode === 'scroll') {
        two.acc += dy / 2; two.accX += dx / 2; // each finger adds half
        const sy = Math.trunc(two.acc / SCROLL_STEP), sx = Math.trunc(two.accX / SCROLL_STEP);
        if (sy || sx) {
          const dir = natural() ? -1 : 1;
          send({ type: 'scroll', dx: sx * dir, dy: sy * dir });
          two.acc -= sy * SCROLL_STEP; two.accX -= sx * SCROLL_STEP;
        }
      }
    } else if (pointers.size === 1 && moved && !multi) {
      if (oneMode === 'none') {
        if (held) {
          // Press where the finger was held, then drag from there.
          oneMode = 'drag'; dragging = true; haptic(15);
          if (moveTo(p.sx, p.sy)) send({ type: 'mouse_down', button: 'left' });
        } else oneMode = scale > 1 ? 'pan' : 'point';
      }
      if (oneMode === 'pan') { tx += dx; ty += dy; clampPan(); }
      else queueMove(p.x, p.y);
    }
  }

  function up(e: PointerEvent) {
    if (!pointers.delete(e.pointerId)) return;
    if (pointers.size === 1) two = null;
    if (pointers.size > 0) return;
    clearTimeout(holdTimer);
    two = null;
    if (oneMode === 'drag') {
      flushMove();
      send({ type: 'mouse_up', button: 'left' });
      dragging = false;
    } else if (oneMode === 'point') flushMove();
    else if (!moved && !multi && held) clickAt(e.clientX, e.clientY, 'right');
    else if (!moved && !multi && performance.now() - startT < 350) { haptic(); clickAt(e.clientX, e.clientY, 'left'); }
    oneMode = 'none';
    if (scale < 1.05) resetZoom();
  }

  const stop = (e: Event) => e.stopPropagation();
</script>

<div class="wrap" class:full bind:this={wrap} style:--ratio={ratio}>
  <div
    class="screen" class:dragging bind:this={box} bind:clientWidth={boxW} role="application"
    aria-label="PC screen: tap to click there, drag to move the pointer, hold to right-click, hold then drag to drag, pinch to zoom, two fingers to scroll"
    onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} oncontextmenu={(e) => e.preventDefault()}
  >
    <div class="view" style:transform={`translate(${tx}px, ${ty}px) scale(${scale})`}>
      <canvas bind:this={canvas} class:shown={hasFrame}></canvas>
      {#if app.screen.cursor && hasFrame}
        {#if ptr}
          <img
            class="ptr" src={ptr.url} alt=""
            style:left={`${app.screen.cursor[0] * 100}%`} style:top={`${app.screen.cursor[1] * 100}%`}
            style:width={`${ptr.w * ptrK}px`} style:height={`${ptr.h * ptrK}px`}
            style:margin={`${-ptr.hotY * ptrK}px 0 0 ${-ptr.hotX * ptrK}px`}
          />
        {:else}
          <svg
            class="ptr" viewBox="0 0 12 19" style:left={`${app.screen.cursor[0] * 100}%`} style:top={`${app.screen.cursor[1] * 100}%`}
            style:width={`${12 * 1.2 / scale}px`} style:height={`${19 * 1.2 / scale}px`}
          ><path d="M.5.5v15.6l3.9-3.7 2.5 5.8 2.6-1.1-2.5-5.7h5.4z" fill="#000" stroke="#fff" stroke-width="1" stroke-linejoin="round" /></svg>
        {/if}
      {/if}
    </div>

    {#if app.screen.error}
      <div class="msg">
        <p>{app.screen.error}</p>
        <button class="small" onpointerdown={stop} onclick={start}><RotateCw size={16} /> Try again</button>
      </div>
    {:else if !hasFrame}
      <div class="msg"><p class="faint">Connecting to the screen…</p></div>
    {/if}

    {#if !full}
      <div class="corner">
        {#if scale > 1}<button aria-label="Zoom out" onpointerdown={stop} onclick={resetZoom}><Minimize2 size={16} /></button>{/if}
        <button aria-label="Full screen" onpointerdown={stop} onclick={enterFull}><Maximize size={16} /></button>
      </div>
    {/if}
  </div>

  {#if full}
    <div class="tools">
      <button aria-label="Exit full screen" onclick={exitFull}><Shrink size={18} /></button>
      <button aria-label="Keyboard" class:on={typing} onclick={toggleTyping}><Keyboard size={18} /></button>
      {#if scale > 1}<button aria-label="Zoom out" onclick={resetZoom}><Minimize2 size={18} /></button>{/if}
    </div>
    {#if typing}
      <div class="typebar">
        <input
          bind:this={field} {oninput} {onkeydown} placeholder="Type to send keystrokes"
          autocomplete="off" autocapitalize="off" spellcheck="false" enterkeyhint="send"
        />
      </div>
    {/if}
  {/if}
</div>

<style>
  /* Edge to edge in the page: the picture is small enough on a phone already. */
  .wrap { margin: 0 -16px; }
  .screen {
    position: relative; width: 100%; aspect-ratio: var(--ratio); overflow: hidden; background: #000;
    border-block: 1px solid var(--line); touch-action: none; user-select: none; -webkit-user-select: none;
  }
  .screen.dragging { box-shadow: inset 0 0 0 2px var(--accent); }
  .wrap.full {
    position: fixed; inset: 0; z-index: 100; margin: 0; background: #000;
    display: flex; align-items: center; justify-content: center;
  }
  .full .screen { width: min(100vw, calc(100dvh * var(--ratio))); border: 0; }
  .view { position: absolute; inset: 0; transform-origin: 0 0; }
  canvas { width: 100%; height: 100%; display: block; opacity: 0; transition: opacity .2s; }
  canvas.shown { opacity: 1; }
  .ptr { position: absolute; pointer-events: none; max-width: none; filter: drop-shadow(0 0 1px rgba(255, 255, 255, .8)); }
  .msg {
    position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center;
    gap: 10px; padding: 16px; text-align: center; font-size: 13px; color: var(--text-2);
  }
  .msg button { display: inline-flex; align-items: center; gap: 6px; padding: 8px 12px; }
  .corner { position: absolute; right: 8px; top: 8px; display: flex; gap: 6px; }
  .corner button, .tools button {
    width: 34px; height: 34px; padding: 0; border-radius: 50%;
    background: rgba(0, 0, 0, .55); color: #fff; border: 1px solid rgba(255, 255, 255, .15);
  }
  /* In full screen the tools sit in the black bars beside the picture where there are any. */
  .tools {
    position: fixed; z-index: 2; display: flex; gap: 10px;
    right: calc(10px + env(safe-area-inset-right)); top: 50%; transform: translateY(-50%); flex-direction: column;
  }
  @media (orientation: portrait) {
    .tools { top: auto; transform: none; right: 50%; translate: 50% 0; bottom: calc(16px + env(safe-area-inset-bottom)); flex-direction: row; }
  }
  .tools button { width: 40px; height: 40px; opacity: .75; }
  .tools button.on { background: var(--accent); color: var(--accent-ink); opacity: 1; }
  .typebar {
    position: fixed; z-index: 2; left: 50%; translate: -50% 0; top: calc(8px + env(safe-area-inset-top));
    width: min(420px, calc(100vw - 120px));
  }
  .typebar input { background: rgba(20, 20, 22, .92); border-color: rgba(255, 255, 255, .15); padding: 10px 14px; }
</style>
