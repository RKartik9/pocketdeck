<script lang="ts">
  import { app, setToken, authInfo, loginWithPassword } from '../lib/store.svelte';
  import QrCode from '@lucide/svelte/icons/qr-code';

  let hasPassword = $state<boolean | null>(null);
  let password = $state('');
  let pairing = $state('');
  let showPairing = $state(false);
  let error = $state('');
  let busy = $state(false);

  authInfo().then((i) => { hasPassword = i.password; showPairing = !i.password; });

  async function login(e: Event) {
    e.preventDefault();
    if (!password || busy) return;
    busy = true; error = '';
    error = (await loginWithPassword(password)) ?? '';
    busy = false;
    if (error) password = '';
  }
</script>

<div class="login">
  <img src="/icon-192.png" alt="" width="56" height="56" />
  <h1>Pocketdeck</h1>
  <p class="dim sub">{hasPassword ? 'Enter the password for this PC' : 'Pair this phone with your PC'}</p>
  {#if app.token}<p class="err small">You were signed out because the password or access was changed.</p>{/if}

  {#if hasPassword}
    <form onsubmit={login}>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={password} placeholder="Password" autocomplete="current-password" autofocus aria-label="Password" />
      <button class="accent" type="submit" disabled={busy || !password}>{busy ? 'Checking…' : 'Continue'}</button>
      {#if error}<p class="err small">{error}</p>{/if}
    </form>
    {#if !showPairing}<button class="plain small alt" onclick={() => (showPairing = true)}>Use a pairing link instead</button>{/if}
  {/if}

  {#if showPairing && hasPassword !== null}
    <div class="pair">
      <div class="qr"><QrCode size={22} /></div>
      <p class="dim small">On the PC, run <code>pocketdeck pair</code> and scan the code with your camera, or paste the link:</p>
      <form onsubmit={(e) => { e.preventDefault(); if (pairing.trim()) setToken(pairing); }}>
        <input bind:value={pairing} placeholder="Pairing link" autocapitalize="off" autocomplete="off" spellcheck="false" aria-label="Pairing link" />
        <button type="submit" disabled={!pairing.trim()}>Connect</button>
      </form>
    </div>
  {/if}
</div>

<style>
  .login { max-width: 380px; margin: 0 auto; padding: max(14vh, 60px) 24px 32px; }
  img { border-radius: 14px; }
  h1 { margin: 22px 0 4px; font-size: 30px; font-weight: 700; letter-spacing: -.03em; }
  .sub { margin: 0 0 26px; }
  form { display: grid; gap: 10px; }
  .err { color: var(--danger); margin: 4px 0 12px; }
  .alt { margin-top: 18px; padding-left: 0; }
  .pair { margin-top: 28px; padding-top: 24px; border-top: 1px solid var(--line); }
  .login > .pair:first-of-type:not(:nth-child(2)) { margin-top: 0; }
  .qr { width: 44px; height: 44px; border-radius: 12px; background: var(--surface-2); display: grid; place-items: center; color: var(--text-2); }
  .pair p { margin: 14px 0; }
  code { background: var(--surface-2); padding: 2px 6px; border-radius: 6px; font-size: 12.5px; color: var(--text); }
</style>
