#!/usr/bin/env bash
# Build, sign and package Voad release artifacts into ./dist
# Env: WINDOWS_PFX_BASE64 + WINDOWS_PFX_PASSWORD (real cert, optional).
#      Without them a self-signed code-signing cert is generated (NOT trusted by Windows).
set -euo pipefail
cd "$(dirname "$0")/.."
# Build scripts and Cargo must not inherit the signing environment.
pfx_data=${WINDOWS_PFX_BASE64:-}
PFXPASS=${WINDOWS_PFX_PASSWORD:-}
unset WINDOWS_PFX_BASE64 WINDOWS_PFX_PASSWORD
ROOT=$(pwd)
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
DIST="$ROOT/dist"; WORK="$ROOT/target/release-work"
rm -rf "$DIST" "$WORK"; mkdir -p "$DIST" "$WORK"

cargo build --locked --release --target x86_64-pc-windows-gnu
cargo build --locked --release
EXE=target/x86_64-pc-windows-gnu/release/voad.exe

python3 scripts/dependency-notices.py > "$WORK/DEPENDENCIES.txt"

# --- certificate ---
trap 'rm -f "$WORK/sign.pfx" "$WORK/key.pem" "$WORK/cert.pem"' EXIT
chmod 700 "$WORK"
if [[ -n "$pfx_data" ]]; then
  echo "$pfx_data" | base64 -d > "$WORK/sign.pfx"
  unset pfx_data
  SIGNED_KIND="configured-certificate"
else
  PFXPASS=$(openssl rand -hex 16)
  cat > "$WORK/cs.cnf" <<EOF
[req]
distinguished_name=dn
x509_extensions=ext
prompt=no
[dn]
CN=Voad Open Source Release (Rafael Vito Adrian)
O=Voad Open Source
C=ID
[ext]
keyUsage=critical,digitalSignature
extendedKeyUsage=codeSigning
basicConstraints=critical,CA:false
subjectKeyIdentifier=hash
EOF
  openssl req -x509 -newkey rsa:3072 -sha256 -days 1095 -nodes -config "$WORK/cs.cnf" \
    -keyout "$WORK/key.pem" -out "$WORK/cert.pem" 2>/dev/null
  openssl pkcs12 -export -inkey "$WORK/key.pem" -in "$WORK/cert.pem" -out "$WORK/sign.pfx" -passout "pass:$PFXPASS"
  openssl x509 -in "$WORK/cert.pem" -outform der -out "$DIST/voad-codesign-public.cer"
  SIGNED_KIND="self-signed"
fi

sign() { # in out
  osslsigncode sign -pkcs12 "$WORK/sign.pfx" -pass "$PFXPASS" -h sha256 \
    -n "Voad Oracle Database IDE" -i "https://github.com/rafaelvitoadrian/voad" \
    -ts http://timestamp.digicert.com -in "$1" -out "$2" 2>/dev/null \
  || osslsigncode sign -pkcs12 "$WORK/sign.pfx" -pass "$PFXPASS" -h sha256 \
    -n "Voad Oracle Database IDE" -i "https://github.com/rafaelvitoadrian/voad" \
    -in "$1" -out "$2"
}

PORT="voad-v$VER-windows-x64-portable.exe"
sign "$EXE" "$WORK/voad.exe"
cp "$WORK/voad.exe" "$DIST/$PORT"


# portable zip
Z="$WORK/zip"; mkdir -p "$Z"
cp "$WORK/voad.exe" "$Z/voad-portable.exe"; touch "$Z/voad.portable"
notices=(THIRD_PARTY_NOTICES.md vendor/oracle-rs/{VOAD.md,LICENSE-APACHE,LICENSE-MIT} assets/fonts/{Inter,DejaVu}-LICENSE.txt)
cp --parents "${notices[@]}" "$Z/"
cp README.md LICENSE "$WORK/DEPENDENCIES.txt" "$Z/"; [[ -f "$DIST/voad-codesign-public.cer" ]] && cp "$DIST/voad-codesign-public.cer" "$Z/"
mkdir -p "$Z/docs"
cp -R docs/screenshots "$Z/docs/"
(cd "$Z" && zip -qr "$DIST/voad-v$VER-windows-x64-portable.zip" .)

# installer
makensis -V2 -DVERSION="$VER" -DNUMERIC_VERSION="${VER%%-*}.0" -DSRCEXE="$WORK/voad.exe" -DROOT="$ROOT" \
  -DOUTFILE="$WORK/setup-unsigned.exe" installer/windows/voad.nsi
sign "$WORK/setup-unsigned.exe" "$DIST/voad-v$VER-windows-x64-setup.exe"

# linux
tar -czf "$DIST/voad-v$VER-linux-x64.tar.gz" -C target/release voad -C "$ROOT" README.md LICENSE "${notices[@]}" docs/screenshots assets/linux/voad.desktop assets/icons/voad.png -C "$WORK" DEPENDENCIES.txt

# Verify signature integrity for each signed file. A local trust anchor does
# not grant publisher reputation on end-user machines.
verify_args=()
if [[ $SIGNED_KIND == self-signed ]]; then
  verify_args=(-CAfile "$WORK/cert.pem")
fi
for f in "$DIST/$PORT" "$DIST/voad-v$VER-windows-x64-setup.exe"; do
  osslsigncode verify "${verify_args[@]}" -in "$f"
done
unzip -p "$DIST/voad-v$VER-windows-x64-portable.zip" voad-portable.exe | cmp - "$DIST/$PORT"
(cd "$DIST" && sha256sum * > SHA256SUMS.txt)
echo "Signing kind: $SIGNED_KIND"; ls -la "$DIST"
