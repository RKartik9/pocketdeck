<script lang="ts">
  import { app, connect, takeOver, authInfo } from './lib/store.svelte';
  import LayoutGrid from '@lucide/svelte/icons/layout-grid';
  import Music from '@lucide/svelte/icons/disc-3';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import MousePointer2 from '@lucide/svelte/icons/mouse-pointer-2';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import Deck from './routes/Deck.svelte';
  import Media from './routes/Media.svelte';
  import Mixer from './routes/Mixer.svelte';
  import Trackpad from './routes/Trackpad.svelte';
  import System from './routes/System.svelte';
  import Login from './routes/Login.svelte';
  import PasswordSetup from './components/PasswordSetup.svelte';

  const tabs = [
    { id: 'deck', label: 'Deck', icon: LayoutGrid, view: Deck },
    { id: 'media', label: 'Media', icon: Music, view: Media },
    { id: 'mixer', label: 'Mixer', icon: SlidersHorizontal, view: Mixer },
    { id: 'pad', label: 'Trackpad', icon: MousePointer2, view: Trackpad },
    { id: 'system', label: 'System', icon: Monitor, view: System },
  ] as const;

  type TabId = (typeof tabs)[number]['id'];
  const valid = (t: string | null): t is TabId => tabs.some((x) => x.id === t);
  const fromHash = location.hash.slice(1);
  const saved = localStorage.getItem('pocketdeck.tab');
  let tab = $state<TabId>(valid(fromHash) ? fromHash : valid(saved) ? saved : 'deck');
  $effect(() => {
    localStorage.setItem('pocketdeck.tab', tab);
    history.replaceState(null, '', `${location.pathname}${location.search}#${tab}`);
  });
  let current = $derived(tabs.find((t) => t.id === tab) ?? tabs[0]);

  // Offer to set a password once, the first time this phone is connected to a PC without one.
  let askPassword = $state(false);
  // Dev-only: ?noprompt skips the prompt (used for screenshots).
  let asked = import.meta.env.DEV && new URLSearchParams(location.search).has('noprompt');
  $effect(() => {
    if (app.status === 'online' && !asked) {
      asked = true;
      if (localStorage.getItem('pocketdeck.pwPrompt') !== 'done') {
        authInfo().then((i) => { if (!i.password) askPassword = true; });
      }
    }
  });
  function closePrompt() { askPassword = false; localStorage.setItem('pocketdeck.pwPrompt', 'done'); }

  connect();
</script>

{#if app.status === 'unauthorized'}
  <Login />
{:else if app.status === 'kicked'}
  <div class="takeover">
    <div class="badge"><Smartphone size={28} strokeWidth={1.5} /></div>
    <h1>In use on another device</h1>
    <p class="dim">Only one phone can control {app.hostname || 'this PC'} at a time. Another device connected, so this one stepped aside.</p>
    <button class="accent" onclick={takeOver}>Use here</button>
  </div>
{:else}
  <header>
    <h1>{current.label}</h1>
    <div class="pill" class:online={app.status === 'online'} class:off={app.status === 'offline'}>
      <i></i>
      <span class="truncate">{app.status === 'online' ? app.hostname || 'Connected' : app.status === 'connecting' ? 'Connecting' : 'Reconnecting'}</span>
    </div>
  </header>

  <main>
    {#key current.id}<div class="page"><current.view /></div>{/key}
  </main>

  {#if app.error}<div class="toast" role="alert">{app.error}</div>{/if}

  <nav>
    {#each tabs as t (t.id)}
      <button class:active={tab === t.id} onclick={() => (tab = t.id)} aria-label={t.label}>
        <t.icon size={22} strokeWidth={tab === t.id ? 2.1 : 1.7} />
        <span>{t.label}</span>
      </button>
    {/each}
  </nav>

  {#if askPassword}<PasswordSetup first onclose={closePrompt} />{/if}
{/if}

<style>
  header {
    position: sticky; top: 0; z-index: 10; display: flex; align-items: flex-end; justify-content: space-between; gap: 12px;
    padding: calc(14px + env(safe-area-inset-top)) 20px 12px;
    background: linear-gradient(var(--bg) 70%, transparent);
  }
  h1 { margin: 0; font-size: 30px; font-weight: 700; letter-spacing: -.03em; line-height: 1.1; }
  .pill {
    display: flex; align-items: center; gap: 7px; max-width: 50%; padding: 7px 12px; margin-bottom: 2px;
    border-radius: 999px; background: var(--surface); border: 1px solid var(--line); font-size: 12.5px; color: var(--text-2);
  }
  .pill i { width: 7px; height: 7px; border-radius: 50%; background: var(--warn); flex-shrink: 0; }
  .pill.online i { background: var(--ok); box-shadow: 0 0 0 3px rgba(74, 222, 128, .15); }
  .pill.off i { background: var(--danger); }
  main { padding: 2px 16px calc(88px + env(safe-area-inset-bottom)); max-width: 640px; margin: 0 auto; }
  .page { animation: in .25s var(--ease); }
  @keyframes in { from { opacity: 0; transform: translateY(6px); } }
  nav {
    position: fixed; z-index: 20; left: 0; right: 0; bottom: 0;
    display: grid; grid-template-columns: repeat(5, 1fr);
    padding: 6px max(8px, calc((100% - 624px) / 2)) calc(6px + env(safe-area-inset-bottom));
    background: var(--bg); border-top: 1px solid var(--line);
  }
  nav button { flex-direction: column; gap: 3px; padding: 8px 0 6px; background: transparent; color: var(--text-3); border-radius: 18px; }
  nav button span { font-size: 10.5px; font-weight: 500; }
  nav button.active { color: var(--text); background: rgba(255, 255, 255, .07); }
  .toast {
    position: fixed; left: 16px; right: 16px; bottom: calc(80px + env(safe-area-inset-bottom)); z-index: 60; max-width: 520px; margin: 0 auto;
    background: #2a1414; border: 1px solid rgba(255, 92, 92, .35); color: #ffc9c9; padding: 12px 16px; border-radius: var(--r-md); font-size: 14px;
    animation: in .2s var(--ease);
  }
  .takeover { min-height: 100dvh; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; padding: 32px; max-width: 420px; margin: 0 auto; }
  .takeover h1 { font-size: 24px; margin: 20px 0 10px; }
  .takeover p { margin: 0 0 28px; }
  .takeover button { width: 100%; }
  .badge { width: 64px; height: 64px; border-radius: 20px; background: var(--surface-2); display: grid; place-items: center; color: var(--text-2); }
</style>
