# Pocketdeck

Control a Linux or Windows PC from your phone's browser: media, volume, a programmable button grid, a trackpad and keyboard, and power controls.

The PC runs a single Rust binary. The phone opens a web page served by that binary, which you can add to the home screen. There is no app to install on the phone.

## What it does

- **Deck:** a grid of buttons you set up from the phone. A button can run a shell command, open a URL, file or folder, send a key combo such as `ctrl+alt+t`, or run a built-in action (play/pause, next, volume, mic mute, lock).
- **Media:** title, artist, cover art and position for whatever is playing, with play/pause, skip and seek. On Linux it works with any player that supports MPRIS: Spotify, VLC, mpv, and browser tabs in Firefox, Chrome or Brave. On Windows it works with anything that shows up in the Windows media flyout, which includes Spotify, browsers and Media Player.
- **Mixer:** master volume and mute, volume for each app (up to 150% on Linux, 100% on Windows), mic mute, and output device switching.
- **Trackpad:** relative pointer with acceleration. Tap to click, two-finger tap to right-click, two-finger drag to scroll, hold to drag. There's also a text field that types on the PC as you type, plus modifier keys, arrows, F-keys and common shortcuts.
- **Screen view** (off until you turn it on): a live picture of the PC's screen above the trackpad, for when you can't see the PC. It shows the PC's real mouse pointer. The picture works as the trackpad: tap to click there, drag to move the pointer, hold to right-click or drag, pinch to zoom, and scroll with two fingers. There's a full-screen mode, which turns sideways on Android. See [Screen view](#screen-view).
- **System:** CPU, memory, disk and battery. Brightness, plus lock, sleep, restart and shut down.

Only one phone controls the PC at a time. When a second phone connects, the first one is told it was disconnected and doesn't reconnect by itself.

## Download and install

This is the easy way. You don't need to build anything. Get the file for your PC from the [latest release](https://github.com/RKartik9/pocketdeck/releases/latest).

**Windows 10 or 11:** download `Pocketdeck-Setup-<version>.exe` and run it.

1. Windows may show "Windows protected your PC", because the installer isn't signed with a paid certificate. Click **More info**, then **Run anyway**.
2. Click through the installer. It asks for admin permission once, to allow phones through the firewall.
3. At the end, leave "Start Pocketdeck and show the code to pair your phone" ticked and click **Finish**. A browser page opens with a QR code.
4. Make sure your Wi-Fi is set to **Private**: Settings → Network & internet → your Wi-Fi → Network profile type → Private network. Otherwise Windows blocks the phone.

**Ubuntu, Debian, Linux Mint and similar (64-bit):** download `pocketdeck_<version>_amd64.deb`. Install it by double-clicking it, or in a terminal:

```bash
sudo apt install ./pocketdeck_*_amd64.deb
```

Then open **Pocketdeck** from the app menu. A browser page opens with a QR code. For mouse and keyboard control, log in to an X11 session (on Ubuntu, click the gear on the login screen and choose "Ubuntu on Xorg").

**Then, on the phone:** connect to the same Wi-Fi as the PC, scan the QR code with the camera, and add the page to the home screen.

To show the QR code again, open **Pocketdeck** from the Start menu or app menu. Pocketdeck starts by itself whenever you sign in to the PC.

**Uninstall:** on Windows, Settings → Apps → Installed apps → Pocketdeck → Uninstall. On Linux, `sudo apt remove pocketdeck`. Your settings stay in `%APPDATA%\pocketdeck` or `~/.config/pocketdeck`; delete that folder too if you want them gone.

The rest of this README is for building Pocketdeck yourself from source.

## Requirements

**Linux PC**

- Linux with an **X11** session. On Ubuntu that means choosing "Ubuntu on Xorg" at the login screen. Mouse and keyboard input and the screen view don't work under Wayland. Everything else does.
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
2. Adds a shortcut to the Startup folder, so the server starts every time you sign in, and starts it now. It also adds a **Pocketdeck** Start-menu entry that shows the pairing QR code. `pocketdeckw.exe` runs the server without a console window and restarts it if it stops.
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
- **The trackpad does nothing in some windows.** Windows doesn't let a normal program control windows running as administrator, such as Task Manager, installers or the UAC prompt. The same applies to the lock screen. Clicking elsewhere still works. The screen view can't see the lock screen or UAC prompts either.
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
pocketdeck open             start the server if needed and show the pairing page in a browser
pocketdeck set-password     set the login password
pocketdeck clear-password   turn password login off
pocketdeck rotate-token     sign out every phone
pocketdeck screen on|off    let the paired phone see the screen (off by default)
pocketdeck --port 9000      use another port (or set it in config.toml)
```

The service on Linux:

```bash
systemctl --user status pocketdeck
systemctl --user restart pocketdeck
journalctl --user -u pocketdeck -f
systemctl --user disable --now pocketdeck
```

On Windows, `pocketdeck set-password`, `rotate-token` and `screen on|off` restart the server for you. To stop it, end `pocketdeckw.exe` in Task Manager, which also stops `pocketdeck.exe`.

## Configuration

Everything lives in `~/.config/pocketdeck/` on Linux, readable only by your user, and in `%APPDATA%\pocketdeck\` on Windows.

`config.toml`:

```toml
port = 7878
bind = "0.0.0.0"        # "127.0.0.1" to allow only Tailscale serve / local access
token = "…"             # access token, generated on first run
password_hash = "…"     # present only when a password is set
screen = false          # screen view; change it with `pocketdeck screen on|off`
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

## Screen view

The phone can show a live picture of the PC's screen, which helps when you use Pocketdeck from another room or over Tailscale. It's off by default, because it lets anyone who can control the PC from a phone also see everything on its screen. To turn it on, run this on the PC:

```bash
pocketdeck screen on
```

This saves `screen = true` in `config.toml` and restarts the server. On Windows, run it in PowerShell or Command Prompt. Then open the **Trackpad** tab on the phone and tap the monitor button next to the click buttons. A phone that's already open reconnects by itself after the restart and picks up the change.

- While the screen is showing, the picture replaces the trackpad. **Tap** to click at that spot, **drag** one finger and the pointer follows it, **hold and lift** to right-click, **hold then drag** to click-and-drag (moving windows, selecting text), **pinch** to zoom in on small text, and drag **two fingers** to scroll whatever is under them. When zoomed in, one finger moves around the picture instead. The Left, Middle and Right buttons below still click wherever the pointer is.
- The PC's mouse pointer is drawn with its real shape, and never smaller than a fingertip-friendly size.
- The **full-screen** button in the picture's corner makes the picture fill the phone. On Android it also turns sideways; on iPhone, turn the phone yourself. In full screen, the floating buttons exit, open the keyboard for typing, and zoom back out.
- The trackpad settings (gear button) set the quality: **Fast**, **Balanced** or **Sharp**. With more than one monitor, you can also pick which one to show there.
- The PC only sends a new picture when the screen changes and only after the phone has shown the last one, so a slow connection gives fewer pictures per second rather than a growing delay. Expect up to about 10 pictures a second and up to about 600 KB/s on Balanced while things are moving on screen; a still screen costs almost nothing. It works for checking what's on screen and clicking things, but it's too choppy for watching video.
- The screen view, the quality and the monitor choice are remembered on each phone. Whether the PC allows it at all is the `screen` setting on the PC.
- Linux needs an X11 session, the same as the trackpad. Under Wayland the screen view shows an error, or in rare setups a black picture.
- On Windows, the lock screen and UAC prompts can't be captured.

`pocketdeck screen off` turns it off again. Run `pocketdeck screen` on its own to see whether it's on.

**If the screen view doesn't work:**

- **"Screen view is turned off on this PC".** Run `pocketdeck screen on` on the PC. The phone reconnects and the picture appears within a few seconds.
- **"The screen view needs an X11 session", or the picture is black.** The desktop is running Wayland. Log out, click the gear on the login screen and choose "Ubuntu on Xorg" (or your desktop's X11 session).
- **It stays on "Connecting to the screen…".** Check the server log: `journalctl --user -u pocketdeck -f` on Linux, or `%LOCALAPPDATA%\pocketdeck\pocketdeck.log` on Windows.
- **It's slow over Tailscale or mobile data.** Pick **Fast** in the trackpad settings. A smaller picture also helps: full screen on a phone doesn't need **Sharp**.
- **"Can't read the screen (is the PC locked?)" on Windows.** Windows hides the lock screen and admin prompts from other programs. Unlock the PC, then tap **Try again**.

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
Remove-Item "$([Environment]::GetFolderPath('Startup'))\Pocketdeck.lnk", "$([Environment]::GetFolderPath('Programs'))\Pocketdeck.lnk"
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

### Making the downloadable packages

The release workflow (`.github/workflows/release.yml`) builds both packages on GitHub's machines. To publish a release:

1. Bump `version` in `server/Cargo.toml` and commit.
2. Tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
3. When the workflow finishes, the Releases page has the `.deb` and the Windows `Setup.exe`.

You can also run it from the Actions tab (Release → Run workflow) to get the files as artifacts without publishing a release.

To build them on your own machine:

- **`.deb`, on Linux:** `cargo install cargo-deb`, build the web app, then `cargo deb -p pocketdeck`. The output is `target/debian/pocketdeck_<version>-1_amd64.deb`. Build on the oldest Ubuntu you want to support: the package needs at least the glibc version of the machine that built it.
- **`Setup.exe`, on Windows:** install [Inno Setup 6](https://jrsoftware.org/isdl.php), build the web app, run `cargo build --release`, then `iscc /DAppVersion=0.2.0 packaging\windows\pocketdeck.iss`. The output is `target\installer\Pocketdeck-Setup-0.2.0.exe`.

The packaging files are in `packaging/deb/` (systemd user unit, app-menu entry, autostart entry, install and remove scripts) and `packaging/windows/` (installer script and icon).

The installer isn't code-signed, so Windows SmartScreen warns people the first time they run it. A code-signing certificate removes the warning.

### Layout

```
server/src/
  main.rs              CLI, HTTP routes, embedded assets, pairing QR
  ws.rs                WebSocket protocol: one JSON message per action
  state.rs             shared state and messages pushed to the phone
  auth.rs, login.rs    token check, password login and lockout
  config.rs            config.toml, buttons.json, starter buttons
  pair.rs              /pair page (QR codes, local browser only) and `pocketdeck open`
  platform.rs          per-OS session, server restart, COM helpers
  modules/audio/       pactl (linux.rs) or Core Audio (windows.rs)
  modules/media/       MPRIS over D-Bus (linux.rs) or system media controls (windows.rs)
  modules/system/      lock, power, brightness for each OS
  modules/input.rs     mouse and keyboard through enigo (X11 or Windows)
  modules/screen.rs    screen view: X11 or GDI capture, JPEG frames over the WebSocket
  modules/stats.rs     CPU, memory, disk, battery
  modules/actions.rs   deck button actions
  bin/pocketdeckw.rs   Windows launcher: no console window, restarts the server
web/src/
  lib/store.svelte.ts  connection, reconnect, shared state
  routes/              one file per tab, plus Login
  components/          Fader, Sheet, ButtonEditor, PasswordSetup, Screen (screen view)
packaging/pocketdeck.service   systemd unit used by install.sh
packaging/deb/, packaging/windows/
scripts/install.sh, scripts/install.ps1
.github/workflows/release.yml
```

Messages are JSON objects with a `type` field, for example `{"type":"volume_set","value":40}` or `{"type":"key","keys":"ctrl+c"}`. The full list is the `ClientMsg` enum in `server/src/ws.rs`. The screen view is the one exception: the PC sends binary messages that start with a tag byte, 0 for a JPEG picture and 1 for the mouse pointer's image. The phone replies to each picture with `{"type":"screen_ack"}` once it has shown it. The phone starts and stops the stream with `screen_start` (picture width, JPEG quality, frame rate, monitor) and `screen_stop`, and clicks on the picture send `mouse_move_to` with the spot as fractions of the screen. The PC also sends `screen_info` (the monitor list), `screen_cursor` (where the pointer is) and `screen_error` as JSON.

## Security notes

- Anyone with the token or password can run commands on the PC as your user. Treat it like an SSH key.
- The UI files are public; `/ws` and every `/api` route except login require the token.
- `/pair` shows the token as a QR code. It only answers requests from a browser on the PC itself, and refuses requests forwarded through `tailscale serve`. Anyone who can use a browser on the PC, including other user accounts on it, can open it.
- With `screen = true`, a phone with the token or password can also see the screen. It's off by default, and only a command run on the PC can turn it on.
- Nothing on the PC shows that the screen is being viewed. Only one phone can be connected at a time, and the stream stops when that phone closes the view or disconnects.
- On plain HTTP over your LAN, screen pictures aren't encrypted either. With the screen view on, prefer the Tailscale address on any network you don't fully trust.
- Over plain HTTP on your LAN, traffic isn't encrypted. Use the Tailscale address on networks you don't trust.
