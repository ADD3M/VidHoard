# VidHoard

A simple app for Windows and Linux that saves video and audio from YouTube and many other sites. Paste a link, choose how you want it, and press Download.

**Jump to:** [Download](#download) · [First start](#the-first-start) · [Updates](#updates) · [What it can do](#what-it-can-do) · [If something goes wrong](#if-something-goes-wrong) · [Fixing a translation](#fixing-a-translation) · [Licence](#licence)

![The Video tab, with a link in the box and buttons for quality and file type](assets/screenshot.png)

## Download

There is nothing to install: just download the file and open it.

| | Download | Works on |
|---|---|---|
| **Windows** | **[VidHoard.exe](../../releases/latest/download/VidHoard.exe)** | Windows 10 or 11 |
| **Linux** | **[VidHoard.AppImage](../../releases/latest/download/VidHoard.AppImage)** | Ubuntu 22.04, Debian 12, Fedora and other systems from 2022 or later, with an Intel or AMD processor |

### Opening it on Windows

The first time, Windows may say "Windows protected your PC", because the app isn't signed with a paid certificate. Click **More info**, then **Run anyway**.

### Opening it on Linux

You have to allow the file to run once:

1. Right-click the file and open **Properties**.
2. Turn on **Executable as Program**. Some desktops call it something similar.
3. Open the file.

### The first start

The first start takes a minute or two, because the app fetches the free tools that do the actual work: [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org) and [Deno](https://deno.com). That's a download of about 160 MB.

Nothing gets installed on your PC. The tools stay in the app's own folder, and any you already have are used instead.

| | Space they take up | Folder |
|---|---|---|
| **Windows** | about 320 MB | `%LOCALAPPDATA%\VidHoard` |
| **Linux** | about 560 MB | `~/.local/share/vidhoard` |

### Updates

When a newer version is out, the app tells you and can update itself. Nothing changes until you say so, and your settings are kept.

Versions 1.1.0 and older can't do this yet. If you have one of those, download the app once more.

## What it can do

- **Video** up to 4K and beyond, as MP4 or MKV, with subtitles in 18 languages.
- **Audio** as MP3, M4A, Opus, FLAC or WAV, with cover art.
- **Playlists**, several downloads at once, and pausing and resuming. Videos you've downloaded before are skipped, unless you ask for them again.
- **Your own way of working:** folders, file names, speed limits, dubbed sound, cutting out sponsors, light or dark look, eight colours and four text sizes.
- **Nine languages:** English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, 日本語 and 简体中文.

Please only download things you have the right to save.

### Save only a part

Save just one scene or song. Paste a link, turn on **Save only a part**, and drag the ends of the bar. You can play your choice before you save it.

![Saving only a part: a preview of a boat on a lake at sunset, and a bar of small pictures with the chosen 41 seconds marked](assets/screenshot-part.png)

### A library of your downloads

Each download is shown with its picture and creator. You can play it, find it in its folder, or delete it, which also moves the file to the Recycle Bin (or the bin on Linux). Unfinished downloads are still there after you close the app, and wait for you to resume them.

![The Downloads tab, with one video downloading and three saved ones, each with its picture, title and creator](assets/screenshot-downloads.png)

### File names

Every file's name starts with "VidHoard", such as `VidHoard - Me at the zoo.mp4`. You choose what comes after it, and you can rename files as usual.

## If something goes wrong

### A site stopped working

Open **Settings → Advanced** and press **Update** next to yt-dlp. Sites change often, and yt-dlp changes with them.

### Report a problem

If that doesn't help, tell me about it:

[![Report a problem](assets/report-button.svg)](../../issues/new?body=%2A%2AWhat%20happened%3F%2A%2A%0A%0A%28Please%20describe%20it%20here.%20Any%20language%20is%20fine.%29%0A%0A%2A%2AWhat%20did%20you%20expect%20to%20happen%3F%2A%2A%0A%0A%0A%0A%2A%2ALink%2C%20if%20you%20don%27t%20mind%20sharing%20it%3A%2A%2A%0A%0A%0A%0A%2A%2ALog%2C%20if%20you%20can%2A%2A%20%28in%20VidHoard%2C%20Settings%20%E2%86%92%20Advanced%20%E2%86%92%20Show%20the%20log.%20Drag%20VidHoard.log%20here%29%3A%0A%0A%0A%0A%2A%2AVidHoard%20version%2A%2A%20%28at%20the%20bottom%20left%20of%20the%20app%29%3A%0A%0A%2A%2AWindows%20or%20Linux%20version%2A%2A%3A%0A)

The button opens a page with a few short questions. You need a free GitHub account, and anyone can read what you send.

You can also press **Report a problem** in the app, under **Settings → Advanced** or below a download that failed. That one fills in the versions for you, and nothing is sent until you press the button on the page.

### Add the log

VidHoard keeps a log of what it did and what went wrong, which helps a lot:

1. Open **Settings → Advanced** and press **Show the log**.
2. Drag `VidHoard.log` onto the page with the questions.

It leaves out full links and your user folder, but an error can show which video it was about, so have a look before you send it. The log never leaves your PC by itself.

## Fixing a translation

All the text is in [`src/languages.txt`](src/languages.txt), with each English phrase followed by its translations. Corrections from native speakers are very welcome.

## Licence

[MIT](LICENSE). VidHoard is a separate project from [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org).
