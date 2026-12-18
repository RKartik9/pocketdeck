# Pocketdeck

Control a Linux PC from your phone's browser: media, volume, a programmable button grid, a trackpad and keyboard, and power controls.

The PC runs a single Rust binary. The phone opens a web page served by that binary, which you can add to the home screen. There is no app to install on the phone.

## What it does

- **Deck:** a grid of buttons you set up from the phone. A button can run a shell command, open a URL, file or folder, send a key combo such as `ctrl+alt+t`, or run a built-in action (play/pause, next, volume, mic mute, lock).
- **Media:** title, artist, cover art and position for whatever is playing, with play/pause, skip and seek. Works with any player that supports MPRIS: Spotify, VLC, mpv, and browser tabs in Firefox, Chrome or Brave.
- **Mixer:** master volume and mute, volume for each app (up to 150%), mic mute, and output device switching.
- **Trackpad:** relative pointer with acceleration. Tap to click, two-finger tap to right-click, two-finger drag to scroll, hold to drag. There's also a text field that types on the PC as you type, plus modifier keys, arrows, F-keys and common shortcuts.
- **System:** CPU, memory, disk and battery. Brightness, plus lock, sleep, restart and shut down.

Only one phone controls the PC at a time. When a second phone connects, the first one is told it was disconnected and doesn't reconnect by itself.

## Requirements

**PC**

- Linux with an **X11** session. On Ubuntu that means choosing "Ubuntu on Xorg" at the login screen. Mouse and keyboard input don't work under Wayland. Everything else does.
- PulseAudio, or PipeWire with `pipewire-pulse`. The `pactl` command must exist; it comes from `pulseaudio-utils` on Debian and Ubuntu.
- systemd. It's used for power actions (through logind) and to start the server at login.
- Tested on Ubuntu 22.04 with GNOME. Other X11 desktops should work; lock falls back to `loginctl lock-session`.

**To build**

