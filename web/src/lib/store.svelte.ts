import type { AudioState, Brightness, DeckButton, MediaState, ScreenMonitor, ServerMsg, Stats } from './types';

const TOKEN_KEY = 'pocketdeck.token';

// This app used to be called deckctl: keep the phone signed in and its settings.
for (const k of Object.keys(localStorage)) {
  if (k.startsWith('deckctl.')) {
    const nk = 'pocketdeck.' + k.slice('deckctl.'.length);
    if (localStorage.getItem(nk) === null) localStorage.setItem(nk, localStorage.getItem(k)!);
    localStorage.removeItem(k);
  }
}

export const app = $state({
  token: localStorage.getItem(TOKEN_KEY) ?? '',
  status: 'connecting' as 'connecting' | 'online' | 'offline' | 'unauthorized' | 'kicked',
  /** Goes up each time a new WebSocket opens: per-connection state (the screen stream) restarts on it. */
  conn: 0,
  hostname: '',
  audio: null as AudioState | null,
  media: { players: [], active: null } as MediaState,
  mediaAt: 0, // performance.now() when media state arrived (for progress interpolation)
  stats: null as Stats | null,
  brightness: null as Brightness | null,
  buttons: [] as DeckButton[],
  error: '',
  /** The PC lets this phone see its screen (`pocketdeck screen on`). */
  screenAllowed: false,
  screen: {
    monitors: [] as ScreenMonitor[], monitor: 0, cursor: null as [number, number] | null, error: '',
    /** The PC's pointer image, or null to draw a plain arrow. */
    pointer: null as PointerImage | null,
  },
});

export interface PointerImage { w: number; h: number; hotX: number; hotY: number; url: string }

/** Pointer image message: width, height, hotspot x, y (u16 LE) then RGBA pixels. */
function readPointer(buf: ArrayBuffer): PointerImage | null {
  const v = new DataView(buf, 1);
  const w = v.getUint16(0, true), h = v.getUint16(2, true);
  if (!w || !h || buf.byteLength < 9 + w * h * 4) return null;
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  c.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(buf, 9, w * h * 4), w, h), 0, 0);
  return { w, h, hotX: v.getUint16(4, true), hotY: v.getUint16(6, true), url: c.toDataURL() };
}

// Screen frames arrive as binary JPEG messages. The view that shows them registers here and must
// call screenAck() once a frame is on screen; the PC sends the next frame only after that.
let frameHandler: ((jpeg: Blob) => void) | null = null;
export function onScreenFrame(fn: (jpeg: Blob) => void) {
  frameHandler = fn;
  return () => { if (frameHandler === fn) frameHandler = null; };
}
export function screenAck() { send({ type: 'screen_ack' }); }

// Pick up ?t=TOKEN from the pairing QR code, then hide it from the address bar.
{
  const url = new URL(location.href);
  const t = url.searchParams.get('t');
  if (t) {
    app.token = t;
    localStorage.setItem(TOKEN_KEY, t);
    url.searchParams.delete('t');
    history.replaceState(null, '', url.pathname + url.search + url.hash);
  }
}

let ws: WebSocket | null = null;
/** Set while connect() is checking the token, so overlapping calls don't open two sockets. */
let connecting = false;
let retry = 0;
let retryTimer: ReturnType<typeof setTimeout> | undefined;
let errorTimer: ReturnType<typeof setTimeout> | undefined;

export function showError(message: string) {
  app.error = message;
  clearTimeout(errorTimer);
  errorTimer = setTimeout(() => (app.error = ''), 4000);
}

function onMessage(this: WebSocket, ev: MessageEvent) {
  // A socket that has been replaced (e.g. one told it was 'kicked' by its successor) has no say.
  if (this !== ws) return;
  if (ev.data instanceof ArrayBuffer) {
    const tag = new Uint8Array(ev.data, 0, 1)[0];
    if (tag === 1) { app.screen.pointer = readPointer(ev.data); return; }
    if (frameHandler) frameHandler(new Blob([new Uint8Array(ev.data, 1)], { type: 'image/jpeg' }));
    else screenAck();
    return;
  }
  let m: ServerMsg;
  try { m = JSON.parse(ev.data); } catch { return; }
  switch (m.type) {
    case 'hello': app.hostname = m.hostname; app.screenAllowed = !!m.screen; break;
    case 'audio': { const { type: _, ...rest } = m; app.audio = rest; break; }
    case 'media': { const { type: _, ...rest } = m; app.media = rest; app.mediaAt = performance.now(); break; }
    case 'stats': { const { type: _, ...rest } = m; app.stats = rest; break; }
    case 'brightness': app.brightness = m.brightness; break;
    case 'buttons': app.buttons = m.buttons; break;
    case 'error': showError(m.message); break;
    case 'kicked': app.status = 'kicked'; break;
    case 'screen_info': app.screen.monitors = m.monitors; app.screen.monitor = m.monitor; app.screen.error = ''; break;
    case 'screen_cursor': app.screen.cursor = m.cursor; break;
    case 'screen_error': app.screen.error = m.message; break;
  }
}

