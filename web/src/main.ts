import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';

mount(App, { target: document.getElementById('app')! });

// The offline cache only exists on HTTPS addresses (such as the Tailscale one; browsers don't allow
// it on plain http). There, a phone would otherwise keep running an old build of the app after the
// PC is updated: reload once a new build takes over, and look for one whenever the app comes back
// to the front, since an app on the home screen can stay open for days.
if ('serviceWorker' in navigator && import.meta.env.PROD) {
  const hadController = !!navigator.serviceWorker.controller;
  let reloading = false;
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    // The first install also takes control of the page; nothing is stale then.
    if (!hadController || reloading) return;
    reloading = true;
    location.reload();
  });
  navigator.serviceWorker.register('/sw.js', { scope: '/' }).then((reg) => {
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && navigator.onLine) reg.update().catch(() => {});
    });
  }).catch(() => { /* no offline cache: the app still works */ });
}