- Rust 1.88 or newer (`rustup`, https://rustup.rs)
- Node.js 20.19 or newer, and pnpm (`npm i -g pnpm`)
- A C linker (`sudo apt install build-essential`)

**Phone**

- Any recent browser: Chrome or Firefox on Android, Safari on iOS.

## Install

```bash
git clone https://github.com/<you>/pocketdeck.git
cd pocketdeck
./scripts/install.sh
```

`install.sh` does the following:

1. Builds the web app (`web/`) and the server (`server/`). The web app is embedded into the binary.
2. Copies the binary to `~/.local/bin/pocketdeck`.
3. Installs and starts a systemd **user** service, which starts again every time you log in to the desktop.
4. Offers to set a password.
5. Prints a QR code.

Scan the QR code with the phone's camera while it's on the same network as the PC. It opens the app already paired. Then use "Add to Home Screen" (Android: browser menu; iOS: Share button).

To show the QR code again later:

```bash
pocketdeck pair
```

If the page doesn't load on the phone, a firewall is probably blocking port 7878:

```bash
sudo ufw allow 7878/tcp
```

## Signing in

There are two ways a phone gets access:

- **QR code / pairing link:** the link contains an access token. The phone stores it and connects straight away.
- **Password:** if a password is set, opening the address without a token shows a password field. The correct password gives the phone the token.

Set or change the password from the PC or from a phone that's already signed in:

```bash
pocketdeck set-password
pocketdeck clear-password
```

On the phone: System → Security.

Setting a password, changing it, or choosing "Sign out other devices" creates a new token, which signs out every other phone. The password is stored as an Argon2 hash. After 5 wrong attempts, the address is locked out for 30 seconds, and each further wrong attempt doubles the wait, up to an hour.

## Using it away from home

The simplest safe option is [Tailscale](https://tailscale.com). It puts the PC and phone on a private network, so you don't need to open ports on your router.

**1. Install Tailscale on the PC:**

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up --operator=$USER --accept-dns=false
```

- `--operator=$USER` lets your user manage Tailscale (including `tailscale serve` below) without sudo.
- `--accept-dns=false` stops Tailscale from replacing the PC's DNS. That replacement is the usual cause of "Wi-Fi connected but nothing loads" after installing it. The PC doesn't need Tailscale's DNS for this.

**2. Install the Tailscale app on the phone** and sign in with the same account. Leave "exit node" off.

**3. Open Pocketdeck at the PC's Tailscale IP.** Find the IP with `tailscale ip -4`; it starts with `100.`. On the phone, with Tailscale switched on:

```
http://100.x.y.z:7878
```

This works straight away, from any network. Log in with your password, or pair with `pocketdeck pair`. The address is `http`, but the traffic is still encrypted, because everything between devices on your Tailscale account is encrypted.

**4. Optional: give it an HTTPS name.**

```bash
tailscale serve --bg 7878
```

The first time, this prints a link to enable Serve for your account. Open it, click Enable, and run the command again. Pocketdeck is then also available at `https://<pc-name>.<tailnet>.ts.net`, still only to devices on your account. `pocketdeck pair` prints a QR code for it. Use this address if you're on iPhone: iOS installs HTTPS sites as proper standalone apps.

To stop serving: `tailscale serve reset`.

**Troubleshooting on the phone:** the Tailscale app must say Connected and list the PC. On Android, if pages don't load, set Settings → Network → Private DNS to "Automatic".

Don't forward port 7878 on your router. The server speaks plain HTTP, and a deck button can run any command.

## Commands

```
pocketdeck                  run the server (the service does this for you)
pocketdeck pair             print the pairing QR codes and URLs
pocketdeck set-password     set the login password
pocketdeck clear-password   turn password login off
pocketdeck rotate-token     sign out every phone
pocketdeck --port 9000      use another port (or set it in config.toml)
```

The service:

```bash
systemctl --user status pocketdeck
systemctl --user restart pocketdeck
journalctl --user -u pocketdeck -f
systemctl --user disable --now pocketdeck
```

## Configuration

Everything lives in `~/.config/pocketdeck/`, readable only by your user.

`config.toml`:

```toml
port = 7878
bind = "0.0.0.0"        # "127.0.0.1" to allow only Tailscale serve / local access
token = "…"             # access token, generated on first run
password_hash = "…"     # present only when a password is set
```

`buttons.json` holds the deck and is written whenever you edit buttons on the phone. You can also edit it by hand; restart the service afterwards. A button looks like this:

```json
{
  "id": "term",
  "label": "Terminal",
  "icon": "terminal",
  "color": "#e4e4e7",
  "action": { "kind": "hotkey", "keys": "ctrl+alt+t" }
}
```

`action.kind` is one of:

| kind      | field    | example                                    |
|-----------|----------|--------------------------------------------|
| `shell`   | `cmd`    | `"code ~/projects"`                        |
| `open`    | `target` | `"https://github.com"`, `"~/Downloads"`    |
| `hotkey`  | `keys`   | `"ctrl+shift+t"`, `"super"`, `"f11"`       |
| `builtin` | `name`   | `media_play_pause`, `media_next`, `media_previous`, `volume_up`, `volume_down`, `volume_mute`, `mic_mute`, `lock` |

`icon` is either one of the built-in icon names (pick from the editor on the phone) or any emoji.

## Brightness

- **Laptops:** the backlight is controlled through logind. No root needed.
- **Desktop monitors:** install `ddcutil` to change the monitor's real brightness over DDC/CI. You may need to add yourself to the `i2c` group and log in again.
- Otherwise it falls back to `xrandr --brightness`, which dims the image in software.

## Uninstall

```bash
systemctl --user disable --now pocketdeck
rm ~/.config/systemd/user/pocketdeck.service ~/.local/bin/pocketdeck
rm -r ~/.config/pocketdeck
```

## Development

```bash
cargo run -p pocketdeck             # server on :7878, serves web/dist
cd web && pnpm install && pnpm dev  # Vite on :5173, proxies /ws and /api to :7878
```

Pair once through port 7878, then open `http://<pc-ip>:5173/?t=<token>` on the phone for hot reload.

Checks:

```bash
cargo test && cargo clippy
cd web && pnpm check
```

The web app is embedded at compile time, so run `pnpm build` before `cargo build --release`. `install.sh` does both.

### Layout

```
server/src/
  main.rs              CLI, HTTP routes, embedded assets, pairing QR
  ws.rs                WebSocket protocol: one JSON message per action
  state.rs             shared state and messages pushed to the phone
  auth.rs, login.rs    token check, password login and lockout
  config.rs            config.toml, buttons.json, starter buttons
  modules/audio.rs     pactl, refreshed from `pactl subscribe` events
  modules/media.rs     MPRIS over D-Bus
  modules/input.rs     mouse and keyboard through enigo (X11)
  modules/system.rs    lock, power, brightness
  modules/stats.rs     CPU, memory, disk, battery
  modules/actions.rs   deck button actions
web/src/
  lib/store.svelte.ts  connection, reconnect, shared state
  routes/              one file per tab, plus Login
  components/          Fader, Sheet, ButtonEditor, PasswordSetup
packaging/pocketdeck.service
scripts/install.sh
```

Messages are JSON objects with a `type` field, for example `{"type":"volume_set","value":40}` or `{"type":"key","keys":"ctrl+c"}`. The full list is the `ClientMsg` enum in `server/src/ws.rs`.

## Security notes

- Anyone with the token or password can run commands on the PC as your user. Treat it like an SSH key.
- The UI files are public; `/ws` and every `/api` route except login require the token.
- Over plain HTTP on your LAN, traffic isn't encrypted. Use the Tailscale address on networks you don't trust.
