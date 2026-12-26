# Temporary. An older app updates itself to the published one.
T=$PWD/.github/try; O=$HOME/out; unset WAYLAND_DISPLAY; mkdir -p $O "$HOME/My apps ü"; cp VidHoard.AppImage "$HOME/My apps ü/VidHoard.AppImage"; cd "$HOME/My apps ü"; chmod 750 VidHoard.AppImage
export DISPLAY=:9; Xvfb :9 -screen 0 1280x900x24 & sleep 2; openbox & sleep 1
/usr/libexec/at-spi-bus-launcher --launch-immediately & sleep 1
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>'
ui() { timeout 60 python3 $T/ui.py "$@"; }; shot() { import -window root $O/$1.png; }
D=$HOME/.local/share/vidhoard; sha256sum VidHoard.AppImage
./VidHoard.AppImage & ui wait "Update now" 40; shot 1-offered
ui press Settings; ui press Appearance 2; ui press Light 2; sleep 1; shot 2-light; for i in $(seq 60); do [ -x $D/tools/deno/deno ] && break; sleep 1; done; sleep 5
ui press "Update now"; ui wait "Do it now" 40; ls -la; shot 3-ready
old=$(pgrep -x AppRun); ui press "Do it now"; sleep 8; shot 4-new; echo "before $old, now $(pgrep -x AppRun)"
ls -la; sha256sum VidHoard.AppImage; curl -sSfL https://github.com/ADD3M/VidHoard/releases/latest/download/VidHoard.AppImage.sha256
ui names | grep -iE "version|new" | head; ps -eo args | grep -E "mount_" | grep -v grep; mount | grep mount_ ; ls -d /tmp/.mount_*; cat $D/logs/*.log
wmctrl -c VidHoard; sleep 3; pgrep -a AppRun || echo closed; mount | grep mount_; ls -d /tmp/.mount_*
