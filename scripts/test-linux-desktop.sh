#!/usr/bin/env bash
# Execute only the verified build in a clean temporary profile on Ubuntu 24.04.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" XDG_DATA_HOME="$work/home/.local/share" XDG_CONFIG_HOME="$work/home/.config"
export XDG_CACHE_HOME="$work/home/.cache" XDG_RUNTIME_DIR="$work/runtime"
unset VOAD_PORTABLE TNS_ADMIN
mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"
tar xzf "${1:?Path to verified archive}" -C "$work"
cd "$work"
getconf GNU_LIBC_VERSION | grep -Fx 'glibc 2.39'
desktop-file-validate assets/linux/voad.desktop
install -Dm644 assets/linux/voad.desktop "$XDG_DATA_HOME/applications/voad.desktop"
install -Dm644 assets/icons/voad.png "$XDG_DATA_HOME/icons/hicolor/256x256/apps/voad.png"
export PATH="$work:$PATH"
grep -Fq "aws-lc/LICENSE" DEPENDENCIES.txt
grep -Fq "egui 0.38.0 / upstream" DEPENDENCIES.txt
if grep -Fq "No top-level license file" DEPENDENCIES.txt; then exit 1; fi
ldd ./voad
./voad doctor
stat -c '%a %n' "$HOME/.voad" "$HOME/.voad/voad_user.db"
xvfb-run -a dbus-run-session -- bash -ec '
  gtk-launch voad
  win=$(timeout 30 xdotool search --sync --onlyvisible --name "[Vv][Oo][Aa][Dd]" | head -1)
  test -n "$win"
  xdotool getwindowname "$win"
  xdotool getwindowgeometry "$win"
'
echo "PASS desktop launcher opened a native VOAD window"