export async function connect() {
  clearTimeout(retryTimer);
  if (!app.token) { app.status = 'unauthorized'; return; }
  // On a slow link (Tailscale, mobile data) the token check below takes long enough for a second
  // call to arrive meanwhile: two sockets would then open and the PC would kick one of them.
  if (connecting) return;
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
    // Already connected (e.g. "Use here" pressed while a socket is open): just show it.
    if (ws.readyState === WebSocket.OPEN && app.status !== 'online') { app.status = 'online'; app.conn++; }
    return;
  }
  app.status = 'connecting';
  connecting = true;
  // Check the token over HTTP first: a failed WebSocket upgrade can't tell us why it failed.
  try {
    const r = await fetch('/api/ping', { headers: { Authorization: `Bearer ${app.token}` }, cache: 'no-store' });
    if (r.status === 401) { app.status = 'unauthorized'; return; }
    if (!r.ok) throw new Error(String(r.status));
  } catch {
    scheduleRetry();
    return;
  } finally {
    connecting = false;
  }
  if (!app.token || (ws && ws.readyState <= WebSocket.OPEN)) return;
  const proto = location.protocol === 'https:' ? 'wss' : 'ws';
  const sock = new WebSocket(`${proto}://${location.host}/ws?t=${encodeURIComponent(app.token)}`);
  ws = sock;
  sock.binaryType = 'arraybuffer';
  sock.onopen = () => {
    if (ws !== sock) return;
    retry = 0;
    app.status = 'online';
    app.conn++;
  };
  sock.onmessage = onMessage;
  sock.onclose = () => {
    if (ws !== sock) return;
    ws = null;
    // Don't fight another phone for control: wait for the user to take it back.
    if (app.status !== 'unauthorized' && app.status !== 'kicked') { app.status = 'offline'; scheduleRetry(); }
  };
}

function scheduleRetry() {
  app.status = 'offline';
  clearTimeout(retryTimer);
  const delay = Math.min(8000, 500 * 2 ** retry++);
  retryTimer = setTimeout(connect, delay);
}

export function send(msg: Record<string, unknown> & { type: string }) {
  if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
}

/** Take control back after another phone connected. */
export function takeOver() {
  retry = 0;
  app.status = 'connecting';
  connect();
}

export function setToken(t: string) {
  // Accept a full pairing URL as well as a bare token.
  try { const u = new URL(t); t = u.searchParams.get('t') ?? t; } catch { /* bare token */ }
  app.token = t.trim();
  localStorage.setItem(TOKEN_KEY, app.token);
  ws?.close(); ws = null;
  connect();
}

export function logout() {
  localStorage.removeItem(TOKEN_KEY);
  app.token = '';
  ws?.close(); ws = null;
  app.status = 'unauthorized';
}

export async function authInfo(): Promise<{ password: boolean }> {
  try { const r = await fetch('/api/auth-info', { cache: 'no-store' }); if (r.ok) return await r.json(); } catch { /* offline */ }
  return { password: false };
}

/** Returns null on success, otherwise an error message. */
export async function loginWithPassword(password: string): Promise<string | null> {
  let r: Response;
  try {
    r = await fetch('/api/login', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ password }) });
  } catch { return "Can't reach the PC."; }
  const body = await r.json().catch(() => ({}));
  if (r.ok && body.token) { setToken(body.token); return null; }
  if (r.status === 429) return `Too many wrong attempts. Try again in ${body.retry_after ?? 30} seconds.`;
  if (r.status === 403) return 'Password login is turned off on this PC.';
  return 'Wrong password.';
}

/** Set (or with null, remove) the password. Logs out every other device. Returns an error or null. */
export async function setPassword(password: string | null): Promise<string | null> {
  const r = await fetch('/api/password', {
    method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${app.token}` },
    body: JSON.stringify({ password }),
  });
  const body = await r.json().catch(() => ({}));
  if (!r.ok || !body.token) return body.error ?? 'Could not change the password.';
  setToken(body.token);
  return null;
}

export async function rotateToken(): Promise<string | null> {
  const r = await fetch('/api/rotate-token', { method: 'POST', headers: { Authorization: `Bearer ${app.token}` } });
  if (!r.ok) return null;
  const { token } = await r.json();
  setToken(token);
  return token;
}

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible' && (app.status === 'offline' || app.status === 'connecting')) {
    retry = 0;
    connect();
  }
});

/** Call fn at most every `ms`, always delivering the last value. */
export function throttle<T extends unknown[]>(fn: (...a: T) => void, ms: number) {
  let last = 0; let timer: ReturnType<typeof setTimeout> | undefined; let pending: T | null = null;
  return (...args: T) => {
    const now = Date.now();
    pending = args;
    if (now - last >= ms) {
      last = now; pending = null; fn(...args);
    } else if (!timer) {
      timer = setTimeout(() => { timer = undefined; last = Date.now(); if (pending) { fn(...pending); pending = null; } }, ms - (now - last));
    }
  };
}

export function haptic(ms = 8) {
  navigator.vibrate?.(ms);
}

export function artSrc(url: string) {
  if (!url) return '';
  return url.startsWith('/api/') ? `${url}&t=${encodeURIComponent(app.token)}` : url;
}
