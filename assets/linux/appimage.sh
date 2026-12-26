#!/bin/sh
# Packs the app into VidHoard.AppImage, a single file that runs on most Linux systems:
#   assets/linux/appimage.sh target/release/vidhoard
# It's a small program that shows the packed folder after it as a folder, and starts AppRun in there.
set -eu
assets=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/app/lib"

cp "$1" "$work/app/AppRun"
cp "$assets/VidHoard.desktop" "$work/app/"
cp "$assets/../icon.png" "$work/app/VidHoard.png"
ln -s VidHoard.png "$work/app/.DirIcon"
cp "$assets/LICENSES.txt" "$work/app/"
# The window needs these for the keyboard, and some desktops don't have them.
for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    cp -L "$(ldconfig -p | sed -n "s|.*$library .*x86-64.* => ||p" | head -n 1)" "$work/app/lib/$library"
done

curl -sSfL --retry 2 -o "$work/start" https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
echo "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  $work/start" | sha256sum --check --quiet
mksquashfs "$work/app" "$work/packed" -root-owned -noappend -quiet -no-progress -comp zstd -Xcompression-level 22 -b 1M
cat "$work/start" "$work/packed" > VidHoard.AppImage
chmod +x VidHoard.AppImage
