<script lang="ts">
  import Sheet from './Sheet.svelte';
  import { setPassword } from '../lib/store.svelte';

  let { first = false, change = false, onclose, ondone }: { first?: boolean; change?: boolean; onclose: () => void; ondone?: () => void } = $props();
  let pw1 = $state(''), pw2 = $state(''), error = $state(''), busy = $state(false);

  async function save(e: Event) {
    e.preventDefault();
    if (pw1.length < 6) { error = 'Use at least 6 characters.'; return; }
    if (pw1 !== pw2) { error = "The passwords don't match."; return; }
    busy = true;
    error = (await setPassword(pw1)) ?? '';
    busy = false;
    if (!error) { ondone?.(); onclose(); }
  }
</script>

<Sheet title={change ? 'Change password' : 'Set a password'} {onclose}>
  {#if first}
    <p class="dim lead">Anyone on your network who opens this address will need it. Phones you pair with the QR code skip it.</p>
  {/if}
  <form onsubmit={save}>
    <label for="pw1">New password</label>
    <input id="pw1" type="password" bind:value={pw1} autocomplete="new-password" />
    <label for="pw2">Repeat password</label>
    <input id="pw2" type="password" bind:value={pw2} autocomplete="new-password" />
    <p class="faint small note">Other phones will be signed out. This one stays connected.</p>
    {#if error}<p class="err small">{error}</p>{/if}
    <div class="actions">
      <button type="button" onclick={onclose}>{first ? 'Not now' : 'Cancel'}</button>
      <button class="accent" type="submit" disabled={busy}>{busy ? 'Saving…' : 'Save password'}</button>
    </div>
  </form>
</Sheet>

<style>
  .lead { margin: 2px 0 0; font-size: 14px; }
  .note { margin: 14px 0 0; }
  .err { color: var(--danger); margin: 8px 0 0; }
  .actions { display: grid; grid-template-columns: 1fr 1.4fr; gap: 10px; margin-top: 20px; }
</style>
