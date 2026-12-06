#!/usr/bin/env bash
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "Run with sudo: sudo $0" >&2
  exit 1
fi

if command -v systemctl >/dev/null 2>&1; then
  systemctl disable --now legiond.service 2>/dev/null || true
fi

rm -f \
  /etc/systemd/system/legiond.service \
  /etc/udev/rules.d/99-legion-toolkit.rules \
  /usr/local/bin/legiond \
  /usr/local/bin/legionctl \
  /usr/local/bin/legion-toolkit \
  /usr/local/bin/legion-toolkit-applet \
  /usr/share/applications/io.github.legion_toolkit.LegionToolkit.desktop \
  /usr/share/applications/io.github.legion_toolkit.LegionToolkitApplet.desktop \
  /usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit.svg \
  /usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit-symbolic.svg

if command -v systemctl >/dev/null 2>&1; then
  systemctl daemon-reload
fi

if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules
  udevadm trigger
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi

echo "Removed Legion Toolkit binaries, desktop entries, icons, udev rules, and legiond.service."
echo "Saved rules in /etc/legion-toolkit and user settings in ~/.config/cosmic were kept."
