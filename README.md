# Pocketdeck

Control a Linux or Windows PC from your phone's browser: media, volume, a programmable button grid, a trackpad and keyboard, and power controls.

The PC runs a single Rust binary. The phone opens a web page served by that binary, which you can add to the home screen. There is no app to install on the phone.

## What it does

- **Deck:** a grid of buttons you set up from the phone. A button can run a shell command, open a URL, file or folder, send a key combo such as `ctrl+alt+t`, or run a built-in action (play/pause, next, volume, mic mute, lock).
- **Media:** title, artist, cover art and position for whatever is playing, with play/pause, skip and seek. On Linux it works with any player that supports MPRIS: Spotify, VLC, mpv, and browser tabs in Firefox, Chrome or Brave. On Windows it works with anything that shows up in the Windows media flyout, which includes Spotify, browsers and Media Player.
- **Mixer:** master volume and mute, volume for each app (up to 150% on Linux, 100% on Windows), mic mute, and output device switching.
- **Trackpad:** relative pointer with acceleration. Tap to click, two-finger tap to right-click, two-finger drag to scroll, hold to drag. There's also a text field that types on the PC as you type, plus modifier keys, arrows, F-keys and common shortcuts.
- **System:** CPU, memory, disk and battery. Brightness, plus lock, sleep, restart and shut down.

Only one phone controls the PC at a time. When a second phone connects, the first one is told it was disconnected and doesn't reconnect by itself.

## Requirements

**Linux PC**

- Linux with an **X11** session. On Ubuntu that means choosing "Ubuntu on Xorg" at the login screen. Mouse and keyboard input don't work under Wayland. Everything else does.
- PulseAudio, or PipeWire with `pipewire-pulse`. The `pactl` command must exist; it comes from `pulseaudio-utils` on Debian and Ubuntu.
- systemd. It's used for power actions (through logind) and to start the server at login.
- Tested on Ubuntu 22.04 with GNOME. Other X11 desktops should work; lock falls back to `loginctl lock-session`.

**Windows PC**

