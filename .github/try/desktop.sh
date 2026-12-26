# Temporary. Starts a real desktop on an invisible screen, and uses the app in it. $1 is gnome or kde.
export T=$PWD/.github/try O=$HOME/out; mkdir -p $O; W=$HOME/work-try; mkdir -p $W/web; cd $W
sudo loginctl enable-linger $USER; sleep 2
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export XDG_SESSION_TYPE=wayland LANG=C.UTF-8 WAYLAND_DISPLAY=wayland-try QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1
ls -la $XDG_RUNTIME_DIR | head -20
say() { echo; echo "## $*"; }
ui() { timeout 60 python3 $T/ui.py "$@"; }
ffmpeg -v error -f lavfi -i testsrc2=s=1280x720:r=30:d=12 -f lavfi -i sine=440:d=12 -c:v libx264 -pix_fmt yuv420p -c:a aac 'web/A test, 50% & more.mp4'
(cd web && exec python3 $T/server.py >/dev/null 2>&1) &
if [ $1 = gnome ]; then
  export XDG_CURRENT_DESKTOP=ubuntu:GNOME
  systemd-run --user --unit=shell --setenv=XDG_CURRENT_DESKTOP=$XDG_CURRENT_DESKTOP --setenv=XDG_SESSION_TYPE=wayland --setenv=LANG=C.UTF-8 gnome-shell --headless --wayland --wayland-display=$WAYLAND_DISPLAY --virtual-monitor 1280x900 --unsafe-mode
  shot() { gdbus call --session --dest org.gnome.Shell.Screenshot --object-path /org/gnome/Shell/Screenshot --method org.gnome.Shell.Screenshot.Screenshot false false $O/$1.png > /dev/null; }
else
  export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 KDE_FULL_SESSION=true
  systemd-run --user --unit=shell --setenv=KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 --setenv=XDG_CURRENT_DESKTOP=KDE --setenv=KDE_SESSION_VERSION=6 --setenv=LANG=C.UTF-8 kwin_wayland --virtual --width 1280 --height 900 --xwayland --no-lockscreen --socket $WAYLAND_DISPLAY
  shot() { timeout 20 python3 $T/kshot.py $O/$1.png 2>&1 | tail -1; }
