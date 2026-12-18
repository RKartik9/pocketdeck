<script lang="ts">
  import { app, send, haptic } from '../lib/store.svelte';
  import ButtonEditor from '../components/ButtonEditor.svelte';
  import DeckIcon from '../components/DeckIcon.svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import type { DeckButton } from '../lib/types';

  let editing = $state<{ button: DeckButton; isNew: boolean } | null>(null);
  let editMode = $state(false);
  let pressTimer: ReturnType<typeof setTimeout> | undefined;
  let longPressed = false;
  let fired = $state<string | null>(null);

  function down(b: DeckButton) {
    longPressed = false;
    clearTimeout(pressTimer);
    pressTimer = setTimeout(() => { longPressed = true; haptic(20); editing = { button: b, isNew: false }; }, 550);
  }
  function cancel() { clearTimeout(pressTimer); }
  function up(b: DeckButton) {
    clearTimeout(pressTimer);
    if (longPressed) return;
    if (editMode) { editing = { button: b, isNew: false }; return; }
    haptic();
    send({ type: 'run_button', id: b.id });
    fired = b.id;
    setTimeout(() => { if (fired === b.id) fired = null; }, 260);
  }

  const list = () => $state.snapshot(app.buttons) as DeckButton[];
  const save = (l: DeckButton[]) => send({ type: 'save_buttons', buttons: l });

  function onsave(nb: DeckButton) {
    const l = list();
    const i = l.findIndex((x) => x.id === nb.id);
    if (i >= 0) l[i] = nb; else l.push(nb);
    save(l); editing = null;
  }
  function ondelete() {
    if (!editing) return;
    const id = editing.button.id;
    save(list().filter((x) => x.id !== id)); editing = null;
  }
  function onmove(dir: -1 | 1) {
    if (!editing) return;
    const l = list();
    const i = l.findIndex((x) => x.id === editing!.button.id), j = i + dir;
    if (i < 0 || j < 0 || j >= l.length) return;
    [l[i], l[j]] = [l[j], l[i]];
    save(l);
  }
  function add() {
    editing = { isNew: true, button: { id: Math.random().toString(36).slice(2, 10), label: '', icon: 'star', color: '#d6ff4a', action: { kind: 'builtin', name: 'media_play_pause' } } };
  }
  function reset() { if (confirm('Replace all buttons with the starter set?')) send({ type: 'reset_buttons' }); }
</script>

<div class="bar">
  <span class="faint small">{editMode ? 'Tap a key to edit it' : 'Hold a key to edit'}</span>
  <button class="toggle" class:on={editMode} onclick={() => (editMode = !editMode)}>{editMode ? 'Done' : 'Edit'}</button>
</div>

<div class="grid">
  {#each app.buttons as b (b.id)}
    <button
      class="key" class:fired={fired === b.id} class:editing={editMode} style="--c:{b.color}"
      onpointerdown={() => down(b)} onpointerup={() => up(b)} onpointerleave={cancel} onpointercancel={cancel}
      oncontextmenu={(e) => e.preventDefault()}
    >
      <span class="glyph"><DeckIcon name={b.icon} /></span>
      <span class="lb">{b.label}</span>
    </button>
  {/each}
  <button class="key add" onclick={add} aria-label="Add key"><Plus size={24} strokeWidth={1.75} /></button>
</div>

{#if editMode}
  <button class="plain reset small" onclick={reset}>Reset to starter keys</button>
{/if}

{#if editing}
  {#key editing.button.id}
    <ButtonEditor button={editing.button} isNew={editing.isNew} {onsave} {ondelete} {onmove} onclose={() => (editing = null)} />
  {/key}
{/if}

<style>
  .bar { display: flex; justify-content: space-between; align-items: center; margin: 4px 4px 14px; }
  .toggle { padding: 7px 16px; border-radius: 999px; font-size: 13.5px; }
  .toggle.on { background: var(--text); color: var(--bg); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 10px; }
  .key {
    position: relative; aspect-ratio: 1; flex-direction: column; justify-content: space-between; align-items: flex-start;
    padding: 14px; border-radius: var(--r-lg); background: var(--surface); border: 1px solid var(--line);
    color: var(--text); touch-action: manipulation; overflow: hidden;
    transition: transform .14s var(--ease), background .25s, border-color .25s;
  }
  .glyph {
    width: 44px; height: 44px; border-radius: 14px; display: grid; place-items: center;
    color: var(--c); background: color-mix(in srgb, var(--c) 14%, transparent);
  }
  .lb { font-size: 13px; font-weight: 600; letter-spacing: -.01em; text-align: left; line-height: 1.2; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .key:active { transform: scale(.94); }
  .key.fired { background: color-mix(in srgb, var(--c) 22%, var(--surface)); border-color: color-mix(in srgb, var(--c) 60%, transparent); }
  .key.fired .glyph { background: var(--c); color: var(--bg); }
  .key.editing { border-style: dashed; border-color: rgba(255, 255, 255, .18); }
  .add { align-items: center; justify-content: center; background: transparent; border: 1.5px dashed rgba(255, 255, 255, .12); color: var(--text-3); }
  .reset { display: block; margin: 18px auto 0; }
</style>
