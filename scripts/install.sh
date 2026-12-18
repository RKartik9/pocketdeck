#!/usr/bin/env bash
# Build pocketdeck and install it as a systemd user service that starts with your desktop.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> Building web app"
(cd web && pnpm install --frozen-lockfile && pnpm build)

echo "==> Building server"
cargo build --release

# Remove the old install from when this project was called deckctl.
if [ -f ~/.config/systemd/user/deckctl.service ]; then
  echo "==> Removing old deckctl service"
  systemctl --user disable --now deckctl.service 2>/dev/null || true
  rm -f ~/.config/systemd/user/deckctl.service ~/.local/bin/deckctl-server
fi

echo "==> Installing to ~/.local/bin"
mkdir -p ~/.local/bin ~/.config/systemd/user
install -m 755 target/release/pocketdeck ~/.local/bin/pocketdeck
install -m 644 packaging/pocketdeck.service ~/.config/systemd/user/pocketdeck.service

echo "==> Enabling service"
systemctl --user daemon-reload
systemctl --user enable pocketdeck.service
systemctl --user restart pocketdeck.service
sleep 1
systemctl --user --no-pager --lines=0 status pocketdeck.service || true

if [ -t 0 ] && ! grep -q '^password_hash' ~/.config/pocketdeck/config.toml 2>/dev/null; then
  echo
  read -r -p "Set a password for logging in from a phone's browser? [Y/n] " ans
  if [[ ! "$ans" =~ ^[Nn] ]]; then
    ~/.local/bin/pocketdeck set-password || echo "Skipped. Run 'pocketdeck set-password' any time."
  fi
fi

echo
echo "Done. Scan this with your phone to pair:"
~/.local/bin/pocketdeck pair
