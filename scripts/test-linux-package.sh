#!/usr/bin/env bash
# Run only against the trusted tarball just produced by our build.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
# The executable must protect its own files even with a permissive shell.
umask 022
mkdir "$root/app" "$root/home"
export HOME="$root/home"
unset VOAD_PORTABLE TNS_ADMIN
tar -xzf "${1:?Pass the Linux tarball}" -C "$root/app"
cd "$root/app"
test -x voad && test -s assets/icons/voad.png || exit 1
grep -Fq UFL.txt DEPENDENCIES.txt
test -s vendor/oracle-rs/LICENSE-MIT
test -s assets/fonts/Inter-LICENSE.txt
grep -Fxq Exec=voad assets/linux/voad.desktop
grep -Fxq Icon=voad assets/linux/voad.desktop
getconf GNU_LIBC_VERSION
./voad doctor | grep -F 'Runtime Mode   : Installed'
test -s "$HOME/.voad/voad_user.db"
./voad exec 'SELECT COUNT(*) AS total FROM employees' > "$root/result"
python3 - "$root/result" <<'PY'
import json,sys
rows = json.load(open(sys.argv[1]))["rows"]
if len(rows)!=1 or int(rows[0][0])<=0:
    raise SystemExit("Expected HR sample rows")
PY
./voad --portable doctor | grep -F 'Runtime Mode   : Portable'
test -s voad-data/voad_user.db
test -z "$(find "$HOME/.voad" voad-data -perm /077 -print -quit)"
echo "Linux package smoke test passed"
