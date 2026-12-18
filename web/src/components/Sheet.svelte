<script lang="ts">
  import type { Snippet } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();
</script>

<div class="scrim" onclick={onclose} role="presentation">
  <div class="sheet" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-label={title} tabindex="-1" onkeydown={(e) => e.key === 'Escape' && onclose()}>
    <div class="grab"></div>
    <header>
      <h2>{title}</h2>
      <button class="close" onclick={onclose} aria-label="Close"><X size={18} /></button>
    </header>
    {@render children()}
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; background: rgba(0, 0, 0, .55); backdrop-filter: blur(4px); display: flex; align-items: flex-end; justify-content: center; z-index: 50; animation: fade .2s; }
  .sheet {
    background: var(--surface); width: 100%; max-width: 560px; max-height: 92dvh; overflow: auto;
    border-radius: 28px 28px 0 0; border: 1px solid var(--line); border-bottom: 0;
    padding: 8px 20px calc(20px + env(safe-area-inset-bottom)); animation: up .32s var(--ease);
  }
  .grab { width: 36px; height: 5px; border-radius: 3px; background: var(--surface-3); margin: 0 auto 10px; }
  header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 6px; }
  h2 { margin: 0; font-size: 20px; font-weight: 700; letter-spacing: -.02em; }
  .close { width: 32px; height: 32px; padding: 0; border-radius: 50%; color: var(--text-2); }
  @keyframes up { from { transform: translateY(40%); opacity: 0; } }
  @keyframes fade { from { opacity: 0; } }
</style>
