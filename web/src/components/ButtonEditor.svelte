<script lang="ts">
  import { untrack } from 'svelte';
  import Sheet from './Sheet.svelte';
  import DeckIcon from './DeckIcon.svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Trash2 from '@lucide/svelte/icons/trash';
  import { deckIcons, deckColors } from '../lib/icons';
  import type { Action, DeckButton } from '../lib/types';

  let { button, isNew, onsave, ondelete, onclose, onmove }: {
    button: DeckButton; isNew: boolean;
    onsave: (b: DeckButton) => void; ondelete: () => void; onclose: () => void; onmove: (dir: -1 | 1) => void;
  } = $props();

  let b = $state(untrack(() => structuredClone($state.snapshot(button)) as DeckButton));
  let kind = $state(b.action.kind);
  let field = $state(
    b.action.kind === 'shell' ? b.action.cmd : b.action.kind === 'open' ? b.action.target : b.action.kind === 'hotkey' ? b.action.keys : b.action.name,
  );
  let customIcon = $state(deckIcons[b.icon] ? '' : b.icon);

  const builtins: [string, string][] = [
    ['media_play_pause', 'Play / pause'], ['media_next', 'Next track'], ['media_previous', 'Previous track'],
    ['volume_up', 'Volume up'], ['volume_down', 'Volume down'], ['volume_mute', 'Mute speakers'],
    ['mic_mute', 'Mute microphone'], ['lock', 'Lock screen'],
  ];
  const kinds: [Action['kind'], string][] = [['builtin', 'Built-in'], ['hotkey', 'Shortcut'], ['open', 'Open'], ['shell', 'Command']];

  function setKind(k: Action['kind']) { kind = k; field = k === 'builtin' ? builtins[0][0] : ''; }
  function save() {
    const action: Action =
      kind === 'shell' ? { kind, cmd: field.trim() } :
      kind === 'open' ? { kind, target: field.trim() } :
      kind === 'hotkey' ? { kind, keys: field.trim() } : { kind: 'builtin', name: field };
    onsave({ ...b, label: b.label.trim(), action });
  }
</script>

<Sheet title={isNew ? 'New key' : 'Edit key'} {onclose}>
  <div class="preview" style="--c:{b.color}">
    <span class="glyph"><DeckIcon name={b.icon} /></span>
    <input class="name" bind:value={b.label} maxlength="24" placeholder="Name" aria-label="Name" />
  </div>

  <label for="icons">Icon</label>
  <div class="icons" id="icons">
    {#each Object.keys(deckIcons) as name}
      <button class="ic" class:sel={b.icon === name} onclick={() => { b.icon = name; customIcon = ''; }} aria-label={name}><DeckIcon {name} size={20} /></button>
    {/each}
  </div>
  <input class="emoji" bind:value={customIcon} oninput={() => customIcon && (b.icon = customIcon)} maxlength="8" placeholder="…or type an emoji" />

  <label for="colors">Colour</label>
  <div class="colors" id="colors">
    {#each deckColors as c}
      <button class="sw" class:sel={b.color === c} style="--c:{c}" onclick={() => (b.color = c)} aria-label="Colour {c}"></button>
    {/each}
  </div>

  <label for="kind">When pressed</label>
  <div class="seg" id="kind">
    {#each kinds as [k, name]}<button class:on={kind === k} onclick={() => setKind(k)}>{name}</button>{/each}
  </div>

  <div class="field">
    {#if kind === 'builtin'}
      <select bind:value={field}>{#each builtins as [v, name]}<option value={v}>{name}</option>{/each}</select>
    {:else if kind === 'hotkey'}
      <input bind:value={field} placeholder="ctrl+alt+t" autocapitalize="off" autocomplete="off" spellcheck="false" />
      <p class="hint">Join keys with <b>+</b>: ctrl, alt, shift, super, enter, esc, tab, space, arrows, f1–f12, print, or any letter.</p>
    {:else if kind === 'open'}
      <input bind:value={field} placeholder="https://… or ~/Documents" autocapitalize="off" autocomplete="off" spellcheck="false" />
      <p class="hint">A website, file or folder, opened with its default app.</p>
    {:else}
      <textarea bind:value={field} rows="3" placeholder="code ~/project" autocapitalize="off" autocomplete="off" spellcheck="false"></textarea>
      <p class="hint">Runs as you on the PC, through <b>sh -c</b>.</p>
    {/if}
  </div>

  <div class="foot">
    {#if !isNew}
      <button class="icon" onclick={() => onmove(-1)} aria-label="Move earlier"><ChevronLeft size={20} /></button>
      <button class="icon" onclick={() => onmove(1)} aria-label="Move later"><ChevronRight size={20} /></button>
      <button class="icon danger" onclick={ondelete} aria-label="Delete key"><Trash2 size={18} /></button>
    {/if}
    <span class="grow"></span>
    <button class="accent save" onclick={save} disabled={!b.label.trim() || !field.trim()}>Save</button>
  </div>
</Sheet>

<style>
  .preview { display: flex; align-items: center; gap: 12px; padding: 12px; margin-top: 6px; border-radius: var(--r-lg); background: var(--surface-2); }
  .glyph { width: 52px; height: 52px; border-radius: 16px; display: grid; place-items: center; color: var(--c); background: color-mix(in srgb, var(--c) 16%, transparent); flex-shrink: 0; }
  .name { background: transparent !important; border: 0 !important; font-size: 18px; font-weight: 600; padding: 6px 0; }
  .icons { display: grid; grid-template-columns: repeat(auto-fill, minmax(42px, 1fr)); gap: 6px; max-height: 148px; overflow-y: auto; padding: 2px; }
  .ic { height: 42px; padding: 0; border-radius: 12px; color: var(--text-2); background: var(--surface-2); }
  .ic.sel { background: var(--text); color: var(--bg); }
  .emoji { margin-top: 8px; }
  .colors { display: flex; flex-wrap: wrap; gap: 10px; }
  .sw { width: 32px; height: 32px; padding: 0; border-radius: 50%; background: var(--c); box-shadow: 0 0 0 0 var(--surface), 0 0 0 0 var(--c); transition: box-shadow .15s; }
  .sw.sel { box-shadow: 0 0 0 3px var(--surface), 0 0 0 5px var(--c); }
  .seg { display: grid; grid-template-columns: repeat(4, 1fr); padding: 4px; gap: 4px; border-radius: var(--r-md); background: var(--surface-2); }
  .seg button { padding: 9px 2px; font-size: 13px; border-radius: 10px; background: transparent; color: var(--text-2); }
  .seg button.on { background: var(--surface-3); color: var(--text); }
  .field { margin-top: 10px; }
  .hint { font-size: 12.5px; color: var(--text-3); margin: 8px 2px 0; }
  .hint b { color: var(--text-2); font-weight: 600; }
  .foot { display: flex; align-items: center; gap: 8px; margin-top: 22px; }
  .save { min-width: 120px; }
</style>
