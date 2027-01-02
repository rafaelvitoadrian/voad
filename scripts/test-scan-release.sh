#!/usr/bin/env bash
# Exercise the publication gate with synthetic files and a scanner stub.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir "$root/dist"
export PATH="$root:$PATH"
cat > "$root/clamscan" <<'STUB'
#!/usr/bin/env bash
if [[ $1 == --version ]]; then echo 'Test double'; exit 0; fi
for f in "$@"; do
  [[ $f == --* ]] && continue
  [[ $MODE == skip && $f == *.zip ]] || echo "$f: OK"
done
echo "Infected files: $([[ $MODE == detection ]] && echo 1 || echo 0)"
[[ $MODE != error ]] || exit 2
STUB
chmod +x "$root/clamscan"
for suffix in windows-x64-portable.exe windows-x64-setup.exe linux-x64.tar.gz; do
  echo example > "$root/dist/voad-v1.2.3-$suffix"
done
cp "$root/dist/voad-v1.2.3-windows-x64-portable.exe" "$root/voad-portable.exe"
zip -qj "$root/dist/voad-v1.2.3-windows-x64-portable.zip" "$root/voad-portable.exe"
manifest() { (cd "$root/dist" && sha256sum voad-* > SHA256SUMS.txt); }
scan() { MODE="$1" bash scripts/scan-release.sh v1.2.3 "$root/dist" > /dev/null; }
reject() { if scan "$1"; then echo "Incorrectly accepted $1"; exit 1; fi; }
manifest
scan clean
echo example > "$root/dist/voad-codesign-public.cer"
manifest
scan clean
reject skip
reject error
reject detection
echo different > "$root/dist/voad-v1.2.3-windows-x64-portable.exe"
manifest
reject zip-mismatch
cp "$root/voad-portable.exe" "$root/dist/voad-v1.2.3-windows-x64-portable.exe"
manifest
echo changed >> "$root/dist/voad-v1.2.3-windows-x64-setup.exe"
reject mismatch
mv "$root/dist/voad-v1.2.3-windows-x64-setup.exe" "$root/missing"
manifest
reject missing
# An RC uses a complete, independently hashed set with the exact suffix.
echo example > "$root/dist/voad-v1.2.3-windows-x64-setup.exe"
for old in "$root"/dist/voad-v1.2.3-*; do
  mv "$old" "${old/v1.2.3-/v1.2.3-rc.1-}"
done
manifest
MODE=clean bash scripts/scan-release.sh v1.2.3-rc.1 "$root/dist" >/dev/null
reject mixed
echo 'Release gate tests passed'
