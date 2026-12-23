# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

VidHoard: a Windows-only desktop GUI for yt-dlp, written in Rust with egui/eframe. The owner asked for three things, and every change should keep them true: it looks good, it works reliably, and its wording is easy to read. Interface text is plain English with no jargon ("Joining picture and sound…", not "Muxing"), and nearly every option has a one-line explanation. Spelling is British ("Colours"). The app is translated into eight other languages, so every new phrase needs translating too.

It needs yt-dlp, FFmpeg and Deno (which yt-dlp runs for YouTube). None is bundled. On startup the app looks for them and fetches whichever are missing.

Every file name starts with `VidHoard - `. The owner decided this and that it can't be turned off, so don't add a switch for it.

## Commands

```sh
cargo run                                   # debug build, opens a console window too
cargo build --release                       # target\release\vidhoard.exe, no console window
cargo fmt && cargo clippy --all-targets     # both are currently clean
cargo test                                  # fast, offline: logic tests and a click-through UI test
cargo test tabs_open                        # one test, by part of its name
cargo test -- --include-ignored             # also the live tests (under a minute)
cargo test real_downloads -- --ignored --nocapture   # one live test, printing each result
```

The live tests need the internet. `programs_are_fetched_and_run` and `a_running_program_is_replaced` need nothing else, and GitHub runs them on every build, together with `files_go_to_the_recycle_bin`. `real_downloads` and `cancelling_stops_everything_and_retrying_continues` need yt-dlp and FFmpeg on the PATH and download real YouTube videos, which GitHub's machines and most cloud machines can't reach. They use `%TEMP%\vidhoard-*` and delete that folder only if they pass. Run them after any change to `arguments`, `read_line`, `start` or `cancel`: the offline tests check the arguments' text, not whether yt-dlp accepts them.

### From Linux

The code is Windows-only, but it can be compiled and tested on Linux:

```sh
rustup target add x86_64-pc-windows-gnu      # also needs gcc-mingw-w64-x86-64 and wine64
cargo clippy --all-targets --target x86_64-pc-windows-gnu
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=<wine script> cargo test --target x86_64-pc-windows-gnu
```

- If Wine crashes straight away, start it with a clean environment. The script can be `exec env -i HOME=$HOME PATH=$PATH /usr/lib/wine/wine64 "$@"`.
- The UI test needs `segoeui.ttf`, `seguisb.ttf` and `segmdl2.ttf` in Wine's `C:\Windows\Fonts`. Any fonts will do, as long as the last one has the icons' characters.
- Wine has no `curl` or `tar`, so test fetching and updating on Windows or GitHub.

## Architecture

- `src/download.rs`: everything about yt-dlp. `Settings`, building arguments, running the process, parsing its output, explaining errors. It draws nothing.
- `src/tools.rs`: fetches yt-dlp, FFmpeg and Deno, and finds the newest version of anything on GitHub. It draws nothing.
- `src/github.rs`: the app's own GitHub page: replacing the app with a newer version, and problem reports. It draws nothing.
- `src/clip.rs`: looks at a video before it's downloaded, for the "Save only a part" bar: its length, pictures and playing the part. It draws nothing. The bar itself is `look::range_bar`.
- `src/pictures.rs`: the small pictures on the Downloads tab. It draws nothing.
- `src/recycle.rs`: moves files to the Recycle Bin.
- `src/one_window.rs`: keeps the app from being open twice, with a locked file in `%LOCALAPPDATA%\VidHoard`. A second start brings the first window to the front, which it finds by title and winit's window class.
- `src/look.rs`: palette, fonts, window icon and reusable widgets. It knows nothing about downloads.
- `src/languages.rs` and `src/languages.txt`: the app's own language. `t("English phrase")` looks up the translation.
- `src/main.rs`: `App`, the four tabs, the five settings sections, the queue, and the tables of choices shown in pickers.
- `build.rs`: puts `assets/icon.ico` and the version details into the `.exe`. The window icon is `assets/icon.png`.
- `.cargo/config.toml`: builds Microsoft's C runtime into the app. Without it, the app won't start on PCs that lack `VCRUNTIME140.dll`.

### Life of a download

