<script lang="ts">
  import { app, send } from '../lib/store.svelte';
  import Fader from '../components/Fader.svelte';
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import Mic from '@lucide/svelte/icons/mic';
  import MicOff from '@lucide/svelte/icons/mic-off';
  import Check from '@lucide/svelte/icons/check';
</script>

{#if app.audio}
  {@const audio = app.audio}
  <div class="section">Master</div>
  <Fader value={audio.volume} label="Output" muted={audio.muted} onchange={(v) => send({ type: 'volume_set', value: v })}
    ontapicon={() => send({ type: 'volume_mute', mute: null })}>
    {#snippet icon()}{#if audio.muted}<VolumeX size={22} />{:else}<Volume2 size={22} />{/if}{/snippet}
  </Fader>

  <button class="mic" class:off={audio.mic_muted} onclick={() => send({ type: 'mic_mute' })}>
    {#if audio.mic_muted}<MicOff size={20} />{:else}<Mic size={20} />{/if}
    <span class="grow">{audio.mic_muted ? 'Microphone muted' : 'Microphone on'}</span>
    <span class="switch" class:on={!audio.mic_muted}><i></i></span>
  </button>

  <div class="section">Apps</div>
  {#if audio.apps.length}
    <div class="stack">
      {#each audio.apps as a (a.index)}
        <Fader value={a.volume} max={audio.app_max ?? 150} label={a.name || 'Unknown app'} muted={a.muted}
          onchange={(v) => send({ type: 'app_volume_set', index: a.index, value: v })}
          ontapicon={() => send({ type: 'app_mute', index: a.index, mute: !a.muted })}>
          {#snippet icon()}{#if a.muted}<VolumeX size={20} />{:else}<Volume2 size={20} />{/if}{/snippet}
        </Fader>
      {/each}
    </div>
  {:else}
    <div class="panel empty">No apps are playing sound</div>
  {/if}

  {#if audio.sinks.length > 1}
    <div class="section">Output device</div>
    <div class="panel list">
      {#each audio.sinks as s (s.name)}
        <button class="opt" onclick={() => send({ type: 'sink_set', name: s.name })}>
          <span class="grow truncate">{s.description || s.name}</span>
          {#if s.name === audio.default_sink}<Check size={18} color="var(--accent)" />{/if}
        </button>
      {/each}
    </div>
  {/if}
{:else}
  <div class="empty">Waiting for audio…</div>
{/if}

<style>
  .mic { width: 100%; margin-top: 10px; justify-content: flex-start; gap: 12px; padding: 0 16px; height: 56px; border-radius: 18px; background: var(--surface-2); text-align: left; }
  .mic.off { color: var(--danger); }
  .switch { width: 44px; height: 26px; border-radius: 13px; background: var(--surface-3); position: relative; transition: background .2s; }
  .switch i { position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%; background: #fff; transition: transform .2s var(--ease); }
  .switch.on { background: var(--ok); }
  .switch.on i { transform: translateX(18px); }
  .list { padding: 6px; }
  .opt { width: 100%; justify-content: flex-start; background: transparent; padding: 14px 12px; border-radius: 12px; text-align: left; }
  .opt + .opt { border-top: 1px solid var(--line); border-radius: 0; }
</style>
