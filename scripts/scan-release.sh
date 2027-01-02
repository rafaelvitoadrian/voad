#!/usr/bin/env bash
# Scan finished packages without executing them. The report stays outside the input directory.
set -euo pipefail
export LC_ALL=C TZ=UTC
tag=${1:?Usage: scan-release.sh vX.Y.Z dist}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ ]] || exit 2
cd "${2:?Missing release directory}"
packages=("voad-$tag-windows-x64-portable.exe" "voad-$tag-windows-x64-setup.exe"
          "voad-$tag-windows-x64-portable.zip" "voad-$tag-linux-x64.tar.gz")
[[ ! -e voad-codesign-public.cer ]] || packages+=(voad-codesign-public.cer)
for file in "${packages[@]}"; do
  [[ -s $file && ! -L $file ]] || { echo "Missing or invalid asset: $file" >&2; exit 1; }
done
[[ -f SHA256SUMS.txt && ! -L SHA256SUMS.txt ]]
# Compare a freshly generated manifest. Never follow paths provided in a downloaded manifest.
diff -u <(sha256sum -- "${packages[@]}" | sort) <(sort SHA256SUMS.txt)
# The ZIP must carry exactly one copy of the signed standalone executable.
[[ $(unzip -Z1 "${packages[2]}" | grep -Fxc voad-portable.exe) == 1 ]]
unzip -p "${packages[2]}" voad-portable.exe | cmp - "${packages[0]}"
printf 'VOAD %s | UTC %s\n' "$tag" "$(date -u +%FT%TZ)"
printf 'Run: %s\n' "${GITHUB_SERVER_URL:-local}/${GITHUB_REPOSITORY:-voad}/actions/runs/${GITHUB_RUN_ID:-local}"
clamscan --version
sha256sum -- SHA256SUMS.txt "${packages[@]}"
log=$(mktemp)
trap 'rm -f "$log"' EXIT
clamscan --stdout --scan-archive=yes --max-filesize=256M --max-scansize=1024M \
  --alert-exceeds-max=yes --alert-encrypted=yes --fail-if-cvd-older-than=3 \
  SHA256SUMS.txt "${packages[@]}" | tee "$log"
grep -Fxq 'Infected files: 0' "$log"
for file in SHA256SUMS.txt "${packages[@]}"; do
  grep -Fqx "$file: OK" "$log" || { echo "No clean result for $file" >&2; exit 1; }
done
echo 'PASS: No detections for the hashes above. A single scan cannot guarantee safety.'
