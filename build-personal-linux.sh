#!/usr/bin/env bash
# Linux x64 deb of the personal-lite (GPUI) build. Run inside WSL Ubuntu:
#   wsl -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh
# The Windows checkout is CRLF (core.autocrlf), so the build runs on an LF clone of
# HEAD plus the uncommitted and untracked files, renormalized through git.
set -euo pipefail

REPO=$(cd "$(dirname "$0")" && pwd)
W=${W:-$HOME/rustdesk-cross-work}
FEATURES=personal-lite,hwcodec,unix-file-copy-paste,drm,drm-wake
export CARGO_HOME=$W/cargo RUSTUP_HOME=$W/rustup VCPKG_ROOT=$W/vcpkg-linux
export PATH=$W/cargo/bin:$PATH
# GPUI's Linux dependencies (oo7) need Rust 1.95+; the Windows build uses stable too.
export RUSTUP_TOOLCHAIN=stable

JOB=$(mktemp -d "$W/personal-build.XXXXXXXX")
OUTPUT_JOB=
cleanup() {
    cd "$REPO"
    rm -rf -- "$JOB"
    if [ -n "$OUTPUT_JOB" ]; then
        rm -rf -- "$OUTPUT_JOB"
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
OUTPUT_JOB=$(mktemp -d "$REPO/build/.personal-linux.XXXXXXXX")
export CARGO_TARGET_DIR=$OUTPUT_JOB/target
SRC=$JOB/source

g() { git -c safe.directory='*' -c core.autocrlf=true -C "$REPO" "$@"; }
git -c safe.directory='*' clone -q --no-checkout "$REPO" "$SRC"
git -C "$SRC" config core.autocrlf false
git -C "$SRC" checkout -q "$(g rev-parse HEAD)"
git -c safe.directory='*' clone -q --no-checkout "$REPO/.git/modules/libs/hbb_common" "$SRC/libs/hbb_common"
git -C "$SRC/libs/hbb_common" checkout -q "$(g rev-parse HEAD:libs/hbb_common)"
g ls-files -z -m -o --exclude-standard -- . ':!.workbuddy' ':!libs/portable/app_metadata.toml' |
    while IFS= read -r -d '' f; do
        if [ -e "$REPO/$f" ]; then
            mkdir -p "$SRC/$(dirname "$f")" && cp "$REPO/$f" "$SRC/$f"
        else
            rm -f "$SRC/$f"
        fi
    done
git -C "$SRC" -c core.autocrlf=input add -A
git -C "$SRC" checkout-index -f -a

cd "$SRC"
cargo build --locked --release --features "$FEATURES" --bin rustdesk
BUNDLE=personal-linux-bundle
rm -rf "$BUNDLE" && mkdir "$BUNDLE"
cp "$CARGO_TARGET_DIR/release/rustdesk" "$BUNDLE/rustdesk"
strip "$BUNDLE/rustdesk"
python3 build.py --package "$BUNDLE" --drm

DEB=$(ls rustdesk-unattended-wayland-*.deb)
STAGE=$JOB/deb
dpkg-deb -R "$DEB" "$STAGE"
# Same package name as the stock deb; a higher version makes apt upgrade instead of skipping.
sed -i "s/^Version: .*/&+hb2cpc.$(date +%Y%m%d%H%M)/" "$STAGE/DEBIAN/control"
sed -i 's/^Name=RustDesk$/Name=Hb2cpcDesk/' "$STAGE/usr/share/applications/rustdesk.desktop"
cp res/personal/icon.png "$STAGE/usr/share/icons/hicolor/256x256/apps/rustdesk.png"
rm -f "$STAGE/usr/share/icons/hicolor/scalable/apps/rustdesk.svg"
(cd "$STAGE" && find . -path ./DEBIAN -prune -o -type f -printf '%P\0' | xargs -0 md5sum > DEBIAN/md5sums)
mkdir -p "$REPO/build/personal"
NAME=Hb2cpcDesk-linux-x64-$(tr -d '[:space:]' < res/personal/version.txt).deb
OUT=$REPO/build/personal/$NAME
dpkg-deb --root-owner-group -b "$STAGE" "$OUTPUT_JOB/$NAME"
dpkg-deb --info "$OUTPUT_JOB/$NAME" >/dev/null
mv -fT -- "$OUTPUT_JOB/$NAME" "$OUT"
# An older package beside the new one is easily mistaken for it.
find "$REPO/build/personal" -maxdepth 1 -type f -name 'Hb2cpcDesk-linux-x64*.deb' ! -name "$NAME" -delete
echo "Linux deb: $OUT"
