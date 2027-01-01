#!/usr/bin/env bash
# Run only with a private HOME and a new D-Bus session for each phase.
set -euo pipefail
archive=${1:?Supply the official v1.4.56 Linux archive}
echo "05d64198a04a1478c4e336b82f1854ba868b3d6cecdc25cfc53c9b2a50523478  $archive" | sha256sum -c -
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar xzf "$archive" -C "$work" voad
export HOME="$work/home" XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
mkdir "$HOME"
unset GNOME_KEYRING_CONTROL DBUS_SESSION_BUS_ADDRESS
"$work/voad" --portable doctor
export VOAD_UPGRADE_FIXTURE="$work/voad-data/voad_user.db"
for phase in migrate locked recover; do
    export XDG_RUNTIME_DIR="$work/$phase" VOAD_UPGRADE_PHASE="$phase"
    mkdir -m 700 "$XDG_RUNTIME_DIR"
    dbus-run-session -- bash -e -o pipefail -c '
        printf %s synthetic | gnome-keyring-daemon --unlock --components=secrets
        if [[ $VOAD_UPGRADE_PHASE == locked ]]; then
            gdbus call --session --dest org.freedesktop.secrets --object-path /org/freedesktop/secrets \
                --method org.freedesktop.Secret.Service.Lock "[\"/org/freedesktop/secrets/collection/login\"]" |
                grep -F /org/freedesktop/secrets/collection/login
        fi
        result=$("$1" store::tests::legacy_profile_with_isolated_keyring --ignored --exact)
        grep -F "test result: ok. 1 passed" <<< "$result"
    ' sh "${2:?Supply the compiled VOAD test executable}"
    echo "PASS $phase"
done
