<script lang="ts">
  import { app, send, haptic, logout, rotateToken, authInfo, setPassword } from '../lib/store.svelte';
  import Fader from '../components/Fader.svelte';
  import Sheet from '../components/Sheet.svelte';
  import PasswordSetup from '../components/PasswordSetup.svelte';
  import Lock from '@lucide/svelte/icons/lock';
  import Moon from '@lucide/svelte/icons/moon';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Power from '@lucide/svelte/icons/power';
  import Sun from '@lucide/svelte/icons/sun';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import LogOut from '@lucide/svelte/icons/log-out';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';

  let confirmAction = $state<{ action: string; label: string } | null>(null);
  let hasPassword = $state<boolean | null>(null);
  authInfo().then((i) => (hasPassword = i.password));
  let pwSheet = $state(false);

  const gb = (b: number) => (b / 1024 ** 3).toFixed(1);
  const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0);
  function uptime(s: number) {
    const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
    return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
  }
  function power(action: string, label: string) {
    haptic();
    if (action === 'lock') { send({ type: 'power', action }); return; }
    confirmAction = { action, label };
  }
  async function removePassword() {
    if (!confirm('Turn off password login? Only phones paired with the QR code will be able to connect, and other phones will be signed out.')) return;
    const err = await setPassword(null);
    if (err) alert(err); else hasPassword = false;
  }
  async function rotate() {
    if (!confirm('Sign out every other device? They will need the password or a new QR code (pocketdeck pair).')) return;
    if (!(await rotateToken())) alert('Could not do that.');
  }
</script>

{#if app.stats}
  {@const s = app.stats}
  <div class="section">{s.hostname} · up {uptime(s.uptime)}</div>
  <div class="panel stats">
    {#each [
      { name: 'CPU', v: s.cpu, detail: `${s.cpu_cores} cores` + (s.load.some((l) => l > 0) ? ` · load ${s.load[0].toFixed(2)}` : '') },
      { name: 'Memory', v: pct(s.mem_used, s.mem_total), detail: `${gb(s.mem_used)} of ${gb(s.mem_total)} GB` },
      { name: 'Disk', v: pct(s.disk_used, s.disk_total), detail: `${gb(s.disk_total - s.disk_used)} GB free` },
      ...(s.battery !== null ? [{ name: 'Battery', v: s.battery, detail: s.charging ? 'Charging' : 'On battery' }] : []),
    ] as m (m.name)}
      <div class="stat">
        <div class="row"><span class="grow">{m.name}</span><span class="num big">{Math.round(m.v)}<small>%</small></span></div>
        <div class="meter" class:hot={m.v > 85}><i style="width:{Math.min(100, m.v)}%"></i></div>
        <div class="faint small">{m.detail}</div>
      </div>
    {/each}
  </div>
{:else}
  <div class="panel empty">Loading stats…</div>
{/if}

<div class="section">Display</div>
{#if app.brightness}
  <Fader value={app.brightness.value} label="Brightness" onchange={(v) => send({ type: 'brightness_set', value: Math.max(app.brightness?.method === 'xrandr' ? 20 : 1, v) })}>
    {#snippet icon()}<Sun size={22} />{/snippet}
  </Fader>
  {#if app.brightness.method === 'xrandr'}<p class="faint small note">Software dimming. Install ddcutil to control the monitor itself.</p>{/if}
{:else}
  <div class="panel empty">Brightness control isn't available</div>
{/if}

<div class="section">Power</div>
<div class="power">
  <button onclick={() => power('lock', 'Lock')}><Lock size={22} /><span>Lock</span></button>
  <button onclick={() => power('suspend', 'Sleep')}><Moon size={22} /><span>Sleep</span></button>
  <button onclick={() => power('reboot', 'Restart')}><RotateCcw size={22} /><span>Restart</span></button>
  <button class="off" onclick={() => power('poweroff', 'Shut down')}><Power size={22} /><span>Shut down</span></button>
</div>

<div class="section">Security</div>
<div class="panel list">
  <button class="item" onclick={() => (pwSheet = true)}>
    <KeyRound size={20} />
    <span class="grow">
      <span class="t">{hasPassword ? 'Change password' : 'Set a password'}</span>
      <span class="d">{hasPassword === null ? '' : hasPassword ? 'Required when opening this address' : 'Off: only QR‑paired phones can connect'}</span>
    </span>
    <ChevronRight size={18} color="var(--text-3)" />
  </button>
  {#if hasPassword}
    <button class="item" onclick={removePassword}><KeyRound size={20} /><span class="grow t">Turn off password</span></button>
  {/if}
  <button class="item" onclick={rotate}><RefreshCw size={20} /><span class="grow t">Sign out other devices</span></button>
  <button class="item red" onclick={() => confirm('Forget this PC on this phone?') && logout()}><LogOut size={20} /><span class="grow t">Forget this PC</span></button>
</div>

{#if pwSheet}
  <PasswordSetup change={!!hasPassword} onclose={() => (pwSheet = false)} ondone={() => (hasPassword = true)} />
{/if}

{#if confirmAction}
  <Sheet title="{confirmAction.label}?" onclose={() => (confirmAction = null)}>
    <p class="dim confirm">
      {confirmAction.label} {app.hostname || 'the PC'} now? Unsaved work may be lost{confirmAction.action !== 'suspend' ? ', and this phone disconnects until it is back' : ''}.
    </p>
    <div class="actions">
      <button onclick={() => (confirmAction = null)}>Cancel</button>
      <button class="danger solid" onclick={() => { send({ type: 'power', action: confirmAction!.action }); confirmAction = null; }}>{confirmAction.label}</button>
    </div>
  </Sheet>
{/if}

<style>
  .stats { display: grid; gap: 18px; }
  .big { font-size: 22px; font-weight: 700; letter-spacing: -.02em; }
  .big small { font-size: 13px; color: var(--text-3); margin-left: 1px; }
  .meter { height: 6px; border-radius: 3px; background: var(--surface-3); overflow: hidden; margin: 8px 0 6px; }
  .meter i { display: block; height: 100%; background: var(--text); border-radius: 3px; transition: width .6s var(--ease); }
  .meter.hot i { background: var(--warn); }
  .note { margin: 8px 4px 0; }
  .power { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; }
  .power button { flex-direction: column; gap: 8px; padding: 18px 4px 14px; border-radius: var(--r-lg); background: var(--surface); border: 1px solid var(--line); }
  .power span { font-size: 12px; color: var(--text-2); }
  .power .off { color: var(--danger); }
  .list { padding: 4px 0; }
  .item { width: 100%; justify-content: flex-start; gap: 14px; background: transparent; padding: 14px 16px; border-radius: 0; text-align: left; color: var(--text-2); }
  .item + .item { border-top: 1px solid var(--line); }
  .item .t { display: block; color: var(--text); }
  .item .d { display: block; font-size: 12.5px; color: var(--text-3); font-weight: 400; margin-top: 1px; }
  .item.red, .item.red .t { color: var(--danger); }
  .confirm { margin: 4px 0 0; }
  .actions { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: 20px; }
  .solid { background: var(--danger) !important; color: #fff !important; }
</style>