- Windows 10 or 11.
- The server starts from the Startup folder when you sign in. Nothing runs as a service or as administrator. Adding the firewall rule during setup is the only step that needs admin permission.
- Step-by-step setup, including the build tools: [Install → Windows](#windows).

**To build**

- Rust 1.88 or newer (`rustup`, https://rustup.rs)
- Node.js 20.19 or newer, and pnpm (`npm i -g pnpm`)
- A C linker: `sudo apt install build-essential` on Linux, or the Visual Studio C++ build tools on Windows (the rustup installer offers them)

**Phone**

- Any recent browser: Chrome or Firefox on Android, Safari on iOS.

## Install

### Linux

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
5. Prints a QR code. See [Pairing the phone](#pairing-the-phone).

If the page doesn't load on the phone, a firewall is probably blocking port 7878:

```bash
sudo ufw allow 7878/tcp
```

### Windows

**1. Install the build tools.** Open PowerShell (not as administrator) and run:

```powershell
winget install --id Git.Git -e
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

The last one installs the C++ build tools that Rust needs to link programs on Windows. It's a large download and takes a while. If you'd rather use installers, get [Git](https://git-scm.com/download/win), [Node.js LTS](https://nodejs.org), [rustup](https://rustup.rs) (it offers to install the C++ build tools for you) and the "Desktop development with C++" workload from [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).

Then **close PowerShell and open a new window**, so it picks up the new commands, and run:

```powershell
rustup default stable
npm install -g pnpm
```

Check that everything is there: `git --version`, `node --version` (20.19 or newer), `pnpm --version` and `cargo --version` should each print a version.

**2. Build and install:**

```powershell
git clone https://github.com/<you>/pocketdeck.git
cd pocketdeck
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

The first build downloads and compiles the Rust dependencies and takes a few minutes. `install.ps1` then does the following:

1. Copies `pocketdeck.exe` and `pocketdeckw.exe` to `%LOCALAPPDATA%\Programs\Pocketdeck` and adds that folder to your PATH.
2. Adds a shortcut to the Startup folder, so the server starts every time you sign in, and starts it now. `pocketdeckw.exe` runs the server without a console window and restarts it if it stops.
3. Asks whether to allow phones to connect. Say yes. This adds a Windows Firewall rule for port 7878, and Windows asks for admin permission (a UAC prompt) for that step only.
4. Offers to set a password.
5. Prints a QR code. See [Pairing the phone](#pairing-the-phone).

**3. Make sure your network is Private.** The firewall rule only applies to networks marked Private, so that the PC isn't reachable on café or airport Wi-Fi. Windows often marks a new network as Public. Open Settings → Network & internet → Wi-Fi (or Ethernet) → your network, and set **Network profile type** to **Private network**.

**To update** later, pull and run the installer again. It stops the running server, replaces it and starts the new one:

```powershell
cd pocketdeck
git pull
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

#### If something doesn't work on Windows

- **The build fails with `linker 'link.exe' not found`.** The C++ build tools are missing. Install them (the last `winget` command in step 1), open a new PowerShell and run the installer again.
- **The page doesn't load on the phone.** Check that the network is Private (step 3) and that the firewall rule exists: `Get-NetFirewallRule -DisplayName Pocketdeck`. If it's missing, run this in an admin PowerShell:
  `New-NetFirewallRule -DisplayName Pocketdeck -Direction Inbound -Protocol TCP -LocalPort 7878 -Action Allow -Profile Private`
  Also check the phone and PC are on the same Wi-Fi, and try `http://<pc-ip>:7878` with the IP from `ipconfig`.
- **Is the server running?** `Get-Process pocketdeck` should list it. If not, start `pocketdeckw.exe` from `%LOCALAPPDATA%\Programs\Pocketdeck`, or sign out and back in.
- **The server log** is at `%LOCALAPPDATA%\pocketdeck\pocketdeck.log`. Open it with `notepad $env:LOCALAPPDATA\pocketdeck\pocketdeck.log`.
- **`pocketdeck` isn't recognized** in a terminal. Open a new terminal: the PATH change only reaches terminals opened after the install.
- **The trackpad does nothing in some windows.** Windows doesn't let a normal program control windows running as administrator, such as Task Manager, installers or the UAC prompt. The same applies to the lock screen. Clicking elsewhere still works.
- **A player is missing from the Media tab.** Pocketdeck sees the same players as the media controls that appear when you press a volume key. Players that don't show up there, such as older VLC versions, can't be controlled.
- **Brightness isn't available** on a desktop PC. The monitor has to support DDC/CI, and it may need turning on in the monitor's own menu. Some monitors and most TVs don't support it.
- **"running scripts is disabled on this system".** Run the installer exactly as shown, with `powershell -ExecutionPolicy Bypass -File ...`. That only affects this one run and doesn't change your settings.

### Pairing the phone

Scan the QR code with the phone's camera while it's on the same network as the PC. It opens the app already paired. Then use "Add to Home Screen" (Android: browser menu; iOS: Share button).

To show the QR code again later:

```
pocketdeck pair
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

The service on Linux:

```bash
systemctl --user status pocketdeck
systemctl --user restart pocketdeck
journalctl --user -u pocketdeck -f
systemctl --user disable --now pocketdeck
```

On Windows, `pocketdeck set-password` and `rotate-token` restart the server for you. To stop it, end `pocketdeckw.exe` in Task Manager, which also stops `pocketdeck.exe`.

## Configuration

Everything lives in `~/.config/pocketdeck/` on Linux, readable only by your user, and in `%APPDATA%\pocketdeck\` on Windows.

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
| `shell`   | `cmd`    | `"code ~/projects"` (runs with `sh -c`; on Windows with `cmd /C`, e.g. `"start spotify:"`) |
| `open`    | `target` | `"https://github.com"`, `"~/Downloads"`    |
| `hotkey`  | `keys`   | `"ctrl+shift+t"`, `"super"`, `"f11"`       |
| `builtin` | `name`   | `media_play_pause`, `media_next`, `media_previous`, `volume_up`, `volume_down`, `volume_mute`, `mic_mute`, `lock` |

`icon` is either one of the built-in icon names (pick from the editor on the phone) or any emoji.

## Brightness

On Linux:

- **Laptops:** the backlight is controlled through logind. No root needed.
- **Desktop monitors:** install `ddcutil` to change the monitor's real brightness over DDC/CI. You may need to add yourself to the `i2c` group and log in again.
- Otherwise it falls back to `xrandr --brightness`, which dims the image in software.

On Windows, a laptop screen is controlled through WMI and an external monitor over DDC/CI. The monitor needs DDC/CI turned on in its own menu; most have it on by default.

## Uninstall

Linux:

```bash
systemctl --user disable --now pocketdeck
rm ~/.config/systemd/user/pocketdeck.service ~/.local/bin/pocketdeck
rm -r ~/.config/pocketdeck
```

Windows (PowerShell):

```powershell
Get-Process pocketdeckw, pocketdeck -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item "$([Environment]::GetFolderPath('Startup'))\Pocketdeck.lnk"
Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\Pocketdeck", "$env:APPDATA\pocketdeck", "$env:LOCALAPPDATA\pocketdeck"
```

Then remove the folder from your PATH (Settings → System → About → Advanced system settings → Environment Variables), and in an admin PowerShell run `Remove-NetFirewallRule -DisplayName Pocketdeck`.

## Development

```bash
cargo run -p pocketdeck             # server on :7878, serves web/dist
cd web && pnpm install && pnpm dev  # Vite on :5173, proxies /ws and /api to :7878
```

Pair once through port 7878, then open `http://<pc-ip>:5173/?t=<token>` on the phone for hot reload.

Checks:

```bash
cargo test && cargo clippy
cargo clippy --target x86_64-pc-windows-gnu --all-targets   # Windows code, from Linux (rustup target add x86_64-pc-windows-gnu)
cd web && pnpm check
```

The web app is embedded at compile time, so run `pnpm build` before `cargo build --release`. `install.sh` and `install.ps1` do both.

### Layout

```
server/src/
  main.rs              CLI, HTTP routes, embedded assets, pairing QR
  ws.rs                WebSocket protocol: one JSON message per action
  state.rs             shared state and messages pushed to the phone
  auth.rs, login.rs    token check, password login and lockout
  config.rs            config.toml, buttons.json, starter buttons
  platform.rs          per-OS session, server restart, COM helpers
  modules/audio/       pactl (linux.rs) or Core Audio (windows.rs)
  modules/media/       MPRIS over D-Bus (linux.rs) or system media controls (windows.rs)
  modules/system/      lock, power, brightness for each OS
  modules/input.rs     mouse and keyboard through enigo (X11 or Windows)
  modules/stats.rs     CPU, memory, disk, battery
  modules/actions.rs   deck button actions
  bin/pocketdeckw.rs   Windows launcher: no console window, restarts the server
web/src/
  lib/store.svelte.ts  connection, reconnect, shared state
  routes/              one file per tab, plus Login
  components/          Fader, Sheet, ButtonEditor, PasswordSetup
packaging/pocketdeck.service
scripts/install.sh, scripts/install.ps1
```

Messages are JSON objects with a `type` field, for example `{"type":"volume_set","value":40}` or `{"type":"key","keys":"ctrl+c"}`. The full list is the `ClientMsg` enum in `server/src/ws.rs`.

## Security notes

- Anyone with the token or password can run commands on the PC as your user. Treat it like an SSH key.
- The UI files are public; `/ws` and every `/api` route except login require the token.
- Over plain HTTP on your LAN, traffic isn't encrypted. Use the Tailscale address on networks you don't trust.
