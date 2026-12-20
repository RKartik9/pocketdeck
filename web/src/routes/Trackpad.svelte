<script lang="ts">
  import { app, send, haptic } from '../lib/store.svelte';
  import Screen from '../components/Screen.svelte';
  import MonitorIcon from '@lucide/svelte/icons/monitor';
  import Settings2 from '@lucide/svelte/icons/settings-2';
  import Keyboard from '@lucide/svelte/icons/keyboard';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Delete from '@lucide/svelte/icons/delete';
  import CornerDownLeft from '@lucide/svelte/icons/corner-down-left';

  // ---- settings ----
  let sensitivity = $state(Number(localStorage.getItem('pocketdeck.sens') ?? 1.6));
  let naturalScroll = $state(localStorage.getItem('pocketdeck.natural') !== '0');
  let showSettings = $state(false);
  let showScreen = $state(localStorage.getItem('pocketdeck.screen') === '1');
  type Quality = 'low' | 'medium' | 'high';
  const savedQ = localStorage.getItem('pocketdeck.screenQuality');
  let screenQuality = $state<Quality>(savedQ === 'low' || savedQ === 'high' ? savedQ : 'medium');
  const savedMon = localStorage.getItem('pocketdeck.monitor');
  let screenMonitor = $state<number | null>(savedMon === null ? null : Number(savedMon));
  $effect(() => { localStorage.setItem('pocketdeck.screen', showScreen ? '1' : '0'); });
  $effect(() => { localStorage.setItem('pocketdeck.screenQuality', screenQuality); });
  $effect(() => {
    if (screenMonitor === null) localStorage.removeItem('pocketdeck.monitor');
    else localStorage.setItem('pocketdeck.monitor', String(screenMonitor));
  });
  $effect(() => { localStorage.setItem('pocketdeck.sens', String(sensitivity)); });
  $effect(() => { localStorage.setItem('pocketdeck.natural', naturalScroll ? '1' : '0'); });

  // ---- trackpad gestures ----
  type P = { x: number; y: number; sx: number; sy: number };
  const pointers = new Map<number, P>();
  let startTime = 0;
  let maxPointers = 0;
  let moved = false;
  let dragging = $state(false);
  let longTimer: ReturnType<typeof setTimeout> | undefined;
  let accX = 0, accY = 0, scrollAcc = 0, scrollAccX = 0;
  let raf = 0;
  const TAP_MS = 260, TAP_SLOP = 8, SCROLL_STEP = 22;

  function flush() {
    raf = 0;
    const dx = Math.trunc(accX), dy = Math.trunc(accY);
    if (dx || dy) { send({ type: 'mouse_move', dx, dy }); accX -= dx; accY -= dy; }
    const sy = Math.trunc(scrollAcc / SCROLL_STEP), sx = Math.trunc(scrollAccX / SCROLL_STEP);
    if (sy || sx) {
      const dir = naturalScroll ? -1 : 1;
      send({ type: 'scroll', dx: sx * dir, dy: sy * dir });
      scrollAcc -= sy * SCROLL_STEP; scrollAccX -= sx * SCROLL_STEP;
    }
  }
  function schedule() { if (!raf) raf = requestAnimationFrame(flush); }

  function down(e: PointerEvent) {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY, sx: e.clientX, sy: e.clientY });
    if (pointers.size === 1) {
      startTime = performance.now(); maxPointers = 1; moved = false; scrollAcc = scrollAccX = 0;
      clearTimeout(longTimer);
      longTimer = setTimeout(() => {
        if (pointers.size === 1 && !moved) { dragging = true; haptic(25); send({ type: 'mouse_down', button: 'left' }); }
      }, 450);
    } else {
      maxPointers = Math.max(maxPointers, pointers.size);
      clearTimeout(longTimer);
    }
  }

  function move(e: PointerEvent) {
    const p = pointers.get(e.pointerId);
    if (!p) return;
    const dx = e.clientX - p.x, dy = e.clientY - p.y;
    p.x = e.clientX; p.y = e.clientY;
    if (!moved && Math.hypot(p.x - p.sx, p.y - p.sy) > TAP_SLOP) { moved = true; if (!dragging) clearTimeout(longTimer); }
    if (pointers.size === 1) {
      // Pointer acceleration: fast flicks travel further.
      const speed = Math.hypot(dx, dy);
      const gain = sensitivity * (1 + Math.min(speed, 30) / 15);
      accX += dx * gain; accY += dy * gain;
    } else {
      // Two fingers: each pointer contributes half, so the sum is the average.
      scrollAcc += dy / pointers.size;
      scrollAccX += dx / pointers.size;
    }
    schedule();
  }

  function up(e: PointerEvent) {
    if (!pointers.delete(e.pointerId)) return;
    if (pointers.size > 0) return;
    clearTimeout(longTimer);
    const quick = performance.now() - startTime < TAP_MS;
    if (dragging) {
      dragging = false;
      send({ type: 'mouse_up', button: 'left' });
    } else if (!moved && quick) {
      const button = maxPointers >= 3 ? 'middle' : maxPointers === 2 ? 'right' : 'left';
      haptic();
      send({ type: 'mouse_click', button });
    }
  }

  function click(button: string) { haptic(); send({ type: 'mouse_click', button }); }

  // ---- keyboard ----
  const mods = $state({ ctrl: false, alt: false, shift: false, super: false });
  let field: HTMLInputElement;
  let prev = '';

  function activeMods() { return (Object.keys(mods) as (keyof typeof mods)[]).filter((m) => mods[m]); }
  function clearMods() { mods.ctrl = mods.alt = mods.shift = mods.super = false; }

  function key(k: string) {
    haptic();
    const combo = [...activeMods(), k].join('+');
    send({ type: 'key', keys: combo });
    clearMods();
  }

  // Diff the field against its last value so autocorrect, swipe typing and IME composition all work.
  function oninput() {
    const cur = field.value;
    let i = 0;
    while (i < prev.length && i < cur.length && prev[i] === cur[i]) i++;
    const removed = prev.length - i;
    const added = cur.slice(i);
    for (let n = 0; n < removed; n++) send({ type: 'key', keys: 'backspace' });
    if (added) {
      const m = activeMods();
      if (m.length && added.length === 1) { send({ type: 'key', keys: [...m, added].join('+') }); clearMods(); }
      else send({ type: 'type_text', text: added });
    }
    prev = cur;
    if (cur.length > 300) { field.value = ''; prev = ''; }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') { e.preventDefault(); key('enter'); field.value = ''; prev = ''; }
    else if (e.key === 'Backspace' && field.value === '') { e.preventDefault(); key('backspace'); }
    else if (e.key === 'Tab') { e.preventDefault(); key('tab'); }
  }

  const specials: [string, string][] = [['Esc', 'esc'], ['Tab', 'tab'], ['Home', 'home'], ['End', 'end'], ['PgUp', 'pageup'], ['PgDn', 'pagedown']];
  const shortcuts: [string, string][] = [
    ['Copy', 'ctrl+c'], ['Paste', 'ctrl+v'], ['Undo', 'ctrl+z'], ['Select all', 'ctrl+a'],
    ['Alt+Tab', 'alt+tab'], ['Close tab', 'ctrl+w'], ['New tab', 'ctrl+t'], ['Fullscreen', 'f11'],
  ];
  let showF = $state(false);
