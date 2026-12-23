# VidHoard

A simple Windows app for saving video and audio from YouTube and many other sites. Paste a link, choose how you want it, and press Download.

![The Video tab, with a box for links and buttons for quality and file type](assets/screenshot.png)

## Download

**[Download VidHoard.exe](../../releases/latest/download/VidHoard.exe)** for Windows 10 or 11. There is nothing to install: just open it.

**The first time you open it**, Windows may say "Windows protected your PC", because the app isn't signed with a paid certificate. Click **More info**, then **Run anyway**.

**The first start takes a minute or two**, because the app fetches the free tools that do the actual work: [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org) and [Deno](https://deno.com). That's a download of about 150 MB, and they take up about 320 MB in the app's own folder, `%LOCALAPPDATA%\VidHoard`. Nothing gets installed on your PC, and any of these tools you already have are used instead.

## What it can do

- **Video** up to 4K and beyond, as MP4 or MKV, with subtitles in 18 languages.
- **Audio** as MP3, M4A, Opus, FLAC or WAV, with cover art.
- **Playlists**, several downloads at once, and picking up where a stopped download left off.
- **Your own way of working:** folders, file names, speed limits, dubbed sound, cutting out sponsors, light or dark look, eight colours and four text sizes.
- **Nine languages:** English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, 日本語 and 简体中文.

Please only download things you have the right to save.

## If something goes wrong

If a site stops working, open **Settings → Advanced** and press **Update** next to yt-dlp. Sites change often, and yt-dlp changes with them.

## Fixing a translation

All the text is in [`src/languages.txt`](src/languages.txt), with each English phrase followed by its translations. Corrections from native speakers are very welcome.

## Building it yourself

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```sh
cargo build --release   # makes target\release\vidhoard.exe
cargo test              # add "-- --include-ignored" to also do real downloads
```

## Licence

[MIT](LICENSE). VidHoard is a separate project from [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org).
