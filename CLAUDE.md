# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

VidHoard: a Windows-only desktop GUI for yt-dlp, written in Rust with egui/eframe. The owner asked for three things, and every change should keep them true: it looks good, it works reliably, and its wording is easy to read. Interface text is plain English with no jargon ("Joining picture and sound…", not "Muxing"), and nearly every option has a one-line explanation. Spelling is British ("Colours"). The app is translated into eight other languages, so every new phrase needs translating too.

It needs yt-dlp, FFmpeg and Deno (which yt-dlp runs for YouTube). None is bundled. On startup the app looks for them and fetches whichever are missing.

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

The live tests need the internet, and all but `programs_are_fetched_and_run` need yt-dlp and FFmpeg on the PATH. They download real YouTube videos to `%TEMP%\vidhoard-*` and delete that folder only if they pass. Run them after any change to `arguments`, `read_line`, `start` or `cancel`: the offline tests check the arguments' text, not whether yt-dlp accepts them.

## Architecture

- `src/download.rs`: everything about yt-dlp. `Settings`, building arguments, running the process, parsing its output, explaining errors. It draws nothing.
- `src/tools.rs`: fetches yt-dlp, FFmpeg and Deno for people who don't have them. It draws nothing.
- `src/look.rs`: palette, fonts, window icon and reusable widgets. It knows nothing about downloads.
- `src/languages.rs` and `src/languages.txt`: the app's own language. `t("English phrase")` looks up the translation.
- `src/main.rs`: `App`, the four tabs, the five settings sections, the queue, and the tables of choices shown in pickers.
- `build.rs`: puts `assets/icon.ico` and the version details into the `.exe`. The window icon is `assets/icon.png`.
- `.cargo/config.toml`: builds Microsoft's C runtime into the app. Without it, the app won't start on PCs that lack `VCRUNTIME140.dll`.

### Life of a download

1. `App::add_links` runs `parse_links`. If any link is bad, nothing is queued. Otherwise each link becomes a `Job` holding **its own copy of `Settings`**, so later changes affect only new downloads.
2. `App::start_waiting_jobs` runs from `eframe::App::logic`, not `ui`, because `logic` still runs while the window is hidden or minimised. It starts nothing until the tools have been found or fetched, or while yt-dlp is updating.
3. `Job::start` spawns yt-dlp plus two threads, one each for stdout and stderr. They write to `Arc<Mutex<State>>` and call `request_repaint`, which triggers `logic` again and so starts the next job.
4. `State::finish` picks the final status. A non-zero exit is `Failed` even if some playlist items were saved. Success with no download progress means "Already in your folder".

### The yt-dlp output protocol

`arguments` makes yt-dlp print lines the app defines, and `State::read_line` parses them. **The two must change together**, since fields are matched by position:

| Line | Fields |
|---|---|
| `@item` | playlist index, playlist count, title |
| `@down` | bytes done, total bytes, speed, seconds left, video codec (`none` means it's the sound) |
| `@step` | name of the post-processor now running |
| `@file` | final path of a saved file |

Missing values arrive as empty text. The title is last because it may itself contain `|`. `--print` makes yt-dlp quiet, which is why `--progress` is passed as well.

### Settings are yt-dlp values

Picker settings store the exact text yt-dlp expects (`"res:1080"`, `"192K"`, `"5M"`, a whole file name template). The `Choices` tables at the top of `main.rs` pair each value with the words shown. Adding a choice is often just one table row.

eframe saves settings to `%APPDATA%\VidHoard\data\app.ron`:

- That folder comes from `APP_NAME`, so renaming the app loses everyone's settings.
- An empty `file_name` means the user's own pattern, `custom_file_name`, is used. An empty `language` means the same as Windows.
- New fields are safe thanks to `#[serde(default)]`. Changing an existing field's *type* makes the whole file unreadable and resets every setting.
- If you remove a choice, people who had picked it keep the old value, and the dropdown shows it as raw text.

### Fetching the tools

1. `App::check_tools` runs each tool to get its version. For any that don't run, `tools::fetch` downloads the official build, checks it against the published checksum and unpacks it into `%LOCALAPPDATA%\VidHoard\tools\<name>`.
2. Work happens in `<name>.part`, which is renamed at the end, so closing the app halfway leaves nothing half-installed.
3. `tools::add_to_path` puts those folders first on the app's own PATH at the start of `main`. Everything else just runs `yt-dlp` by name, and yt-dlp finds FFmpeg and Deno the same way.

- The work is done by `curl`, `tar` and `certutil` from `System32`, which saves three libraries. They run inside the folder with bare file names, because some can't read paths in every alphabet.
- The Update button replaces only yt-dlp. To renew FFmpeg or Deno, delete the tools folder.
- To see the first start again, run the app with `USERPROFILE` and `LOCALAPPDATA` set to a scratch folder and `PATH` set to just `System32`.

### Languages

- `languages.txt` holds blocks separated by one blank line: the English phrase, then one `code: translation` line per language. The English phrase is the key, so changing its wording means changing it in both places.
- `everything_is_translated` scans the source for `t("…")` and reads the choice tables through `words_in_tables`. It fails on a missing translation or a lost `{placeholder}`.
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
- `Job::state()` returns a mutex guard, and locking it twice on one thread hangs the app. `job_row` holds the guard while drawing, so it returns an `Action` for `downloads_page` to carry out. Never call `job.cancel()` or `job.retry()` from inside it.
- Cancel must end the whole process tree (`taskkill /T`). yt-dlp starts Python and FFmpeg children that otherwise keep running.
- `retry` replaces the `Arc<Mutex<State>>` instead of resetting it, so threads from the cancelled run can't write into the new one.
- Two jobs for the same link never run at once. They share temporary file names and delete each other's thumbnails.
- Start console programs with `hidden_command`, or a console window flashes up.

**yt-dlp arguments**
- The link goes last, after `--`, and `parse_links` accepts only http(s). Together these stop pasted text from being read as a yt-dlp option.
- "Extra yt-dlp options" go in just before `--`. Lines that don't start with `-` are dropped, so they can't become links.
- Folder patterns start with `./`. Without it, a video outside any playlist gives a path starting with `/` and lands in `C:\`. Channels or playlists named `..` are renamed to `_` by `--replace-in-metadata`, so they can't leave the chosen folder.
- `custom_name` adds `{title}` if the pattern has neither `{title}` nor `{id}`. Otherwise every download would have the same name.
- `--ignore-config` is deliberate: a user's own yt-dlp config could break the output protocol.
- For MP4, resolution comes first in `-S`, before `quality` and `vcodec:h264`. yt-dlp's own `-t mp4` preset puts H.264 first, which would limit YouTube to 1080p.
- Cover art in anything but MP3 needs the Python package `mutagen`. The official yt-dlp.exe includes it, but a pip install may not, and yt-dlp then fails the whole download. The app detects this (`has_mutagen`), skips the art and tells the user. WAV can't hold art at all.
- `real_downloads` prints `mutagen: true` or `false`, and one run covers only that case. To cover the other, make a venv, `pip install "yt-dlp[default]"`, and put its `Scripts` folder first on PATH.

**egui 0.38**
- Its API differs a lot from older versions and most examples online (`App::ui` with `logic`, `Panel::left`, `Id::unique`, `Role`). Check the source in `~/.cargo/registry/src/*/egui-0.38.1`.
- No emoji font is bundled. Icons come from Windows' icon font through `look::symbol`. For bold text use `look::strong`, which uses a real semibold font.
- Pages sit in a `ScrollArea`, so a vertically centred layout without a fixed height stretches to fill the page. That's why `look::setting` measures its text first.
- Translated words can be much longer than English ones. Check German, French and Russian at `MIN_SIZE`. The smallest window grows with the text size setting.
- Take colours from `look::palette(ui)`, never hard-coded, and check both themes.

## UI tests

`tabs_open_and_links_are_queued` runs the real `App` without a window, using `egui_kittest`. `at_once: 0` stops it from starting downloads. The harness also fails on any control without a name for screen readers and on any character the fonts can't draw, so custom widgets need `widget_info`.

To see the pages without opening a window, temporarily add the `wgpu` and `snapshot` features to `egui_kittest`, then build the harness with `.allow_missing_glyphs().wgpu()` and use `ui.render().unwrap().save("page.png")`. Call `ui.ctx.set_theme(..)` after building, since the harness overrides the theme. Japanese and similar text shows as boxes there but is fine in the real app, which falls back to system fonts.

To try the real app without touching the user's files, start it with `USERPROFILE` set to a scratch folder. That moves both the settings and the default download folder.

## Releasing

`.github/workflows/build.yml` tests and builds every push. A `v*` tag also publishes `VidHoard.exe` on the Releases page.

1. Change `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and commit.
2. Tag that commit `v` plus the same version and push the tag. The build stops if they differ.

- GitHub keeps the compiled libraries between builds. Only builds of `main` save them. A build is slow again after a new Rust version, or after a week without builds.
- Publish only the `.exe` built by GitHub. One built at home contains the Windows user name in its file paths.
- The README's download link relies on the file name `VidHoard.exe`.
- `repository` in `Cargo.toml` turns on the "Get the newest version" link in Settings.
- `.gitattributes` keeps LF line endings. With CRLF, the translation test fails.

## Known gaps

- Never tested against real sites: browser sign-in (`--cookies-from-browser`), playlists beyond their first video, dubbed sound that really exists, and first starts behind a company proxy.
- For a pip install of yt-dlp, the Update button only prints instructions.
- The app doesn't check for its own updates. It only links to the Releases page.
- The download list is not saved when the app closes.
- The default folder is `<home>\Downloads`, even if the user has moved their Windows Downloads folder.
- The `.exe` isn't signed, so Windows warns people the first time they open it. The README explains what to click.