1. `App::add_links` runs `parse_links`. If any link is bad, nothing is queued. Otherwise each link becomes a `Job` with a `Request`: the link, video or audio, an optional `Part`, and **its own copy of `Settings`**, so later changes affect only new downloads.
2. `App::start_waiting_jobs` runs from `eframe::App::logic`, not `ui`, because `logic` still runs while the window is hidden or minimised. It starts nothing until the tools have been found or fetched, or while a tool is being updated or is about to be.
3. `Job::start` spawns yt-dlp plus two threads, one each for stdout and stderr. They write to `Arc<Mutex<State>>` and call `request_repaint`, which triggers `logic` again and so starts the next job.
4. `State::finish` picks the final status. A non-zero exit is `Failed` even if some playlist items were saved. Success with no download progress means "Already in your folder", or "You've downloaded this before" if yt-dlp skipped it. Both set `had_already`, which shows "Download it again".
5. Pausing ends yt-dlp just as cancelling does. Resuming is a `retry`, and yt-dlp continues from the partial file.

### The Downloads tab is a library

- **One entry is one file.** `App::sort_out` runs before every frame. It gives each video of a playlist its own entry (`Job::take_saved`), drops a playlist that has nothing left to tell, keeps only the newest entry for a file, and removes entries whose files were deleted.
- "Delete" removes the entry and moves its files to the Recycle Bin. The owner asked for this. "Clear finished" only empties the list, and asks first.
- `Job::own_files` decides what is deleted: the saved file, a video's `.srt` files, and what an unfinished download was writing (`State::unfinished`). Never a folder, a pattern, or anything another entry has. `deleting_only_touches_its_own_files` guards this, so extend it with any change.
- `recycle` runs on its own thread, because Windows asks first on drives without a Recycle Bin. If the file is still there afterwards, the entry stays and says so. Tests replace `App::delete`.
- `State::missing` means the file is gone. Its place is remembered, because it may be on a drive that comes back. `check_files` looks again whenever the tab or the window comes to the front.
- Deleting doesn't take a video off yt-dlp's list of earlier downloads, so a playlist doesn't bring it back. Adding its link again offers "Download it again".
- FFmpeg makes the pictures from the site's thumbnail, or from the saved file, and keeps them in `%LOCALAPPDATA%\VidHoard\pictures`. Only entries on screen get one. `keep_only` deletes those nobody needs.
- YouTube lists many thumbnails that don't exist, and the biggest are the likeliest to be missing. `best_thumbnails` therefore starts with those of a known size.
- Entries far out of sight aren't drawn. Their height is remembered instead.

### Kept between starts

eframe saves two separate things: the settings, and `Memory` under the key `memory`, with the download list, the last copied link offered and the updates the user said "Not now" to. If `Memory` can't be read, the settings are still safe.

- Unfinished jobs come back as `Paused`. Nothing starts downloading by itself.
- All unfinished jobs are kept, but old finished ones are dropped (`REMEMBERED_JOBS`).
- `State` skips the fields that only make sense while yt-dlp runs.
- yt-dlp keeps its own lists of earlier downloads (`--download-archive`), next to the settings: `downloaded-video.txt` and `downloaded-audio.txt`. They are separate so that having the video doesn't stop someone getting the sound. Tests pass no folder for them, so they never touch the user's lists.
- "Download it again" sets `Request::again`, which leaves the list out and overwrites the file.

### Saving part of a video

- FFmpeg does the downloading. Its progress is on stderr, in lines ending with `\r`, and `State::read_ffmpeg` reads it. That's why `for_each_line` splits on both `\r` and `\n`.
- Subtitles, sponsors and chapters are left out, because their times are those of the whole video.
- Video is re-encoded (`--force-keyframes-at-cuts`), so it starts exactly where asked.
- The times are added to the file name, and the earlier-downloads list isn't used. Otherwise a part could be mistaken for the whole video.

### The yt-dlp output protocol

`arguments` makes yt-dlp print lines the app defines, and `State::read_line` parses them. **The two must change together**, since fields are matched by position:

