# Temporary. Whether the tools arrive on other systems, as their smallest version comes.
one() { docker run --rm -v $PWD/VidHoard.AppImage:/VidHoard.AppImage:ro -e APPIMAGE_EXTRACT_AND_RUN=1 -e LANG=C.UTF-8 $1 sh -c "($2) >/dev/null 2>&1; "'
    for p in tar xz sha256sum gio dbus-send xdg-open zenity; do command -v $p >/dev/null || echo "without $p"; done
    Xvfb :5 -screen 0 1280x900x24 >/dev/null 2>&1 & sleep 2; export DISPLAY=:5; /VidHoard.AppImage > /tmp/log 2>&1 &
    n=0; until grep -qs "Deno" /root/.local/share/vidhoard/logs/VidHoard.log || [ $n = 70 ]; do sleep 1; n=$((n+1)); done; sleep 2; cat /root/.local/share/vidhoard/logs/VidHoard.log' > $HOME/out/$3.txt 2>&1; }
mkdir -p $HOME/out; curl -sSfLO https://github.com/ADD3M/VidHoard/releases/latest/download/VidHoard.AppImage; chmod +x VidHoard.AppImage
D='apt-get update; apt-get install -y --no-install-recommends xvfb libgl1-mesa-dri libegl1 mesa-vulkan-drivers libxcursor1 libxi6 libxrandr2 libx11-xcb1'
one fedora:latest 'dnf install -y xorg-x11-server-Xvfb alsa-lib mesa-dri-drivers mesa-libEGL mesa-vulkan-drivers libXcursor libXi libXrandr libX11-xcb' fedora &
one debian:12 "$D libasound2" debian12 &
one debian:13 "$D libasound2t64" debian13 &
one linuxmintd/mint22-amd64 "$D libasound2t64" mint22 &
one archlinux:latest 'pacman -Syu --noconfirm xorg-server-xvfb alsa-lib mesa vulkan-swrast libxcursor libxi libxrandr fontconfig' arch &
one opensuse/tumbleweed 'zypper -n install xorg-x11-server-Xvfb libasound2 Mesa-dri Mesa-libEGL1 libvulkan_lvp libXcursor1 libXi6 libXrandr2 libX11-xcb1' opensuse &
wait; tail -n 30 $HOME/out/*.txt
