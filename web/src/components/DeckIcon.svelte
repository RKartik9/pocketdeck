<script lang="ts">
  import { deckIcons } from '../lib/icons';
  let { name, size = 26 }: { name: string; size?: number } = $props();
  let Icon = $derived(deckIcons[name]);
</script>

{#if Icon}
  <Icon {size} strokeWidth={1.75} />
{:else}
  <span style="font-size:{size}px;line-height:1">{name || '•'}</span>
{/if}