| Line | Fields |
|---|---|
| `@item` | playlist index, playlist count, title |
| `@down` | bytes done, total bytes, speed, seconds left, video codec (`none` means it's the sound) |
| `@step` | name of the post-processor now running |
| `@about` | JSON with the creator, the video's own page and its thumbnails |
| `@file` | final path of a saved file |

Missing values arrive as empty text. The title is last because it may itself contain `|`. `State::unfinished` also relies on yt-dlp's own `[download] Destination:` and `Writing video thumbnail` lines. `--print` makes yt-dlp quiet, which is why `--progress` and `--no-quiet` are passed as well. `--no-quiet` also lets through yt-dlp's own messages. `read_line` ignores all but those two and the one saying a video "has already been recorded in the archive".

### Settings are yt-dlp values

Picker settings store the exact text yt-dlp expects (`"res:1080"`, `"192K"`, `"5M"`, a whole file name template). The `Choices` tables at the top of `main.rs` pair each value with the words shown. Adding a choice is often just one table row.

The settings are in `%APPDATA%\VidHoard\data\app.ron`:

- That folder comes from `APP_NAME`, so renaming the app loses everyone's settings.
- An empty `file_name` means the user's own pattern, `custom_file_name`, is used. An empty `language` means the same as Windows.
- New fields are safe thanks to `#[serde(default)]`. Changing an existing field's *type* makes the settings unreadable and resets them all.
- If you remove a choice, people who had picked it keep the old value, and the dropdown shows it as raw text.

### Fetching the tools

1. `App::check_tools` runs each tool to get its version. For any that don't run, `tools::fetch` downloads the official build, checks it against the published checksum and unpacks it into `%LOCALAPPDATA%\VidHoard\tools\<name>`.
2. Work happens in `<name>.part`, which is renamed at the end, so closing the app halfway leaves nothing half-installed. An older copy steps aside to `<name>.old` and comes back if something goes wrong.
3. `tools::add_to_path` puts those folders first on the app's own PATH at the start of `main`. Everything else just runs `yt-dlp` by name, and yt-dlp finds FFmpeg and Deno the same way.

- The work is done by `curl`, `tar` and `certutil` from `System32`, which saves three libraries. They run inside the folder with bare file names, because some can't read paths in every alphabet.
- `BUSY` lets only one fetch or question to GitHub happen at a time, because `RUNNING` holds the one program that closing the app has to end.
- To see the tools being fetched again, run the app with `LOCALAPPDATA` set to a scratch folder and `PATH` set to just `System32`. The settings stay the user's own.

### Updates

1. On start (unless turned off) and with the button in Settings, `Updates::find` compares versions with the address GitHub's `/releases/latest` leads to. That needs no API, so there's no limit on asking. It looks at the app, and at yt-dlp and Deno if the app fetched them. Deno alone isn't worth a notice, and FFmpeg's builds have no version to compare.
2. `update_notice` shows the result above every page. "Not now" hides those versions until newer ones appear. A check on start that fails says nothing.
3. Pressing "Update now", or "Update" next to a tool, fills `App::to_update`. `start_updates` waits until no download is running, unless only the app itself is updated. Meanwhile no new ones start.
4. Tools the app fetched are fetched again. Any other yt-dlp gets `yt-dlp -U`.
5. The app downloads `VidHoard.exe` to `%LOCALAPPDATA%\VidHoard\update.part` and checks it against `VidHoard.exe.sha256`. It then copies it next to itself as `.new`, renames itself to `.old` and puts the new one in its place, because Windows lets a running program be renamed but not overwritten. The next start deletes `.old`.
6. "Do it now" sets `REOPEN` and closes. `main` opens the new version only after `run_native` returns, when everything has been saved.

### The bar for choosing a part

1. `App::update_clip` opens a `Clip` once there is exactly one link that hasn't changed for 0.6 seconds. Another link closes it and clears the times.
2. `clip::look_up` asks yt-dlp for the length and the addresses of a version of up to 720p and 60 pictures per second, and of a smaller one (360p) for single pictures. FFmpeg reads those directly, with the headers yt-dlp gives.
3. One thread takes the pictures: 8 along the bar, but moments the user asks for go first. They come from the small version. For the end of the part a sharp one follows, and for the start that's the player's first picture.
4. `Clip::prepare` loads the part once it's been the same for 0.3 seconds, so Play starts at once. Pictures and sound wait in short queues, which makes FFmpeg wait too. The sound device is opened only when playing.
5. `Player` runs one FFmpeg for the pictures and one for the sound, which goes through `rodio`. The number of samples heard is the clock, and the pictures follow it. Without a sound device, the time on the wall is the clock. If the pictures fall behind, the sound waits.

- The boxes with the times are the truth. The bar reads and writes them, so typing and dragging always agree.
- A bar covering the whole video downloads it normally, and one that reaches the end has no end time, because sites round the length.
- A loaded part may wait for minutes, and sites hang up on that. `-reconnect` makes FFmpeg carry on; without it, playing stops early.
- If there's no preview, the times can still be typed. The bar also works without pictures.
- `Clip` holds running programs, so it's dropped before the tools are updated (`Pictures` is waited for), and playing stops on other tabs.
- `pictures_and_playing_match_the_video` is an ignored test that needs FFmpeg but no internet.

### Languages

- `languages.txt` holds blocks separated by one blank line: the English phrase, then one `code: translation` line per language. The English phrase is the key, so changing its wording means changing it in both places.
- `everything_is_translated` scans the source for `t("…")` and reads the choice tables through `words_in_tables`. It fails on a missing translation or a lost `{placeholder}`.
- The test reads the source files listed in `phrases_in_code`. Add any new file that uses `t`.
- `t` needs the literal text inside the brackets, without backslash escapes, or the test can't see it. Fill in placeholders afterwards: `t("Version {v}").replace("{v}", ..)`.
- Words in choice tables stay in English there and are translated when shown.
- Only yt-dlp's own messages stay in English.
- The translations were written by Claude and no native speaker has checked them.

## Where a change has to reach

- **New setting:** field and default in `Settings`, use in `arguments`, control on a page, assertion in `arguments_follow_settings`, and the "many options at once" part of `real_downloads` if yt-dlp could reject it.
- **New audio format:** `AUDIO_FORMATS`, its explanation in `audio_page` (the `_` arm describes "Keep original"), `is_lossless`, `cover_art_needs_mutagen`, and the list in `real_downloads`.
- **New video container:** `CONTAINERS`, its explanation in `video_page` (the `_` arm describes MP4), the codec sort in `arguments`, and `real_downloads`.
- **New phrase:** a block in `languages.txt` with all eight translations.
- **New choice table:** add it to `words_in_tables`, or its words escape the translation test.
- **New app language:** a row in `languages::ALL` and one line in every block. Check that Windows' fonts can draw it.
- **New accent colour:** a row in `look::ACCENTS`. `every_accent_is_readable` checks its contrast in both themes.
- **New friendly error:** a branch in `explain`. Order matters, because one yt-dlp message can match several branches. Unrecognised errors are shown as they are.

## Things that will bite

**Processes and locking**
- `Job::state()` returns a mutex guard, and locking it twice on one thread hangs the app. `job_row` holds the guard while drawing, so it returns an `Action` for `downloads_page` to carry out. Never call `job.cancel()`, `job.retry()` or `job.delete()` from inside it.
- Cancel must end the whole process tree (`taskkill /T`). yt-dlp starts Python and FFmpeg children that otherwise keep running.
- `retry` replaces the `Arc<Mutex<State>>` instead of resetting it, so threads from the cancelled run can't write into the new one.
- Two jobs for the same link never run at once. They share temporary file names and delete each other's thumbnails.
- Start console programs with `hidden_command`, or a console window flashes up.

**yt-dlp arguments**
- The link goes last, after `--`, and `parse_links` accepts only http(s). Together these stop pasted text from being read as a yt-dlp option.
- "Extra yt-dlp options" go in just before `--`. Lines that don't start with `-` are dropped, so they can't become links.
- `--output` comes after the extra options and is written as one word, so no extra option can take the app's name out of file names.
- Folder patterns start with `./`. Without it, a video outside any playlist gives a path starting with `/` and lands in `C:\`. Channels or playlists named `..` are renamed to `_` by `--replace-in-metadata`, so they can't leave the chosen folder.
- `--replace-in-metadata video:ext` gives the working file an ending the app never saves (`mka` or `mov`). yt-dlp takes a file with the source's name and ending as already downloaded, converts it and deletes it. Up to 1.1.0, getting the audio could delete the video saved before it.
- For a part of a video, `--downloader-args ffmpeg_o:` and `--force-keyframes-at-cuts` make the picture again so it starts on time, and audio goes through FLAC. Copied streams can start seconds early. "Keep original" is copied anyway.
- `custom_name` adds `{title}` if the pattern has neither `{title}` nor `{id}`. Otherwise every download would have the same name.
- `--ignore-config` is deliberate: a user's own yt-dlp config could break the output protocol.
- For MP4, resolution comes first in `-S`, before `quality` and `vcodec:h264`. yt-dlp's own `-t mp4` preset puts H.264 first, which would limit YouTube to 1080p.
- Cover art in anything but MP3 needs the Python package `mutagen`. The official yt-dlp.exe includes it, but a pip install may not, and yt-dlp then fails the whole download. The app detects this (`has_mutagen`), skips the art and tells the user. WAV can't hold art at all.
- `real_downloads` prints `mutagen: true` or `false`, and one run covers only that case. To cover the other, make a venv, `pip install "yt-dlp[default]"`, and put its `Scripts` folder first on PATH.

**egui 0.38**
- Its API differs a lot from older versions and most examples online (`App::ui` with `logic`, `Panel::left`, `Id::unique`, `Role`). Check the source in `~/.cargo/registry/src/*/egui-0.38.1`.
- No emoji font is bundled. Icons come from Windows' icon font through `look::symbol`. For bold text use `look::strong`, which uses a real semibold font.
- Pages sit in a `ScrollArea`, so a vertically centred layout without a fixed height stretches to fill the page. That's why `look::setting` measures its text first. It's told how wide the control is, so the text gets the rest. For a button, use `button_setting`.
- Translated words can be much longer than English ones. Check German, French and Russian at `MIN_SIZE`. The smallest window grows with the text size setting.
- Take colours from `look::palette(ui)`, never hard-coded, and check both themes.

## UI tests

`tabs_open_and_links_are_queued` runs the real `App` without a window, using `egui_kittest`. `at_once: 0` stops it from starting downloads. The harness also fails on any control without a name for screen readers and on any character the fonts can't draw, so custom widgets need `widget_info`.

To see the pages without opening a window, temporarily add the `wgpu` and `snapshot` features to `egui_kittest`, then build the harness with `.allow_missing_glyphs().wgpu()` and use `ui.render().unwrap().save("page.png")`. Call `ui.ctx.set_theme(..)` after building, since the harness overrides the theme. Japanese and similar text shows as boxes there but is fine in the real app, which falls back to system fonts.

`App::new` neither looks for tools, reads the clipboard nor knows the folder with earlier downloads. `main` adds those, so tests can't touch the user's things.

The settings, the default folders and the lists of earlier downloads come from Windows itself, so setting `USERPROFILE` doesn't move them. To try the real app without touching the user's files, use another Windows account or Windows Sandbox.

## Releasing

`.github/workflows/build.yml` tests and builds every push to any branch, and keeps the `.exe` with that build for a week, to try out. It skips pushes that change only files that never end up in the app, such as the README (`paths-ignore`). Don't add `.txt` there, because `languages.txt` is part of the app. A `v*` tag instead publishes `VidHoard.exe` and `VidHoard.exe.sha256` on the Releases page.

1. Change `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and commit.
2. Check that the build of that commit passed (or of the last one before it that was built, if only texts changed since), including "Test with the internet". On a tag, that step can't stop the release.
3. Tag that commit `v` plus the same version and push the tag. The build stops if they differ.

- GitHub keeps the compiled libraries between builds. Only builds of `main` save them. A build is slow again after a new Rust version, or after a week without builds.
- Publish only the `.exe` built by GitHub. One built at home contains the Windows user name in its file paths.
- The README's download link and the app's updates rely on the names `VidHoard.exe` and `VidHoard.exe.sha256`. Copies people already have look for exactly these, so never rename them, and never publish a release without both.
- Apps before 1.2.0 can't update themselves.
- Claude's cloud sessions can push branches but not tags. The owner pushes the tag from their own PC. The website's "Create a new release" doesn't work, because the build's last step then fails and the release has no `.exe`.
- `repository` in `Cargo.toml` is where the app looks for updates and sends problem reports.
- `.gitattributes` keeps LF line endings. With CRLF, the translation test fails.

## Known gaps

- The preview was never tested against YouTube, and it doesn't use a proxy from the extra options or cookies when reading the video itself.
- The whole path from one released version to the next has never run, because 1.2.0 is the first that can update itself.
- Never tested against real sites: saving a part, skipping earlier downloads, browser sign-in (`--cookies-from-browser`), playlists beyond their first video, dubbed sound that really exists, and first starts behind a company proxy.
- For a pip install of yt-dlp, the Update button only prints instructions.
- FFmpeg updates are never announced. The user has to press Update.
- Videos downloaded before 1.2.0 aren't on the lists of earlier downloads, and their files have names without "VidHoard", so they are downloaded again.
- A download started with "Download it again" starts from the beginning if it's paused, because yt-dlp can't both overwrite and continue.
- The `.exe` isn't signed, so Windows warns people the first time they open it. The README explains what to click.