fi
for i in $(seq 30); do [ -S $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY ] && break; sleep 0.5; done; sleep 4
export DISPLAY=$(journalctl --user -u shell -o cat | grep -oE "(display|X11|Xwayland).*:[0-9]+" | grep -oE ":[0-9]+" | tail -1); DISPLAY=${DISPLAY:-:0}
export XAUTHORITY=$(ls $XDG_RUNTIME_DIR/.mutter-Xwaylandauth.* $XDG_RUNTIME_DIR/xauth_* 2>/dev/null | head -1); echo "XAUTHORITY=$XAUTHORITY"
hands() { [ -p $W/hands ] && echo "$*" > $W/hands; }
[ $1 = gnome ] && { mkfifo $W/hands; python3 $T/input.py $W/hands > $O/input.log 2>&1 & sleep 1.5; hands key 1; sleep 1; }
dbus-update-activation-environment --systemd XAUTHORITY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE WAYLAND_DISPLAY DISPLAY LANG KDE_SESSION_VERSION KDE_FULL_SESSION QT_LINUX_ACCESSIBILITY_ALWAYS_ON 2>&1
mkdir -p ~/.config/systemd/user; printf '[Unit]\nBindsTo=graphical-session.target\nBefore=graphical-session.target\n' > ~/.config/systemd/user/try.target; systemctl --user daemon-reload; systemctl --user start try.target
[ $1 = kde ] && { systemd-run --user --unit=plasma plasmashell; sleep 5; }
systemctl --user restart pipewire pipewire-pulse wireplumber 2>&1 | tail -1
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>'
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status ScreenReaderEnabled '<true>'
say desktop; journalctl --user -u shell -o cat | tail -12; echo "DISPLAY=$DISPLAY"; systemctl --user is-active graphical-session.target pipewire-pulse wireplumber; pactl info | grep -E "Server Name|Default Sink"
# What people's own video player would be.
mkdir -p ~/.local/share/applications; printf '#!/bin/sh\necho "OPEN $*" >> %s/opened.log\n' $O > $W/player; chmod +x $W/player
printf '[Desktop Entry]\nType=Application\nName=Player\nExec=%s %%U\nMimeType=video/mp4;\n' $W/player > ~/.local/share/applications/player.desktop; update-desktop-database ~/.local/share/applications 2>/dev/null; xdg-mime default player.desktop video/mp4
mkdir -p ~/Downloads/Films
curl -sSfL -o VidHoard.AppImage ${APP_URL:-https://github.com/ADD3M/VidHoard/releases/latest/download/VidHoard.AppImage}; [ -f $HOME/new/VidHoard.AppImage ] && cp $HOME/new/VidHoard.AppImage .; chmod +x VidHoard.AppImage
D=$HOME/.local/share/vidhoard; LINK='http://127.0.0.1:8000/A%20test,%2050%25%20&%20more.mp4'
say start; ./VidHoard.AppImage > $O/app.log 2>&1 & 
ui wait Paste 25; for i in $(seq 90); do [ -x $D/tools/deno/deno ] && break; sleep 1; done; echo "tools after $i s"; sleep 6; shot 1-start; ui names | head -70
say clipboard; printf %s "$LINK" | timeout 5 wl-copy; sleep 1; ui press Paste; sleep 1.5; shot 2-pasted; ui names | grep -E "^(text|entry|edit)|no text"
wayland-info 2>/dev/null | grep -oE "(ext|zwlr)_data_control_manager[a-z0-9_]*|xdg_toplevel_icon_manager_v1" | sort -u
say folder; ui press "Change…"; sleep 6; shot 3-folder; ui apps
ui press Audio; sleep 2; ui wait "Download audio" 4 && echo "ANSWERS while the picker is open" || echo "FROZEN while the picker is open"
busctl --user list | grep -iE "portal" | cut -c1-90; pgrep -a zenity
for a in portal nautilus zenity; do echo "-- $a"; ui @$a names | head -40; done
for a in portal nautilus zenity; do for b in Select Open Choose "Select Folder"; do ui @$a press "$b" 1 | grep press; done; done; sleep 2; shot 3b-picked; ui press Video; sleep 1
say part; ui press "Save only a part"; sleep 10; shot 4-part
parecord -d @DEFAULT_MONITOR@ --file-format=wav $W/heard.wav & R=$!; sleep 1; ui press "Play this part"; sleep 5; shot 5-playing; kill $R; ui press "Stop" 1; ui press "Save only a part"
ffmpeg -hide_banner -i $W/heard.wav -af volumedetect -f null - 2>&1 | grep -E "mean|max"
say download; ui press Download; sleep 6; ui press Downloads; sleep 2; shot 6-downloads; ls ~/Downloads; ui names | sed -n '/Settings/,$p' | head -30
ui press Play; sleep 3; cat $O/opened.log; ui press "Show in folder"; sleep 6; shot 7-shown; pgrep -a "nautilus|dolphin"
pkill nautilus; pkill dolphin
say second; timeout 15 ./VidHoard.AppImage; echo "second start: $?"; shot 8-second
say delete; ui press Delete; sleep 3; ls ~/Downloads; ls ~/.local/share/Trash/files; shot 9-deleted
say keyboard; ui press Video; hands click 640 330; sleep 1; hands key 29 30; sleep 0.5; hands type "https://example.com/typed"; sleep 2; shot 10-typed; ui names | grep -E "typed"
hands key 29 30; sleep 0.5; printf %s "https://example.com/pasted" | timeout 5 wl-copy; sleep 1; hands click 640 330; sleep 0.5; hands key 29 30; sleep 0.3; hands key 29 47; sleep 1; ui names | grep -E "pasted"; shot 11-ctrl-v
say languages; ui press Settings; ui press "Appearance" 2; shot 12-settings; ui names | sed -n '/Settings/,$p' | head -20
say processor; top -b -d 4 -n 2 -p $(pgrep -x AppRun | head -1) | tail -1 | awk '{print $9 "%  " $6}'
say log; cat $D/logs/*.log; echo; cat $O/app.log | grep -v "^$" | tail -15
