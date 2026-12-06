#!/usr/bin/env bash
set -euo pipefail
umask 022

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="$ROOT_DIR/target/release"
DIST_DIR="$ROOT_DIR/dist"

VERSION="${1:-$(awk -F '"' '/^version = / { print $2; exit }' "$ROOT_DIR/Cargo.toml")}"
VERSION="${VERSION#v}"
ARCH_UNAME="$(uname -m)"
DEB_ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"

for bin in legiond legionctl legion-toolkit legion-toolkit-applet; do
  if [[ ! -x "$BIN_DIR/$bin" ]]; then
    echo "Missing $BIN_DIR/$bin. Run 'cargo build --release' first." >&2
    exit 1
  fi
done

rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR"

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

STAGE_BIN="$WORK_DIR/stage-bin"
mkdir -p "$STAGE_BIN"
for bin in legiond legionctl legion-toolkit legion-toolkit-applet; do
  install -m755 "$BIN_DIR/$bin" "$STAGE_BIN/$bin"
  if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "$STAGE_BIN/$bin" || true
  fi
done

# 1. Full portable tarball (daemon, CLI, COSMIC app, and COSMIC panel applet)
FULL_NAME="legion-toolkit-linux-v${VERSION}-${ARCH_UNAME}-linux"
FULL_DIR="$WORK_DIR/$FULL_NAME"
mkdir -p "$FULL_DIR/bin" "$FULL_DIR/packaging/icons"

for bin in legiond legionctl legion-toolkit legion-toolkit-applet; do
  install -m755 "$STAGE_BIN/$bin" "$FULL_DIR/bin/$bin"
done

install -m755 "$ROOT_DIR/packaging/install.sh" "$FULL_DIR/install.sh"
install -m755 "$ROOT_DIR/packaging/uninstall.sh" "$FULL_DIR/uninstall.sh"
install -m644 "$ROOT_DIR/README.md" "$FULL_DIR/README.md"
install -m644 "$ROOT_DIR/LICENSE" "$FULL_DIR/LICENSE"
install -m644 "$ROOT_DIR/packaging/legiond.service" "$FULL_DIR/packaging/legiond.service"
install -m644 "$ROOT_DIR/packaging/99-legion-toolkit.rules" "$FULL_DIR/packaging/99-legion-toolkit.rules"
install -m644 "$ROOT_DIR/packaging/legion-toolkit.desktop" "$FULL_DIR/packaging/legion-toolkit.desktop"
install -m644 "$ROOT_DIR/packaging/legion-toolkit-applet.desktop" "$FULL_DIR/packaging/legion-toolkit-applet.desktop"
install -m644 "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit.svg" \
  "$FULL_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit.svg"
install -m644 "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit-symbolic.svg" \
  "$FULL_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit-symbolic.svg"

tar -C "$WORK_DIR" -czf "$DIST_DIR/${FULL_NAME}.tar.gz" "$FULL_NAME"

# 2. Lightweight CLI + daemon tarball for non-COSMIC desktops or servers
CLI_NAME="legion-toolkit-linux-v${VERSION}-${ARCH_UNAME}-linux-cli"
CLI_DIR="$WORK_DIR/$CLI_NAME"
mkdir -p "$CLI_DIR/bin" "$CLI_DIR/packaging"

for bin in legiond legionctl; do
  install -m755 "$STAGE_BIN/$bin" "$CLI_DIR/bin/$bin"
done

install -m755 "$ROOT_DIR/packaging/install.sh" "$CLI_DIR/install.sh"
install -m755 "$ROOT_DIR/packaging/uninstall.sh" "$CLI_DIR/uninstall.sh"
install -m644 "$ROOT_DIR/README.md" "$CLI_DIR/README.md"
install -m644 "$ROOT_DIR/LICENSE" "$CLI_DIR/LICENSE"
install -m644 "$ROOT_DIR/packaging/legiond.service" "$CLI_DIR/packaging/legiond.service"
install -m644 "$ROOT_DIR/packaging/99-legion-toolkit.rules" "$CLI_DIR/packaging/99-legion-toolkit.rules"

tar -C "$WORK_DIR" -czf "$DIST_DIR/${CLI_NAME}.tar.gz" "$CLI_NAME"

