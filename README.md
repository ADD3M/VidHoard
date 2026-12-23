# VidHoard

A simple Windows app for saving video and audio from YouTube and many other sites. Paste a link, choose how you want it, and press Download.

![The Video tab, with a box for links and buttons for quality and file type](assets/screenshot.png)

## Download

**[Download VidHoard.exe](../../releases/latest/download/VidHoard.exe)** for Windows 10 or 11. There is nothing to install: just open it. Something not working? [Report a problem](#if-something-goes-wrong).

**The first time you open it**, Windows may say "Windows protected your PC", because the app isn't signed with a paid certificate. Click **More info**, then **Run anyway**.

**The first start takes a minute or two**, because the app fetches the free tools that do the actual work: [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org) and [Deno](https://deno.com). That's a download of about 150 MB, and they take up about 320 MB in the app's own folder, `%LOCALAPPDATA%\VidHoard`. Nothing gets installed on your PC, and any of these tools you already have are used instead.

**Updates:** when a newer version is out, the app tells you and can update itself. Nothing changes until you say so.

## What it can do

- **Video** up to 4K and beyond, as MP4 or MKV, with subtitles in 18 languages.
- **Audio** as MP3, M4A, Opus, FLAC or WAV, with cover art.
- **Just a part:** save one scene or song. Drag the ends of a bar with pictures from the video, and play your choice before you save it.
- **Playlists**, several downloads at once, and pausing and resuming. Videos you've downloaded before are skipped, unless you ask for them again.
- **A library of your downloads**, with each video's picture and creator. Play one, find it in its folder, or delete it, which also moves the file to the Recycle Bin. Unfinished downloads are still there after you close the app, and wait for you to resume them.
- **Your own way of working:** folders, file names, speed limits, dubbed sound, cutting out sponsors, light or dark look, eight colours and four text sizes.
- **Nine languages:** English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, 日本語 and 简体中文.

Every file's name starts with "VidHoard", such as `VidHoard - Me at the zoo.mp4`. You choose what comes after it, and you can rename files as usual.

Please only download things you have the right to save.

## If something goes wrong

If a site stops working, open **Settings → Advanced** and press **Update** next to yt-dlp. Sites change often, and yt-dlp changes with them.

If that doesn't help, tell me about it:

[![Report a problem](assets/report-button.svg)](../../issues/new?body=%2A%2AWhat%20happened%3F%2A%2A%0A%0A%28Please%20describe%20it%20here.%20Any%20language%20is%20fine.%29%0A%0A%2A%2AWhat%20did%20you%20expect%20to%20happen%3F%2A%2A%0A%0A%0A%0A%2A%2ALink%2C%20if%20you%20don%27t%20mind%20sharing%20it%3A%2A%2A%0A%0A%0A%0A%2A%2AVidHoard%20version%2A%2A%20%28shown%20in%20Settings%29%3A%0A%0A%2A%2AWindows%20version%2A%2A%20%2810%20or%2011%29%3A%0A)

The button opens a page with a few short questions. You need a free GitHub account, and anyone can read what you send.

You can also press **Report a problem** in the app, under **Settings → Advanced**. That one fills in the versions for you, and nothing is sent until you press the button on the page.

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
