#!/usr/bin/env bash
# Build, sign and package Voad release artifacts into ./dist
# Env: WINDOWS_PFX_BASE64 + WINDOWS_PFX_PASSWORD (real cert, optional).
#      Without them a self-signed code-signing cert is generated (NOT trusted by Windows).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$(pwd)
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
DIST="$ROOT/dist"; WORK="$ROOT/target/release-work"
rm -rf "$DIST" "$WORK"; mkdir -p "$DIST" "$WORK"

cargo build --release --target x86_64-pc-windows-gnu
cargo build --release
EXE=target/x86_64-pc-windows-gnu/release/voad.exe

# --- certificate ---
if [[ -n "${WINDOWS_PFX_BASE64:-}" ]]; then
  echo "$WINDOWS_PFX_BASE64" | base64 -d > "$WORK/sign.pfx"
  PFXPASS="${WINDOWS_PFX_PASSWORD:-}"
  SIGNED_KIND="trusted-certificate"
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

WV2_DLL=$(find target/x86_64-pc-windows-gnu/release/build -path '*/x64/WebView2Loader.dll' | head -n1 || true)

# portable zip
Z="$WORK/zip"; mkdir -p "$Z"
cp "$WORK/voad.exe" "$Z/voad-portable.exe"; touch "$Z/voad.portable"
[[ -n "$WV2_DLL" && -f "$WV2_DLL" ]] && cp "$WV2_DLL" "$Z/WebView2Loader.dll"
cp README.md LICENSE "$Z/"; [[ -f "$DIST/voad-codesign-public.cer" ]] && cp "$DIST/voad-codesign-public.cer" "$Z/"
(cd "$Z" && zip -qr "$DIST/voad-v$VER-windows-x64-portable.zip" .)

# installer
NSIS_EXTRA=()
[[ -n "$WV2_DLL" && -f "$WV2_DLL" ]] && NSIS_EXTRA+=("-DWEBVIEW2DLL=$ROOT/$WV2_DLL")
makensis -V2 -DVERSION="$VER" -DSRCEXE="$WORK/voad.exe" -DROOT="$ROOT" "${NSIS_EXTRA[@]}" \
  -DOUTFILE="$WORK/setup-unsigned.exe" installer/windows/voad.nsi
sign "$WORK/setup-unsigned.exe" "$DIST/voad-v$VER-windows-x64-setup.exe"

# linux
tar -czf "$DIST/voad-v$VER-linux-x64.tar.gz" -C target/release voad -C "$ROOT" README.md LICENSE

# verify
for f in "$DIST/$PORT" "$DIST/voad-v$VER-windows-x64-setup.exe"; do
  osslsigncode verify -in "$f" 2>&1 | grep -E "Signature verification|Hash|Subject" | head -5 || true
done
(cd "$DIST" && sha256sum * > SHA256SUMS.txt)
echo "Signing kind: $SIGNED_KIND"; ls -la "$DIST"