</script>

{#if showScreen}
  {#if app.screenAllowed}
    <Screen quality={screenQuality} monitor={screenMonitor} />
  {:else}
    <div class="panel off">
      <p>Screen view is turned off on {app.hostname || 'this PC'}. To turn it on, run this on the PC:</p>
      <code>pocketdeck screen on</code>
      <p class="faint small">Anyone who can control this PC from a phone will then also see its screen.</p>
    </div>
  {/if}
{/if}

<!-- With the screen showing, the picture itself is the trackpad. -->
{#if !(showScreen && app.screenAllowed)}
  <div
    class="pad" class:dragging role="application" aria-label="Trackpad"
    onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}
    oncontextmenu={(e) => e.preventDefault()}
  >
    <span class="hint">{dragging ? 'Dragging — lift to drop' : 'Tap to click · two fingers to scroll or right‑click · hold to drag'}</span>
  </div>
{/if}

<div class="clicks">
  <button onclick={() => click('left')}>Left</button>
  <button onclick={() => click('middle')}>Middle</button>
  <button onclick={() => click('right')}>Right</button>
  <button class="gear" class:on={showScreen} onclick={() => (showScreen = !showScreen)} aria-label="Show the PC screen" aria-pressed={showScreen}><MonitorIcon size={20} /></button>
  <button class="gear" class:on={showSettings} onclick={() => (showSettings = !showSettings)} aria-label="Trackpad settings"><Settings2 size={20} /></button>
</div>

{#if showSettings}
  <div class="panel settings">
    <div class="row"><span class="grow">Pointer speed</span><span class="num dim">{sensitivity.toFixed(1)}×</span></div>
    <input class="range" type="range" min="0.4" max="4" step="0.1" bind:value={sensitivity} aria-label="Pointer speed" />
    <button class="opt" onclick={() => (naturalScroll = !naturalScroll)}>
      <span class="grow">Natural scrolling</span><span class="switch" class:on={naturalScroll}><i></i></span>
    </button>
    {#if app.screenAllowed}
      <div class="row opt-row"><span class="grow">Screen quality</span></div>
      <div class="seg">
        {#each [['low', 'Fast'], ['medium', 'Balanced'], ['high', 'Sharp']] as [q, lbl]}
          <button class:on={screenQuality === q} onclick={() => (screenQuality = q as Quality)}>{lbl}</button>
        {/each}
      </div>
      {#if app.screen.monitors.length > 1}
        <div class="row opt-row"><span class="grow">Monitor</span></div>
        <div class="seg">
          {#each app.screen.monitors as m, i}
            <button class:on={(screenMonitor ?? app.screen.monitors.findIndex((x) => x.primary)) === i} onclick={() => (screenMonitor = i)}>{m.name}</button>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
{/if}

<div class="section">Keyboard</div>
<div class="panel kb">
  <div class="typebox">
    <Keyboard size={18} color="var(--text-3)" />
    <input
      bind:this={field} {oninput} {onkeydown} placeholder="Type to send keystrokes"
      autocomplete="off" autocapitalize="off" spellcheck="false" enterkeyhint="send"
    />
  </div>

  <div class="mods">
    {#each ['ctrl', 'alt', 'shift', 'super'] as m}
      <button class:on={mods[m as keyof typeof mods]} onclick={() => (mods[m as keyof typeof mods] = !mods[m as keyof typeof mods])}>{m === 'super' ? 'Super' : m[0].toUpperCase() + m.slice(1)}</button>
    {/each}
  </div>

  <div class="nav">
    <div class="keys6">
      {#each specials as [lbl, k]}<button onclick={() => key(k)}>{lbl}</button>{/each}
      <button onclick={() => key('backspace')} aria-label="Backspace"><Delete size={18} /></button>
      <button onclick={() => key('enter')} aria-label="Enter"><CornerDownLeft size={18} /></button>
    </div>
    <div class="arrows">
      <span></span><button onclick={() => key('up')} aria-label="Up"><ArrowUp size={18} /></button><span></span>
      <button onclick={() => key('left')} aria-label="Left"><ArrowLeft size={18} /></button>
      <button onclick={() => key('down')} aria-label="Down"><ArrowDown size={18} /></button>
      <button onclick={() => key('right')} aria-label="Right"><ArrowRight size={18} /></button>
    </div>
  </div>

  <button class="plain small fk" onclick={() => (showF = !showF)}>{showF ? 'Hide' : 'Show'} function keys</button>
  {#if showF}
    <div class="fkeys">
      {#each Array.from({ length: 12 }, (_, i) => `f${i + 1}`) as k}<button onclick={() => key(k)}>{k.toUpperCase()}</button>{/each}
    </div>
  {/if}
</div>

<div class="section">Shortcuts</div>
<div class="shortcuts">
  {#each shortcuts as [lbl, k]}<button onclick={() => { haptic(); send({ type: 'key', keys: k }); }}>{lbl}</button>{/each}
</div>

<style>
  .pad {
    height: 48dvh; min-height: 230px; border-radius: 28px; touch-action: none; background: var(--surface);
    border: 1px solid var(--line); display: flex; align-items: flex-end; justify-content: center; padding: 16px; text-align: center;
    background-image: radial-gradient(rgba(255, 255, 255, .05) 1px, transparent 1px); background-size: 18px 18px;
    transition: border-color .2s, box-shadow .2s;
  }
  .off { font-size: 14px; color: var(--text-2); }
  .off code { display: block; margin: 10px 0; padding: 10px 12px; border-radius: var(--r-sm); background: var(--surface-2); color: var(--text); font-size: 13px; user-select: all; }
  .opt-row { padding-top: 12px; margin-top: 8px; border-top: 1px solid var(--line); }
  .seg { display: flex; gap: 6px; margin-top: 8px; }
  .seg button { flex: 1; padding: 8px 4px; font-size: 13px; color: var(--text-2); border-radius: 12px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .seg button.on { background: var(--text); color: var(--bg); }
  .pad.dragging { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }
  .hint { font-size: 12px; color: var(--text-3); pointer-events: none; max-width: 240px; }
  .clicks { display: grid; grid-template-columns: 1fr 1fr 1fr 52px 52px; gap: 8px; margin-top: 8px; }
  .clicks button { height: 52px; border-radius: 18px; font-size: 14px; color: var(--text-2); }
  .gear.on { background: var(--text); color: var(--bg); }
  .settings { margin-top: 10px; }
  .range { width: 100%; margin: 12px 0 6px; accent-color: var(--accent); }
  .opt { width: 100%; padding: 12px 0 0; background: transparent; justify-content: flex-start; border-top: 1px solid var(--line); border-radius: 0; margin-top: 8px; }
  .switch { width: 44px; height: 26px; border-radius: 13px; background: var(--surface-3); position: relative; transition: background .2s; }
  .switch i { position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%; background: #fff; transition: transform .2s var(--ease); }
  .switch.on { background: var(--ok); }
  .switch.on i { transform: translateX(18px); }
  .kb { padding: 12px; }
  .typebox { display: flex; align-items: center; gap: 10px; padding: 0 14px; border-radius: var(--r-md); background: var(--surface-2); }
  .typebox input { background: transparent !important; border: 0 !important; padding: 14px 0; }
  .mods { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; margin-top: 10px; }
  .mods button.on { background: var(--accent); color: var(--accent-ink); }
  .nav { display: grid; grid-template-columns: 1fr 132px; gap: 10px; margin-top: 10px; }
  .keys6 { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
  .arrows { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
  .kb button { padding: 0; height: 42px; font-size: 13px; color: var(--text-2); border-radius: 12px; }
  .fk { display: block; margin: 8px auto 0; height: auto !important; padding: 6px 10px !important; }
  .fkeys { display: grid; grid-template-columns: repeat(6, 1fr); gap: 6px; margin-top: 6px; }
  .shortcuts { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
  .shortcuts button { padding: 12px 2px; font-size: 12.5px; color: var(--text-2); background: var(--surface); border: 1px solid var(--line); }
</style>