# 3. Debian/Ubuntu/Pop!_OS .deb package
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_ROOT="$WORK_DIR/deb"
  mkdir -p \
    "$DEB_ROOT/DEBIAN" \
    "$DEB_ROOT/usr/bin" \
    "$DEB_ROOT/usr/share/applications" \
    "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps" \
    "$DEB_ROOT/usr/share/doc/legion-toolkit-linux" \
    "$DEB_ROOT/lib/systemd/system" \
    "$DEB_ROOT/lib/udev/rules.d"

  for bin in legiond legionctl legion-toolkit legion-toolkit-applet; do
    install -m755 "$STAGE_BIN/$bin" "$DEB_ROOT/usr/bin/$bin"
  done

  sed 's|/usr/local/bin/|/usr/bin/|g' "$ROOT_DIR/packaging/legiond.service" \
    > "$DEB_ROOT/lib/systemd/system/legiond.service"
  chmod 644 "$DEB_ROOT/lib/systemd/system/legiond.service"

  sed 's|/usr/local/bin/|/usr/bin/|g' "$ROOT_DIR/packaging/legion-toolkit.desktop" \
    > "$DEB_ROOT/usr/share/applications/io.github.legion_toolkit.LegionToolkit.desktop"
  chmod 644 "$DEB_ROOT/usr/share/applications/io.github.legion_toolkit.LegionToolkit.desktop"

  sed 's|/usr/local/bin/|/usr/bin/|g' "$ROOT_DIR/packaging/legion-toolkit-applet.desktop" \
    > "$DEB_ROOT/usr/share/applications/io.github.legion_toolkit.LegionToolkitApplet.desktop"
  chmod 644 "$DEB_ROOT/usr/share/applications/io.github.legion_toolkit.LegionToolkitApplet.desktop"

  install -m644 "$ROOT_DIR/packaging/99-legion-toolkit.rules" \
    "$DEB_ROOT/lib/udev/rules.d/99-legion-toolkit.rules"
  install -m644 "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit.svg" \
    "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit.svg"
  install -m644 "$ROOT_DIR/packaging/icons/io.github.legion_toolkit.LegionToolkit-symbolic.svg" \
    "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit-symbolic.svg"
  install -m644 "$ROOT_DIR/LICENSE" \
    "$DEB_ROOT/usr/share/doc/legion-toolkit-linux/copyright"

  INSTALLED_KB="$(du -sk "$DEB_ROOT/usr" "$DEB_ROOT/lib" | awk '{ s += $1 } END { print s }')"

  cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: legion-toolkit-linux
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: libc6, libgcc-s1, libxkbcommon0, systemd
Recommends: libwayland-client0, libvulkan1, libfontconfig1, libfreetype6
Maintainer: monicafaye <354112421+monicafaye@users.noreply.github.com>
Homepage: https://github.com/monicafaye/legion-toolkit-linux
Description: Control Lenovo Legion and LOQ laptops on Linux
 Includes the legiond daemon, legionctl CLI, COSMIC desktop application,
 and COSMIC panel applet for managing power modes, custom thermal limits,
 battery charging modes, GPU working mode, hardware toggles, and automation.
EOF

  cat > "$DEB_ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e

if ! getent group legion >/dev/null 2>&1; then
  groupadd --system legion
fi

if [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
  usermod -aG legion "$SUDO_USER" || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi

if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules || true
  udevadm trigger || true
fi

if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
  systemctl daemon-reload || true
  systemctl enable legiond.service || true
  systemctl restart legiond.service || true
fi
EOF
  chmod 755 "$DEB_ROOT/DEBIAN/postinst"

  cat > "$DEB_ROOT/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e

if [ "$1" = "remove" ] && [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
  systemctl disable --now legiond.service || true
fi
EOF
  chmod 755 "$DEB_ROOT/DEBIAN/prerm"

  cat > "$DEB_ROOT/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e

if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
  systemctl daemon-reload || true
fi

if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
EOF
  chmod 755 "$DEB_ROOT/DEBIAN/postrm"

  dpkg-deb --root-owner-group --build "$DEB_ROOT" \
    "$DIST_DIR/legion-toolkit-linux_${VERSION}_${DEB_ARCH}.deb"
fi

(
  cd "$DIST_DIR"
  sha256sum legion-toolkit-linux* > SHA256SUMS.txt
)

ls -lh "$DIST_DIR"
