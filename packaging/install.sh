#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
if [[ -d "$SCRIPT_DIR/packaging" ]]; then
  ROOT_DIR="$SCRIPT_DIR"
else
  ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
fi

if [[ -x "$ROOT_DIR/bin/legiond" ]]; then
  BIN_DIR="$ROOT_DIR/bin"
elif [[ -x "$ROOT_DIR/target/release/legiond" ]]; then
  BIN_DIR="$ROOT_DIR/target/release"
else
  echo "Could not find compiled legiond binary in $ROOT_DIR/bin or $ROOT_DIR/target/release." >&2
  echo "Download a release bundle or run 'cargo build --release' first." >&2
  exit 1
fi

if [[ $EUID -ne 0 ]]; then
  echo "Run with sudo: sudo $0" >&2
  exit 1
fi

installed=("legiond" "legionctl")

for bin in legiond legionctl; do
  if [[ ! -x "$BIN_DIR/$bin" ]]; then
    echo "Missing $BIN_DIR/$bin. Run 'cargo build --release' first." >&2
    exit 1
  fi
  install -Dm755 "$BIN_DIR/$bin" "/usr/local/bin/$bin"
done

if [[ -x "$BIN_DIR/legion-toolkit" ]]; then
  install -Dm755 "$BIN_DIR/legion-toolkit" "/usr/local/bin/legion-toolkit"
  install -Dm644 "$ROOT_DIR/packaging/legion-toolkit.desktop" /usr/share/applications/io.github.legion_toolkit.LegionToolkit.desktop
  installed+=("COSMIC desktop app")
fi

if [[ -x "$BIN_DIR/legion-toolkit-applet" ]]; then
  install -Dm755 "$BIN_DIR/legion-toolkit-applet" "/usr/local/bin/legion-toolkit-applet"
  install -Dm644 "$ROOT_DIR/packaging/legion-toolkit-applet.desktop" /usr/share/applications/io.github.legion_toolkit.LegionToolkitApplet.desktop
  installed+=("COSMIC panel applet")
fi

if [[ -f "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit.svg" ]]; then
  install -Dm644 "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit.svg" \
    /usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit.svg
fi

if [[ -f "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit-symbolic.svg" ]]; then
  install -Dm644 "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit-symbolic.svg" \
    /usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit-symbolic.svg
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi

if ! getent group legion >/dev/null 2>&1; then
  groupadd --system legion
fi

if [[ -n "${SUDO_USER:-}" && "$SUDO_USER" != "root" ]]; then
  usermod -aG legion "$SUDO_USER"
fi

install -Dm644 "$ROOT_DIR/packaging/legiond.service" /etc/systemd/system/legiond.service
install -Dm644 "$ROOT_DIR/packaging/99-legion-toolkit.rules" /etc/udev/rules.d/99-legion-toolkit.rules

udevadm control --reload-rules
udevadm trigger
systemctl daemon-reload
systemctl enable legiond.service
systemctl restart legiond.service

printf 'Installed %s, and enabled legiond.service.\n' "$(IFS=', '; echo "${installed[*]}")"
