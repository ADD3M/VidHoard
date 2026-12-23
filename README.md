# Video Downloader

A simple Windows app for saving video and audio from YouTube and many other sites. Paste a link, choose how you want it, and press Download.

![The Video tab, with a box for links and buttons for quality and file type](assets/screenshot.png)

## Download

**[Download VideoDownloader.exe](../../releases/latest/download/VideoDownloader.exe)** for Windows 10 or 11. There is nothing to install: just open it.

**The first time you open it**, Windows may say "Windows protected your PC", because the app isn't signed with a paid certificate. Click **More info**, then **Run anyway**.

**You also need two free tools**, yt-dlp and FFmpeg, which do the actual downloading and converting. If they're missing, the app tells you. To get both:

1. Open the Start menu, type `Terminal` and press Enter.
2. Paste `winget install yt-dlp.yt-dlp` and press Enter.
3. When it finishes, close Video Downloader and open it again.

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
cargo build --release   # makes target\release\ytdlp-app.exe
cargo test              # add "-- --include-ignored" to also do real downloads
```

## Licence

[MIT](LICENSE). Video Downloader is a separate project from [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org).
