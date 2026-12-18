<script lang="ts">
  import type { Snippet } from 'svelte';
  import { throttle } from '../lib/store.svelte';

  // A wide pill fader. Drag anywhere sideways; it moves relative to where you started,
  // so touching it never makes the value jump.
  let { value, max = 100, onchange, label, icon, muted = false, ontapicon }: {
    value: number; max?: number; onchange: (v: number) => void; label: string;
    icon?: Snippet; muted?: boolean; ontapicon?: () => void;
  } = $props();

  let el: HTMLDivElement;
  let dragging = $state(false);
  let local = $state(0);
  let shown = $derived(dragging ? local : value);
  let startX = 0, startVal = 0, moved = false;
  const emit = throttle((v: number) => onchange(v), 50);

  function down(e: PointerEvent) {
    el.setPointerCapture(e.pointerId);
    startX = e.clientX; startVal = value; local = value; moved = false; dragging = true;
  }
  function move(e: PointerEvent) {
    if (!dragging) return;
    const dx = e.clientX - startX;
    if (Math.abs(dx) > 3) moved = true;
    const v = Math.round(Math.min(max, Math.max(0, startVal + (dx / el.clientWidth) * max)));
    if (v !== local) { local = v; emit(v); }
  }
  function up() {
    if (!dragging) return;
    if (moved) onchange(local);
    setTimeout(() => (dragging = false), 350);
  }
  function key(e: KeyboardEvent) {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 5 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -5 : 0;
    if (step) { e.preventDefault(); onchange(Math.min(max, Math.max(0, value + step))); }
  }
</script>

<div class="fader" class:muted class:active={dragging}>
  <div
    bind:this={el} class="track" role="slider" tabindex="0" aria-label={label}
    aria-valuemin={0} aria-valuemax={max} aria-valuenow={Math.round(shown)}
    onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onkeydown={key}
  >
    <div class="fill" class:boosted={shown > 100} style="width:{(shown / max) * 100}%"></div>
    {#if max > 100}<div class="tick" style="left:{(100 / max) * 100}%"></div>{/if}
    <span class="label truncate">{label}</span>
    <span class="value num">{Math.round(shown)}</span>
  </div>
  {#if icon}
    <button class="ico" onclick={ontapicon} aria-label="{label} mute">{@render icon()}</button>
  {/if}
</div>

<style>
  .fader { display: flex; align-items: center; gap: 8px; }
  .track {
    position: relative; flex: 1; height: 56px; border-radius: 18px; background: var(--surface-2);
    overflow: hidden; touch-action: pan-y; cursor: ew-resize; outline: none;
    transition: transform .2s var(--ease);
  }
  .active .track { transform: scale(1.015); }
  .fill { position: absolute; inset: 0 auto 0 0; background: var(--text); transition: width .12s linear; }
  .active .fill { transition: none; }
  .muted .fill { background: var(--text-3); }
  .fill.boosted { background: var(--accent); }
  .tick { position: absolute; top: 14px; bottom: 14px; width: 2px; border-radius: 1px; background: var(--text-3); mix-blend-mode: difference; }
  .label, .value { position: absolute; top: 50%; transform: translateY(-50%); font-weight: 600; font-size: 14px; mix-blend-mode: difference; color: #fff; pointer-events: none; }
  .label { left: 18px; max-width: 65%; }
  .value { right: 18px; }
  .ico { width: 56px; height: 56px; border-radius: 18px; padding: 0; background: var(--surface-2); color: var(--text); }
  .muted .ico { background: rgba(255, 92, 92, .14); color: var(--danger); }
</style>
