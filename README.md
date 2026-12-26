# VidHoard

A simple app for Windows and Linux that saves video and audio from YouTube and many other sites. Paste a link, choose how you want it, and press Download.

![The Video tab, with a link in the box and buttons for quality and file type](assets/screenshot.png)

## Download

**[Download VidHoard.exe](../../releases/latest/download/VidHoard.exe)** for Windows 10 or 11. There is nothing to install: just open it.

**[Download VidHoard.AppImage](../../releases/latest/download/VidHoard.AppImage)** for Linux, on a PC with an Intel or AMD processor. It's for Ubuntu 22.04, Debian 12, Fedora and other systems from 2022 or later. There is nothing to install here either, but you have to allow it to run once: right-click the file, open **Properties** and turn on **Executable as Program** (some desktops call it something similar). Then open it.

Something not working? [Report a problem](#if-something-goes-wrong).

**The first time you open it on Windows**, it may say "Windows protected your PC", because the app isn't signed with a paid certificate. Click **More info**, then **Run anyway**.

**The first start takes a minute or two**, because the app fetches the free tools that do the actual work: [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org) and [Deno](https://deno.com). That's a download of about 160 MB, and they take up about 320 MB in the app's own folder, `%LOCALAPPDATA%\VidHoard`. On Linux it's about 560 MB, in `~/.local/share/vidhoard`. Nothing gets installed on your PC, and any of these tools you already have are used instead.

**Updates:** when a newer version is out, the app tells you and can update itself. Nothing changes until you say so. Versions 1.1.0 and older can't do this yet, so download the app once more if you have one of those. Your settings are kept.

## What it can do

- **Video** up to 4K and beyond, as MP4 or MKV, with subtitles in 18 languages.
- **Audio** as MP3, M4A, Opus, FLAC or WAV, with cover art.
- **Just a part:** save one scene or song. Paste a link, turn on **Save only a part**, and drag the ends of the bar. You can play your choice before you save it.
- **Playlists**, several downloads at once, and pausing and resuming. Videos you've downloaded before are skipped, unless you ask for them again.
- **A library of your downloads**, with each video's picture and creator. Play one, find it in its folder, or delete it, which also moves the file to the Recycle Bin (or the bin on Linux). Unfinished downloads are still there after you close the app, and wait for you to resume them.
- **Your own way of working:** folders, file names, speed limits, dubbed sound, cutting out sponsors, light or dark look, eight colours and four text sizes.
- **Nine languages:** English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, 日本語 and 简体中文.

![Saving only a part: a preview of a boat on a lake at sunset, and a bar of small pictures with the chosen 41 seconds marked](assets/screenshot-part.png)

![The Downloads tab, with one video downloading and three saved ones, each with its picture, title and creator](assets/screenshot-downloads.png)

Every file's name starts with "VidHoard", such as `VidHoard - Me at the zoo.mp4`. You choose what comes after it, and you can rename files as usual.

Please only download things you have the right to save.

## If something goes wrong

If a site stops working, open **Settings → Advanced** and press **Update** next to yt-dlp. Sites change often, and yt-dlp changes with them.

If that doesn't help, tell me about it:

[![Report a problem](assets/report-button.svg)](../../issues/new?body=%2A%2AWhat%20happened%3F%2A%2A%0A%0A%28Please%20describe%20it%20here.%20Any%20language%20is%20fine.%29%0A%0A%2A%2AWhat%20did%20you%20expect%20to%20happen%3F%2A%2A%0A%0A%0A%0A%2A%2ALink%2C%20if%20you%20don%27t%20mind%20sharing%20it%3A%2A%2A%0A%0A%0A%0A%2A%2ALog%2C%20if%20you%20can%2A%2A%20%28in%20VidHoard%2C%20Settings%20%E2%86%92%20Advanced%20%E2%86%92%20Show%20the%20log.%20Drag%20VidHoard.log%20here%29%3A%0A%0A%0A%0A%2A%2AVidHoard%20version%2A%2A%20%28shown%20in%20Settings%29%3A%0A%0A%2A%2AWindows%20or%20Linux%20version%2A%2A%3A%0A)

The button opens a page with a few short questions. You need a free GitHub account, and anyone can read what you send.

VidHoard also keeps a log of what it did and what went wrong, which helps a lot. Open **Settings → Advanced**, press **Show the log** and drag `VidHoard.log` onto that page. It leaves out full links and your user folder, but an error can show which video it was about, so have a look before you send it. The log never leaves your PC by itself.

You can also press **Report a problem** in the app, under **Settings → Advanced** or below a download that failed. That one fills in the versions for you, and nothing is sent until you press the button on the page.

## Fixing a translation

All the text is in [`src/languages.txt`](src/languages.txt), with each English phrase followed by its translations. Corrections from native speakers are very welcome.

## Licence

[MIT](LICENSE). VidHoard is a separate project from [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org).
