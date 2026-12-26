# Temporary. The tools the app fetches, with real sites.
O=$HOME/out; mkdir -p $O t; cd t
curl -sSfLO https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux.zip; unzip -q yt-dlp_linux.zip -d y; chmod +x y/yt-dlp_linux; Y=$PWD/y/yt-dlp_linux
curl -sSfLO https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip; unzip -q deno-*.zip; export PATH=$PWD:$PATH; $Y --version
try() { r=$(timeout 60 $Y --simulate --no-warnings --playlist-items 1 --print "%(extractor)s %(duration)s %(format_id)s" -- "$1" 2>&1 | tail -1 | cut -c1-170); echo "$1 => $r"; }
for u in https://www.youtube.com/watch?v=jNQXAC9IVRw https://www.youtube.com/watch?v=aqz-KE-bpKQ https://archive.org/details/BigBuckBunny_124 https://commons.wikimedia.org/wiki/File:Big_Buck_Bunny_4K.webm https://vimeo.com/1084537 https://www.dailymotion.com/video/x5kesuj https://soundcloud.com/forss/flickermood https://www.ted.com/talks/ken_robinson_says_schools_kill_creativity https://media.ccc.de/v/36c3-10652-bahnmining_-_punktlichkeit_ist_eine_zier; do try "$u" & done; wait
