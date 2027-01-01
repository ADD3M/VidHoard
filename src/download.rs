//! Everything that talks to yt-dlp: building its arguments, running it and reading its output.

use std::{
    hash::{BuildHasher, RandomState},
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::{
    APP_NAME,
    languages::{self, t},
    log,
};

/// Picker choices are stored as the exact text yt-dlp expects, so no translation step is needed.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: PathBuf,
    pub separate_audio_folder: bool,
    pub audio_folder: PathBuf,
    /// Empty means `custom_file_name` is used.
    pub file_name: String,
    pub custom_file_name: String,
    pub sort_into: String,
    pub save_details: bool,

    pub at_once: usize,
    pub speed_limit: String,
    pub whole_playlist: bool,
    pub playlist_limit: String,
    pub skip_sponsors: bool,
    pub skipped_parts: Vec<String>,
    pub browser: String,
    pub flash_when_done: bool,
    pub skip_downloaded: bool,
    pub offer_copied_links: bool,
    pub check_updates: bool,

    /// Empty means the same as Windows.
    pub language: String,
    pub sound_language: String,
    pub subtitle_languages: Vec<String>,

    pub theme: egui::ThemePreference,
    pub accent: String,
    pub text_size: f32,
    /// Only the symbols of the tabs, even if there's room for their names.
    pub small_sidebar: bool,

    pub resolution: String,
    pub frame_rate: String,
    pub container: String,
    pub codec: String,
    pub video_thumbnail: bool,
    pub subtitles: bool,
    pub subtitle_files: bool,
    pub auto_captions: bool,

    pub audio_format: String,
    pub audio_quality: String,
    pub cover_art: bool,

    pub pieces_at_once: usize,
    pub extra_options: String,
}

impl Default for Settings {
    fn default() -> Self {
        // Asks Windows, because people can move these folders to another drive.
        let home = std::env::home_dir().unwrap_or_default();
        Self {
            folder: dirs::download_dir().unwrap_or_else(|| home.join("Downloads")),
            separate_audio_folder: false,
            audio_folder: dirs::audio_dir().unwrap_or_else(|| home.join("Music")),
            file_name: "%(title).150B [%(id)s].%(ext)s".into(),
            custom_file_name: "{channel} - {title}".into(),
            sort_into: String::new(),
            save_details: true,
            at_once: 2,
            speed_limit: String::new(),
            whole_playlist: false,
            playlist_limit: String::new(),
            skip_sponsors: false,
            skipped_parts: ["sponsor", "selfpromo", "interaction"]
                .map(String::from)
                .to_vec(),
            browser: String::new(),
            flash_when_done: true,
            skip_downloaded: true,
            offer_copied_links: true,
            check_updates: true,
            language: String::new(),
            sound_language: String::new(),
            subtitle_languages: vec![languages::of_windows().into()],
            theme: egui::ThemePreference::System,
            accent: "mint".into(),
            text_size: 1.0,
            small_sidebar: false,
            resolution: "res:1080".into(),
            frame_rate: "fps".into(),
            container: "mp4".into(),
            codec: "vcodec:h264".into(),
            video_thumbnail: false,
            subtitles: false,
            subtitle_files: false,
            auto_captions: false,
            audio_format: "mp3".into(),
            audio_quality: "0".into(),
            cover_art: true,
            pieces_at_once: 1,
            extra_options: String::new(),
        }
    }
}

impl Settings {
    pub fn folder_for(&self, audio: bool) -> &Path {
        if audio && self.separate_audio_folder {
            &self.audio_folder
        } else {
            &self.folder
        }
    }

    /// Before 1.2.0 the app didn't notice if the Downloads folder had been moved.
    pub fn find_moved_folders(&mut self) {
        let home = std::env::home_dir().unwrap_or_default();
        let real = Self::default();
        for (folder, guess, real) in [
            (&mut self.folder, "Downloads", real.folder),
            (&mut self.audio_folder, "Music", real.audio_folder),
        ] {
            if *folder == home.join(guess) && !folder.exists() {
                *folder = real;
            }
        }
    }

    /// The template yt-dlp names files by, without folders. The app's name always comes first.
    fn name_template(&self) -> String {
        if self.file_name.is_empty() {
            let name = custom_name(&self.custom_file_name, false);
            format!("{APP_NAME} - {name}.%(ext)s")
        } else {
            format!("{APP_NAME} - {}", self.file_name)
        }
    }

    /// What a file would be called with these settings.
    pub fn example_name(&self) -> String {
        let mut name = if self.file_name.is_empty() {
            let name = custom_name(&self.custom_file_name, true);
            format!("{APP_NAME} - {name}")
        } else {
            self.name_template()
        };
        for (_, field, sample) in NAME_PARTS {
            name = name.replace(field, sample);
        }
        name.replace("%(upload_date>%Y-%m-%d&{} - |)s", "2005-04-24 - ")
            .replace("%(playlist_index&{} - |)s", "1 - ")
            .trim_end_matches(".%(ext)s")
            .to_owned()
            + ".mp4"
    }
}

/// The part of a video to save, in seconds. `None` means from the start, or to the end.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Part {
    from: Option<f64>,
    to: Option<f64>,
}

impl Part {
    /// Reads times as people write them. The error says what's wrong.
    pub fn parse(from: &str, to: &str) -> Result<Self, &'static str> {
        let bad = || t("Write times like 1:30 or 1:02:03.");
        let read = |text: &str| match text.trim() {
            "" => Ok(None),
            text => parse_time(text).map(Some).ok_or_else(bad),
        };
        let part = Self {
            from: read(from)?,
            to: read(to)?,
        };
        match (part.from, part.to) {
            (None, None) => Err(bad()),
            (from, Some(to)) if to <= from.unwrap_or(0.0) => {
                Err(t("The end has to be later than the start."))
            }
            _ => Ok(part),
        }
    }

    fn length(self) -> Option<f64> {
        self.to.map(|to| to - self.from.unwrap_or(0.0))
    }

    /// For yt-dlp, such as `*90-165`.
    fn range(self) -> String {
        let to = self.to.map_or("inf".into(), |to| to.to_string());
        format!("*{}-{to}", self.from.unwrap_or(0.0))
    }

    /// For the file's name, such as "1.30-2.45", because Windows doesn't allow colons there.
    fn label(self) -> String {
        let time = |seconds: f64| {
            let whole = seconds as u64;
            let (h, m, s) = (whole / 3600, whole / 60 % 60, whole % 60);
            let hours = if h > 0 {
                format!("{h}.")
            } else {
                String::new()
            };
            let minutes = if h > 0 {
                format!("{m:02}")
            } else {
                m.to_string()
            };
            // Keeps parts that start within the same second apart.
            match (seconds.fract() * 1000.0).round() as u64 {
                0 => format!("{hours}{minutes}.{s:02}"),
                rest => format!("{hours}{minutes}.{s:02}_{rest:03}"),
            }
        };
        let to = self.to.map_or("end".into(), time);
        format!("{}-{to}", time(self.from.unwrap_or(0.0)))
    }
}

/// "1:02:03", "1:30", "90" or "1:30.5", in seconds.
pub fn parse_time(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.split(':').map(str::trim).collect();
    if parts.len() > 3 {
        return None;
    }
    let mut seconds = 0.0;
    for (index, part) in parts.iter().enumerate() {
        // Many languages write 1,5 for one and a half.
        let part = part.replace(',', ".");
        let last = index + 1 == parts.len();
        let digits = |c: char| c.is_ascii_digit() || (last && c == '.');
        if !part.chars().all(digits) {
            return None;
        }
        let number: f64 = part.parse().ok()?;
        // Only the first number can be 60 or more, as in "90" or "75:00".
        if index > 0 && number >= 60.0 {
            return None;
        }
        seconds = seconds * 60.0 + number;
    }
    Some(seconds)
}

/// The other way round, for the boxes: "1:30", "1:02:03" or "0:05.5".
pub fn write_time(seconds: f64) -> String {
    let tenths = (seconds * 10.0).round() as u64;
    let (whole, tenth) = (tenths / 10, tenths % 10);
    let (h, m, s) = (whole / 3600, whole / 60 % 60, whole % 60);
    let mut text = match h {
        0 => format!("{m}:{s:02}"),
        h => format!("{h}:{m:02}:{s:02}"),
    };
    if tenth > 0 {
        text += &format!(".{tenth}");
    }
    text
}

/// One link and how to download it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Request {
    pub url: String,
    pub audio: bool,
    pub settings: Settings,
    pub part: Option<Part>,
    /// Download it even if it was downloaded before.
    pub again: bool,
}

/// What people can write in a custom file name: (word, what yt-dlp calls it, an example).
pub const NAME_PARTS: &[(&str, &str, &str)] = &[
    ("{title}", "%(title).150B", "Me at the zoo"),
    ("{channel}", "%(uploader,extractor)s", "jawed"),
    ("{date}", "%(upload_date>%Y-%m-%d|)s", "2005-04-24"),
    ("{quality}", "%(height&{}p|)s", "1080p"),
    ("{number}", "%(playlist_index|)s", "1"),
    ("{site}", "%(extractor_key)s", "Youtube"),
    ("{id}", "%(id)s", "jNQXAC9IVRw"),
];

/// Fills in a custom file name, without its ending: either for yt-dlp or as an example to show.
pub fn custom_name(pattern: &str, example: bool) -> String {
    // Characters Windows doesn't allow in names.
    let mut name = pattern.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "-");
    if !name.contains("{title}") && !name.contains("{id}") {
        // Otherwise every video would get the same name, and all but the first would be skipped.
        name += " {title}";
    }
    if !example {
        name = name.replace('%', "%%");
    }
    for (word, field, sample) in NAME_PARTS {
        name = name.replace(word, if example { sample } else { field });
    }
    name.trim().to_owned()
}

pub fn is_lossless(audio_format: &str) -> bool {
    matches!(audio_format, "flac" | "wav")
}

/// Putting a picture in anything but an MP3 takes the Python add-on "mutagen".
/// yt-dlp's own .exe includes it, but a copy installed with pip may not.
pub fn cover_art_needs_mutagen(audio_format: &str) -> bool {
    audio_format != "mp3"
}

/// yt-dlp's list of what was downloaded before. Video and audio have their own,
/// so having the video doesn't stop someone getting the sound.
pub fn record(folder: &Path, audio: bool) -> PathBuf {
    folder.join(if audio {
        "downloaded-audio.txt"
    } else {
        "downloaded-video.txt"
    })
}

/// `records` is the folder with the lists made by `record`. `mark` is the start of every line that
/// `State::read_line` should believe.
fn arguments(
    request: &Request,
    has_mutagen: bool,
    records: Option<&Path>,
    mark: &str,
) -> Vec<String> {
    let Request {
        url,
        audio,
        settings: s,
        part,
        again,
    } = request;
    let audio = *audio;
    let mut args: Vec<String> = [
        "--ignore-config",
        // Always so on Windows. On Linux, it's for drives that people also use with Windows.
        "--windows-filenames",
        "--encoding",
        "utf-8",
        "--color",
        "never",
        "--newline",
        "--progress",
        // `--print` would hide the lines about videos that were downloaded before.
        "--no-quiet",
        "--print",
        "before_dl:<mark>@item|%(playlist_index|)s|%(n_entries|)s|%(title)s",
        "--print",
        "after_move:<mark>@file|%(filepath)s",
        "--print",
        "before_dl:<mark>@about|%(.{uploader,channel,creator,webpage_url,thumbnails})j",
        "--progress-template",
        "download:<mark>@down|%(progress.downloaded_bytes|)s|%(progress.total_bytes,progress.total_bytes_estimate|)s|%(progress.speed|)s|%(progress.eta|)s|%(info.vcodec|)s",
        "--progress-template",
        "postprocess:<mark>@step|%(progress.postprocessor)s",
    ]
    .map(|argument| argument.replace("<mark>", mark))
    .to_vec();
    let mut add = |new: &[&str]| args.extend(new.iter().map(|a| a.to_string()));

    let mut name = s.sort_into.clone() + &s.name_template();
    if let Some(part) = part {
        // Its own name, so it can't be mistaken for the whole video.
        let ending = ".%(ext)s";
        name = name.trim_end_matches(ending).to_owned();
        name += &format!(" ({}){ending}", part.label());
    }
    add(&["-P", &s.folder_for(audio).to_string_lossy()]);
    if !s.sort_into.is_empty() {
        // A channel or playlist called ".." would otherwise save outside the chosen folder.
        add(&[
            "--replace-in-metadata",
            "uploader,playlist_title",
            r"^[. ]+$",
            "_",
        ]);
    }
    if s.save_details {
        add(&["--embed-metadata"]);
    }
    if let Some(part) = part {
        add(&["--download-sections", &part.range()]);
        // The chapters' times are those of the whole video.
        add(&["--no-embed-chapters"]);
        // Copied picture or sound can only start at certain moments, often seconds away, so it's
        // made again: the picture sharp, and the sound without loss before it's converted.
        let quality = match (audio, s.audio_format.as_str()) {
            (true, "best") => "-vn",
            (true, _) => "-vn -c:a flac",
            (false, _) => "-c:a copy -crf 20",
        };
        add(&["--downloader-args", &format!("ffmpeg_o:{quality}")]);
        if !audio || s.audio_format != "best" {
            add(&["--force-keyframes-at-cuts"]);
        }
    } else if s.skip_downloaded
        && !again
        && let Some(folder) = records
    {
        let record = record(folder, audio);
        add(&["--download-archive", &record.to_string_lossy()]);
    }
    if *again {
        add(&["--force-overwrites"]);
    }
    add(&[if s.whole_playlist && part.is_none() {
        "--yes-playlist"
    } else {
        "--no-playlist"
    }]);
    if !s.playlist_limit.is_empty() {
        add(&["--playlist-end", &s.playlist_limit]);
    }
    // Sponsors and subtitles are timed for the whole video, so they would be wrong in a part.
    if s.skip_sponsors && !s.skipped_parts.is_empty() && part.is_none() {
        add(&["--sponsorblock-remove", &s.skipped_parts.join(",")]);
    }
    if !s.browser.is_empty() {
        add(&["--cookies-from-browser", &s.browser]);
    }
    if !s.speed_limit.is_empty() {
        add(&["--limit-rate", &s.speed_limit]);
    }
    if s.pieces_at_once > 1 {
        add(&["--concurrent-fragments", &s.pieces_at_once.to_string()]);
    }

    // Each of these is tried in turn, so a missing language falls back to the usual sound.
    let mut sounds = vec![String::new()];
    if !s.sound_language.is_empty() {
        sounds.insert(0, format!("[language^={}]", s.sound_language));
    }

    // yt-dlp treats a file with the source's name and ending as already downloaded, converts it
    // and then deletes it. That may be a video or song the user saved earlier, so the working
    // file gets an ending the app never saves.
    let (from, to) = match (audio, s.audio_format.as_str(), s.container.as_str()) {
        (true, "best", _) | (false, _, "mkv") => ("^mp4$", "mov"),
        (true, ..) => ("^.+$", "mka"),
        (false, ..) => ("^mkv$", "mka"),
    };
    add(&["--replace-in-metadata", "video:ext", from, to]);

    if audio {
        add(&["--extract-audio", "--audio-format", &s.audio_format]);
        // For M4A, prefer sound that is already AAC, so it is copied instead of re-encoded.
        let codecs: &[&str] = match s.audio_format.as_str() {
            "m4a" => &["[acodec^=aac]", "[acodec^=mp4a.40.]", ""],
            _ => &[""],
        };
        let formats: String = sounds
            .iter()
            .flat_map(|sound| codecs.iter().map(move |codec| format!("ba{sound}{codec}/")))
            .collect();
        add(&["-f", &(formats + "b")]);
        if s.audio_format != "best" && !is_lossless(&s.audio_format) {
            add(&["--audio-quality", &s.audio_quality]);
        }
        // yt-dlp fails the download if asked to put a picture in a WAV file.
        if s.cover_art
            && s.audio_format != "wav"
            && (has_mutagen || !cover_art_needs_mutagen(&s.audio_format))
        {
            add(&["--embed-thumbnail"]);
        }
    } else {
        let formats: String = sounds
            .iter()
            .map(|sound| format!("bv*+ba{sound}/"))
            .collect();
        add(&["-f", &(formats + "b")]);
        let mut sort = format!("{},{}", s.resolution, s.frame_rate);
        if s.container == "mp4" {
            // Among equal resolutions, choose the codecs that MP4 players understand.
            sort += &format!(",lang,quality,hdr:12,{},acodec:aac", s.codec);
        }
        add(&["-S", &sort]);
        add(&["--merge-output-format", &s.container]);
        add(&["--remux-video", &s.container]);
        if s.video_thumbnail {
            add(&["--embed-thumbnail"]);
        }
        if s.subtitles && !s.subtitle_languages.is_empty() && part.is_none() {
            // Matches "en", "en-GB", "zh-Hans", "es-419" and YouTube's "en-orig",
            // but not its hundreds of machine-translated pairs such as "en-de".
            let languages: Vec<String> = s
                .subtitle_languages
                .iter()
                .map(|l| format!("{l}(-orig|-[A-Z]{{2}}|-[A-Z][a-z]{{3}}|-[0-9]{{3}})?"))
                .collect();
            add(&["--sub-langs", &languages.join(",")]);
            if s.subtitle_files {
                add(&["--write-subs", "--convert-subs", "srt"]);
            } else {
                add(&["--embed-subs"]);
            }
            if s.auto_captions {
                add(&["--write-auto-subs"]);
            }
        }
    }
    for option in extra_options(&s.extra_options) {
        add(&[&option]);
    }
    // After the user's own options, so none of them can take the app's name out of file names.
    add(&[&format!("--output={name}")]);
    // Everything after "--" is a link, even if it starts with a dash.
    add(&["--", url]);
    args
}

/// One option per line: its name, then everything after the first space as its value.
pub fn extra_options(text: &str) -> Vec<String> {
    let lines = text.lines().map(str::trim);
    lines
        .filter(|line| line.starts_with('-'))
        .flat_map(|line| match line.split_once(char::is_whitespace) {
            Some((option, value)) => vec![option.to_owned(), value.trim_start().to_owned()],
            None => vec![line.to_owned()],
        })
        .collect()
}

/// Splits pasted text into web links. The error is the first piece that isn't one.
pub fn parse_links(text: &str) -> Result<Vec<String>, String> {
    let mut links = Vec::new();
    for word in text.split_whitespace() {
        let lower = word.to_ascii_lowercase();
        let link = if lower.starts_with("http://") || lower.starts_with("https://") {
            word.to_owned()
        } else if !word.contains("://") && !word.starts_with(['-', '.']) && word.contains('.') {
            format!("https://{word}")
        } else {
            return Err(word.to_owned());
        };
        if !links.contains(&link) {
            links.push(link);
        }
    }
    Ok(links)
}

/// What tells one video from another: the ID in a YouTube link, or else the whole link.
pub fn video_of(link: &str) -> &str {
    let id = || {
        let (_, address) = link.split_once("://")?;
        let (site, rest) = address.split_once('/')?;
        let site = site.to_ascii_lowercase();
        let start = if site == "youtu.be" {
            rest
        } else if site == "youtube.com" || site.ends_with(".youtube.com") {
            match rest.split_once(['/', '?'])? {
                ("watch", query) => query.split('&').find_map(|part| part.strip_prefix("v="))?,
                ("shorts" | "live" | "embed", rest) => rest,
                _ => return None,
            }
        } else {
            return None;
        };
        let id = start.split(['?', '&', '/', '#']).next()?;
        (id.len() == 11).then_some(id)
    };
    id().unwrap_or(link)
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Waiting,
    Running,
    Paused,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub status: Status,
    pub title: String,
    /// "3 of 12" when downloading a playlist.
    #[serde(skip)]
    pub position: String,
    pub activity: String,
    /// 0 to 1, or `None` when the size isn't known.
    #[serde(skip)]
    pub fraction: Option<f32>,
    /// Who made it.
    pub creator: String,
    /// Addresses of the site's picture for it. The first is the best one to try.
    pub thumbnails: Vec<String>,
    /// The saved file. The videos of a playlist go to `saved` instead.
    pub files: Vec<PathBuf>,
    /// What yt-dlp was writing, before any converting. Empty once everything is saved.
    unfinished: Vec<PathBuf>,
    /// Whether the link leads to several videos, and how many of them were taken from `saved`.
    #[serde(skip)]
    in_playlist: bool,
    taken: usize,
    /// The videos of a playlist that are ready to get their own place in the list.
    #[serde(skip)]
    saved: Vec<Saved>,
    /// The page of the video being downloaded.
    #[serde(skip)]
    page: String,
    /// The file was there the last time it was used, but isn't now.
    #[serde(skip)]
    pub missing: bool,
    /// It has just been saved, so older entries for the same file can go.
    #[serde(skip)]
    just_saved: bool,
    pub errors: Vec<String>,
    /// Nothing new was saved, because it was downloaded before.
    pub had_already: bool,
    /// How many videos yt-dlp skipped because they were downloaded before.
    #[serde(skip)]
    skipped: usize,
    /// Where the file being downloaded goes, before any converting.
    #[serde(skip)]
    destination: PathBuf,
    /// For a part of a video: whether FFmpeg has found any of it.
    #[serde(skip)]
    found_part: Option<bool>,
    #[serde(skip)]
    received_data: bool,
    /// The same, for only the video of a playlist that is being downloaded.
    #[serde(skip)]
    received_this: bool,
    #[serde(skip)]
    pid: u32,
    /// What the app's own lines start with, so a video's title can't contain one of them.
    #[serde(skip)]
    mark: String,
}

/// One saved video of a playlist.
#[derive(Clone)]
struct Saved {
    page: String,
    state: State,
}

impl Saved {
    /// When only the file is known.
    fn from_file(file: PathBuf) -> Self {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let start = format!("{APP_NAME} - ");
        Self {
            page: String::new(),
            state: State {
                status: Status::Done,
                title: name.strip_prefix(&start).unwrap_or(&name).to_owned(),
                activity: t("Saved").into(),
                files: vec![file],
                just_saved: true,
                ..State::default()
            },
        }
    }
}

/// What yt-dlp says about a video in its `@about` line.
#[derive(Deserialize, Default)]
#[serde(default)]
struct About {
    uploader: Option<String>,
    channel: Option<String>,
    creator: Option<String>,
    webpage_url: Option<String>,
    thumbnails: Option<Vec<Thumbnail>>,
}

#[derive(Deserialize)]
struct Thumbnail {
    url: String,
    #[serde(default)]
    width: Option<f64>,
}

/// The pictures worth trying, best first. yt-dlp lists the biggest last, but many of those are
/// guesses that don't exist, and a small one is enough.
fn best_thumbnails(mut all: Vec<Thumbnail>) -> Vec<String> {
    all.retain(|picture| is_web_link(&picture.url));
    let mut fitting: Vec<(f64, String)> = all
        .iter()
        .filter_map(|picture| Some((picture.width?, picture.url.clone())))
        .filter(|(width, _)| *width >= 256.0)
        .collect();
    fitting.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Vec<String> = fitting.into_iter().map(|(_, url)| url).take(2).collect();
    for picture in all.into_iter().rev() {
        if best.len() == 6 {
            break;
        }
        if !best.contains(&picture.url) {
            best.push(picture.url);
        }
    }
    best
}

/// Sites say what these are, and none of them should be able to point at a file on this PC.
fn is_web_link(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

/// yt-dlp's own lines have no mark, so a title could contain one about someone else's file.
fn has_our_name(file: &str) -> bool {
    let name = Path::new(file).file_name().unwrap_or_default();
    name.to_string_lossy().starts_with(APP_NAME)
}

impl State {
    /// Lines that were already on their way must not cover up "Paused" or "Cancelled".
    fn was_stopped(&self) -> bool {
        matches!(self.status, Status::Cancelled | Status::Paused)
    }

    /// Handles one line of yt-dlp output, in the formats set up by `arguments`.
    fn read_line(&mut self, line: &str) {
        if self.was_stopped() {
            return;
        }
        if line.starts_with("[download] ")
            && line.ends_with("has already been recorded in the archive")
        {
            self.skipped += 1;
            return;
        }
        if let Some(file) = line.strip_prefix("[download] Destination: ")
            && has_our_name(file)
        {
            self.destination = file.into();
            self.add_unfinished(file);
            return;
        }
        if let Some(rest) = line.strip_prefix("[info] Writing video thumbnail ")
            && let Some((_, file)) = rest.split_once(" to: ")
            && has_our_name(file)
        {
            self.add_unfinished(file);
            return;
        }
        let Some((kind, rest)) = line
            .strip_prefix(&self.mark)
            .and_then(|line| line.split_once('|'))
        else {
            return;
        };
        match kind {
            "@item" => {
                let mut parts = rest.splitn(3, '|');
                let (index, count) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                self.position = match (index, count) {
                    ("", _) | (_, "") => String::new(),
                    _ => t("{index} of {count}")
                        .replace("{index}", index)
                        .replace("{count}", count),
                };
                self.in_playlist = !index.is_empty();
                self.title = parts.next().unwrap_or("").to_owned();
                self.creator.clear();
                self.thumbnails.clear();
                self.page.clear();
                self.received_this = false;
                self.activity = t("Starting…").into();
                self.fraction = None;
            }
            "@about" => {
                let about: About = serde_json::from_str(rest).unwrap_or_default();
                let names = [about.uploader, about.channel, about.creator];
                self.creator = names.into_iter().flatten().next().unwrap_or_default();
                self.thumbnails = best_thumbnails(about.thumbnails.unwrap_or_default());
                self.page = about.webpage_url.unwrap_or_default();
            }
            "@down" => {
                let parts: Vec<&str> = rest.split('|').collect();
                let number = |i: usize| parts.get(i).and_then(|p| p.parse::<f64>().ok());
                // For a file that was there already, yt-dlp only gives the total.
                self.received_data |= number(0).is_some();
                self.received_this |= number(0).is_some();
                let total = number(1).filter(|t| *t > 0.0);
                self.fraction = number(0)
                    .zip(total)
                    .map(|(done, total)| (done / total).clamp(0.0, 1.0) as f32);
                self.activity = match parts.get(4) {
                    Some(&"none") => t("Downloading sound").into(),
                    _ => t("Downloading").into(),
                };
                if let Some(total) = total {
                    self.activity += &format!("  ·  {}", size(total));
                }
                if let Some(speed) = number(2) {
                    self.activity += &format!("  ·  {}/s", size(speed));
                }
                if let Some(eta) = number(3) {
                    self.activity += &format!(
                        "  ·  {}",
                        t("{time} left").replace("{time}", &duration(eta as u64))
                    );
                }
            }
            "@step" => {
                self.fraction = None;
                self.activity = match rest {
                    "ExtractAudio" => t("Converting the sound…"),
                    "Merger" => t("Joining picture and sound…"),
                    "SponsorBlock" | "ModifyChapters" => t("Cutting out sponsors…"),
                    _ => t("Finishing up…"),
                }
                .into();
            }
            "@file" if self.in_playlist => {
                let activity = match self.received_this {
                    true => t("Saved"),
                    false => t("Already in your folder"),
                };
                self.unfinished.clear();
                self.saved.push(Saved {
                    page: std::mem::take(&mut self.page),
                    state: State {
                        status: Status::Done,
                        title: self.title.clone(),
                        activity: activity.into(),
                        creator: self.creator.clone(),
                        thumbnails: self.thumbnails.clone(),
                        files: vec![rest.into()],
                        had_already: !self.received_this,
                        just_saved: true,
                        ..State::default()
                    },
                });
            }
            "@file" => {
                self.files.push(rest.into());
                self.unfinished.clear();
            }
            _ => {}
        }
    }

    fn add_unfinished(&mut self, file: &str) {
        let file = PathBuf::from(file);
        if !self.unfinished.contains(&file) {
            self.unfinished.push(file);
        }
    }

    /// Looks whether the saved file is still there. It may be on a drive that comes back later,
    /// so its place isn't forgotten.
    pub fn check_file(&mut self) {
        self.missing = self.status == Status::Done
            && !self.files.is_empty()
            && !self.files.iter().any(|file| file.exists());
    }

    /// Handles FFmpeg's own progress, the only kind there is when saving a part of a video.
    /// Returns whether the line was about that.
    fn read_ffmpeg(&mut self, line: &str, part: Part) -> bool {
        // FFmpeg 9 doesn't even begin if the part starts after the end of the video.
        if line.contains("-t value must be non-negative") {
            self.found_part = Some(false);
            return true;
        }
        let Some((_, rest)) = line.split_once(" time=") else {
            return false;
        };
        if self.was_stopped() {
            return true;
        }
        self.activity = t("Downloading the part you chose").into();
        self.received_data = true;
        let time = rest.split_whitespace().next().and_then(parse_time);
        // Past the end of the video, the time stays below zero or unknown.
        let found = time.is_some_and(|time| time > 0.0);
        self.found_part = Some(found || self.found_part == Some(true));
        self.fraction = time
            .zip(part.length())
            .map(|(time, length)| (time / length).clamp(0.0, 1.0) as f32);
        true
    }

    fn finish(&mut self, success: bool, last_message: String) {
        self.fraction = None;
        self.position.clear();
        if self.was_stopped() {
            return;
        }
        if self.found_part == Some(false) {
            self.status = Status::Failed;
            self.activity = t("The video is shorter than the start time you chose.").into();
            // What's left can't be played, and would count as already downloaded next time.
            self.files.push(std::mem::take(&mut self.destination));
            for file in self.files.drain(..) {
                if std::fs::metadata(&file).is_ok_and(|file| file.len() < 1_000_000) {
                    let _ = std::fs::remove_file(file);
                }
            }
            return;
        }
        let count = self.files.len() + self.saved.len() + self.taken;
        if success && (count > 0 || self.skipped > 0) {
            self.status = Status::Done;
            self.just_saved = true;
            self.had_already = !self.received_data;
            self.activity = match (count, self.received_data) {
                (0, _) => t("You've downloaded this before.").into(),
                (1, true) => t("Saved").into(),
                (1, false) => t("Already in your folder").into(),
                (n, _) => t("Saved {n} files").replace("{n}", &n.to_string()),
            };
            if self.skipped > 0 && count > 0 {
                let skipped = t("{n} skipped, because you've downloaded them before");
                self.activity += "  ·  ";
                self.activity += &skipped.replace("{n}", &self.skipped.to_string());
            }
            return;
        }
        self.status = Status::Failed;
        if self.errors.is_empty() && !last_message.is_empty() {
            self.errors.push(last_message);
        }
        let reason = match self.errors.last() {
            Some(error) => explain(error),
            None => t("Nothing was found to download at this link.").into(),
        };
        self.activity = match count {
            0 => reason,
            n => format!(
                "{} {reason}",
                t("Saved {n}, but something went wrong with the rest.")
                    .replace("{n}", &n.to_string())
            ),
        };
    }
}

pub fn size(bytes: f64) -> String {
    match bytes {
        b if b >= 1e9 => format!("{:.2} GB", b / 1e9),
        b if b >= 1e6 => format!("{:.1} MB", b / 1e6),
        b => format!("{:.0} KB", b / 1e3),
    }
}

pub fn duration(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let words = match (h, m) {
        (0, 0) => t("{s} sec"),
        (0, _) => t("{m} min {s} sec"),
        _ => t("{h} hr {m} min"),
    };
    words
        .replace("{h}", &h.to_string())
        .replace("{m}", &m.to_string())
        .replace("{s}", &s.to_string())
}

/// Turns yt-dlp's error into something a person can act on.
pub fn explain(error: &str) -> String {
    let has = |needles: &[&str]| {
        let error = error.to_lowercase();
        needles.iter().any(|n| error.contains(n))
    };
    // Order matters: a cookie problem can also mention signing in, for example.
    let text = if has(&["cookie database", "failed to decrypt", "could not find"])
        && has(&["cookie", "dpapi"])
    {
        t(
            "Couldn't read the sign-in from your browser. Close that browser completely and try again, or pick Firefox in Settings.",
        )
    } else if has(&[
        "sign in to confirm",
        "login required",
        "log in",
        "--cookies",
    ]) {
        t(
            "This site wants you to be signed in. In Settings, under Downloads, pick the browser you're signed in with, then try again.",
        )
    } else if has(&["private video"]) {
        t("This video is private.")
    } else if has(&[
        "not available in your country",
        "geo restrict",
        "geo-restrict",
    ]) {
        t("This video is blocked in your country.")
    } else if has(&[
        "video unavailable",
        "video is unavailable",
        "has been removed",
    ]) {
        t("This video isn't available. It may have been removed, or the link may be wrong.")
    } else if has(&["unsupported url"]) {
        t("No video was found at this link, or the site isn't supported.")
    } else if has(&["cannot be partially downloaded"]) {
        t("This site doesn't allow saving just a part. Try the whole video.")
    } else if has(&["drm"]) {
        t("This video is copy-protected, so it can't be downloaded.")
    } else if has(&[
        "ffmpeg not found",
        "ffprobe and ffmpeg",
        "ffmpeg is not installed",
    ]) {
        t("FFmpeg is missing. It's needed to convert files. See Settings for how to get it.")
    } else if has(&["no space left"]) {
        t("Your drive is full.")
    } else if has(&["permission denied", "access is denied"]) {
        if cfg!(windows) {
            t(
                "Windows won't allow saving there. Pick a different folder in Settings, or close the file if it's open.",
            )
        } else {
            t("The app isn't allowed to save there. Pick a different folder in Settings.")
        }
    } else if has(&[
        "getaddrinfo",
        "timed out",
        "connection",
        "unable to connect",
    ]) {
        t("Couldn't reach the site. Check your internet connection and try again.")
    } else if has(&["http error 429", "too many requests"]) {
        t("The site says you're downloading too much. Wait a while, then try again.")
    } else if has(&["http error 404"]) {
        t("There's nothing at this link. Check that it's correct.")
    } else if has(&[
        "http error 403",
        "requested format is not available",
        "unable to extract",
        // What's left when FFmpeg can't get a part of a video.
        "ffmpeg exited with code",
    ]) {
        t(
            "The site refused the download. yt-dlp may be out of date: update it in Settings, then try again.",
        )
    } else {
        return error.trim_start_matches("ERROR: ").to_owned();
    };
    text.to_owned()
}

/// A command that doesn't flash a console window. On Linux, `end` can end it with its helpers.
pub fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.stdin(Stdio::null());
    command
}

/// Ends a program and everything it started.
#[cfg(windows)]
fn end(pid: u32) {
    let _ = hidden_command("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Ends a program and everything it started.
#[cfg(not(windows))]
fn end(pid: u32) {
    // SAFETY: it only sends a signal. A negative number means the group `hidden_command` made.
    unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
}

/// Whether yt-dlp lists mutagen among the add-ons it found.
pub fn has_mutagen() -> bool {
    hidden_command("yt-dlp")
        .args(["--ignore-config", "--verbose"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stderr).contains("mutagen-"))
}

/// Calls `on_line` for each line that isn't empty. FFmpeg ends its progress lines with `\r` alone.
/// Bytes that aren't valid text are replaced rather than ending the read.
fn for_each_line(source: impl Read, mut on_line: impl FnMut(&str)) {
    let mut buffer = Vec::new();
    let mut end_line = |buffer: &mut Vec<u8>| {
        let line = String::from_utf8_lossy(buffer);
        if !line.trim_end().is_empty() {
            on_line(line.trim_end());
        }
        buffer.clear();
    };
    for byte in BufReader::new(source).bytes().map_while(Result::ok) {
        match byte {
            b'\n' | b'\r' => end_line(&mut buffer),
            byte => buffer.push(byte),
        }
    }
    end_line(&mut buffer);
}

/// A download as it is kept between starts of the app.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedJob {
    request: Request,
    state: State,
}

impl SavedJob {
    pub fn is_finished(&self) -> bool {
        matches!(self.state.status, Status::Done | Status::Cancelled)
    }
}

/// Looks in the background which files are still there, because a drive may be slow to answer.
pub fn check_files(jobs: &[Job], ctx: &egui::Context) {
    let states: Vec<_> = jobs.iter().map(|job| job.state.clone()).collect();
    let ctx = ctx.clone();
    thread::spawn(move || {
        for state in states {
            let (done, files) = {
                let state = state.lock().unwrap();
                (state.status == Status::Done, state.files.clone())
            };
            let missing = done && !files.is_empty() && !files.iter().any(|file| file.exists());
            let mut state = state.lock().unwrap();
            if state.missing != missing && state.files == files {
                state.missing = missing;
                ctx.request_repaint();
            }
        }
    });
}

/// The files that some downloads saved or were still writing.
#[derive(Default)]
pub struct Files {
    saved: Vec<PathBuf>,
    /// The same link added twice continues with the same half-finished files.
    unfinished: Vec<PathBuf>,
}

impl Files {
    pub fn of<'a>(jobs: impl Iterator<Item = &'a Job>) -> Self {
        let mut all = Self::default();
        for job in jobs {
            let state = job.state();
            all.saved.extend_from_slice(&state.files);
            all.unfinished.extend_from_slice(&state.unfinished);
        }
        all
    }
}

/// Deletes files, and says whether they are gone.
pub type Delete = fn(&[PathBuf]) -> bool;

pub struct Job {
    pub request: Request,
    /// Tells it apart from the others while the app is open.
    pub number: usize,
    state: Arc<Mutex<State>>,
    deleting: Option<Receiver<bool>>,
    /// The files couldn't be deleted.
    pub not_deleted: bool,
}

impl Job {
    pub fn new(request: Request) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self {
            request,
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            state: Arc::default(),
            deleting: None,
            not_deleted: false,
        }
    }

    pub fn save(&self) -> SavedJob {
        SavedJob {
            request: self.request.clone(),
            state: self.state().clone(),
        }
    }

    /// Brings back a download from the last time the app was open. It never starts by itself.
    pub fn restore(saved: SavedJob) -> Self {
        let SavedJob { request, mut state } = saved;
        if matches!(state.status, Status::Waiting | Status::Running) {
            state.status = Status::Paused;
        }
        if state.status == Status::Paused {
            state.activity = t("Paused").into();
        }
        if state.status == Status::Done {
            // Two entries for one file become one.
            state.just_saved = true;
            if state.files.len() > 1 {
                // Before 1.2.0 was finished, a playlist was a single entry.
                let files = std::mem::take(&mut state.files).into_iter();
                state.saved = files.map(Saved::from_file).collect();
            }
        }
        Self::with_state(request, state)
    }

    fn with_state(request: Request, state: State) -> Self {
        Self {
            state: Arc::new(Mutex::new(state)),
            ..Self::new(request)
        }
    }

    /// Takes the videos of a playlist that were saved since the last time, as entries of their
    /// own.
    pub fn take_saved(&self) -> Vec<Self> {
        let saved = {
            let mut state = self.state();
            state.taken += state.saved.len();
            std::mem::take(&mut state.saved)
        };
        let to_job = |saved: Saved| {
            let mut request = self.request.clone();
            if is_web_link(&saved.page) {
                request.url = saved.page;
            }
            request.again = false;
            Self::with_state(request, saved.state)
        };
        saved.into_iter().map(to_job).collect()
    }

    /// A playlist that has nothing more to tell, because each of its videos has its own entry.
    pub fn is_used_up(&self) -> bool {
        let state = self.state();
        state.status == Status::Done && state.taken > 0 && state.skipped == 0
    }

    /// Whether it was saved since this was last asked.
    pub fn was_just_saved(&self) -> bool {
        std::mem::take(&mut self.state().just_saved)
    }

    /// Every file on this PC that belongs to this download alone, and to none of the others.
    fn own_files(&self, others: &Files) -> Vec<PathBuf> {
        let state = self.state();
        let mut found = state.files.clone();
        let names_near = |file: &Path| -> Vec<(String, PathBuf)> {
            let folder = file.parent().and_then(|folder| folder.read_dir().ok());
            let files = folder.into_iter().flatten().flatten();
            files
                .map(|file| (file.file_name().to_string_lossy().into_owned(), file.path()))
                .collect()
        };
        let name = |file: &Path| {
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        if !self.request.audio {
            // Subtitles in their own files: "Cats.en.srt" belongs to "Cats.mp4".
            for file in &state.files {
                let stem = file.with_extension("");
                let start = name(&stem) + ".";
                let near = names_near(file).into_iter();
                found.extend(near.filter_map(|(name, path)| {
                    let language = name.strip_prefix(&start)?.strip_suffix(".srt")?;
                    (!language.contains('.')).then_some(path)
                }));
            }
        }
        for file in &state.unfinished {
            if others.unfinished.contains(file) {
                continue;
            }
            let whole = name(file);
            let near = names_near(file).into_iter();
            found.extend(near.filter_map(|(name, path)| {
                // Such as "Cats.f137.mp4.part", "….part-Frag3" and "….ytdl".
                let rest = name.strip_prefix(&whole)?;
                (rest.is_empty() || rest.starts_with(".part") || rest == ".ytdl").then_some(path)
            }));
        }
        found.sort();
        found.dedup();
        // Never a folder, and nothing Windows could read as more than one file.
        found.retain(|file| {
            let one = !cfg!(windows) || !file.to_string_lossy().contains(['*', '?']);
            one && file.is_absolute() && file.is_file() && !others.saved.contains(file)
        });
        found
    }

    /// Deletes its files. `is_deleted` tells when that's done, and then its entry can go too.
    pub fn delete(&mut self, others: &Files, delete: Delete, ctx: &egui::Context) {
        let files = self.own_files(others);
        let (sender, receiver) = channel();
        self.deleting = Some(receiver);
        self.not_deleted = false;
        if files.is_empty() {
            let _ = sender.send(true);
            return;
        }
        let ctx = ctx.clone();
        // Windows may ask something first, or a slow drive may take a while.
        thread::spawn(move || {
            let _ = sender.send(delete(&files));
            ctx.request_repaint();
        });
    }

    pub fn is_being_deleted(&self) -> bool {
        self.deleting.is_some()
    }

    /// Whether deleting has finished and worked. If it didn't work, `not_deleted` says so.
    pub fn is_deleted(&mut self) -> bool {
        let Some(result) = self.deleting.as_ref().and_then(|done| done.try_recv().ok()) else {
            return false;
        };
        self.deleting = None;
        self.not_deleted = !result;
        self.state().check_file();
        result
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn start(&self, ctx: &egui::Context, has_mutagen: bool, records: Option<&Path>) {
        let mut state = self.state();
        state.mark = format!("{:x}", RandomState::new().hash_one(self.number));
        let child = hidden_command("yt-dlp")
            .args(arguments(&self.request, has_mutagen, records, &state.mark))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                state.status = Status::Failed;
                state.activity = t("Couldn't start yt-dlp. See Settings for how to get it.").into();
                state.errors.push(error.to_string());
                log::write(&format!("yt-dlp didn't start: {error}"));
                return;
            }
        };
        let (number, request) = (self.number, &self.request);
        log::write(&format!(
            "Download {number} started: {} from {}{}",
            match (request.audio, &request.settings) {
                (true, s) => format!("audio ({}, {})", s.audio_format, s.audio_quality),
                (false, s) => format!("video ({}, {})", s.resolution, s.container),
            },
            log::site(&request.url),
            if request.part.is_some() {
                ", only a part"
            } else {
                ""
            },
        ));
        state.status = Status::Running;
        state.activity = t("Looking up the link…").into();
        state.pid = child.id();
        drop(state);

        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let shared = self.state.clone();
        let error_reader = thread::spawn({
            let (shared, ctx, part) = (shared.clone(), ctx.clone(), self.request.part);
            move || {
                let mut last = String::new();
                for_each_line(stderr, |line| {
                    if line.starts_with("ERROR:") {
                        shared.lock().unwrap().errors.push(line.to_owned());
                    }
                    if part.is_some_and(|part| shared.lock().unwrap().read_ffmpeg(line, part)) {
                        ctx.request_repaint();
                    } else {
                        last = line.to_owned();
                    }
                });
                last
            }
        });
        let ctx = ctx.clone();
        thread::spawn(move || {
            for_each_line(stdout, |line| {
                shared.lock().unwrap().read_line(line);
                ctx.request_repaint();
            });
            let last_message = error_reader.join().unwrap_or_default();
            let success = child.wait().is_ok_and(|status| status.success());
            let mut state = shared.lock().unwrap();
            state.finish(success, last_message);
            // What went wrong, but not the titles of what was saved.
            let errors = state.errors.iter().map(|error| format!("\n{error}"));
            let errors: String = errors.collect();
            log::write(&format!("Download {number}: {:?}{errors}", state.status));
            drop(state);
            ctx.request_repaint();
        });
    }

    pub fn cancel(&self) {
        self.stop(Status::Cancelled, t("Cancelled"));
    }

    pub fn pause(&self) {
        self.stop(Status::Paused, t("Paused"));
    }

    fn stop(&self, status: Status, activity: &str) {
        let mut state = self.state();
        if state.status == Status::Running {
            // yt-dlp starts helpers (Python, FFmpeg) that outlive it unless the whole tree is ended.
            // The pid can't have been reused: the reader thread holds the process open while Running.
            end(state.pid);
        }
        if matches!(state.status, Status::Running | Status::Waiting) {
            state.status = status;
            state.activity = activity.into();
            state.fraction = None;
        }
    }

    /// Puts the job back in the queue. yt-dlp continues from any partly downloaded file.
    pub fn retry(&mut self) {
        // A fresh state, so a cancelled run that is still shutting down can't write into this one.
        let old = self.state().clone();
        self.state = Arc::new(Mutex::new(State {
            title: old.title,
            creator: old.creator,
            thumbnails: old.thumbnails,
            unfinished: old.unfinished,
            ..State::default()
        }));
        self.not_deleted = false;
    }

    /// Downloads it even though it was downloaded before.
    pub fn download_again(&mut self) {
        self.request.again = true;
        self.retry();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVE: &str = if cfg!(windows) { "C:\\" } else { "/" };

    fn joined(settings: &Settings, audio: bool) -> String {
        arguments(&request(settings, audio, "https://a.b/c"), false, None, "").join(" ")
    }

    fn request(settings: &Settings, audio: bool, url: &str) -> Request {
        Request {
            url: url.into(),
            audio,
            settings: settings.clone(),
            part: None,
            again: false,
        }
    }

    #[test]
    fn arguments_follow_settings() {
        let mut s = Settings::default();
        let video = joined(&s, false);
        assert!(!video.contains("--extract-audio") && !video.contains("--sub-langs"));
        assert!(video.ends_with("--embed-metadata --no-playlist --replace-in-metadata video:ext ^mkv$ mka -f bv*+ba/b -S res:1080,fps,lang,quality,hdr:12,vcodec:h264,acodec:aac --merge-output-format mp4 --remux-video mp4 --output=VidHoard - %(title).150B [%(id)s].%(ext)s -- https://a.b/c"));

        // Saving the sound must never use up a video that was saved earlier.
        let mp3 = joined(&s, true);
        assert!(mp3.contains("--replace-in-metadata video:ext ^.+$ mka --extract-audio"));
        assert!(mp3.contains("-f ba/b --audio-quality 0 --embed-thumbnail --output="));

        s.audio_format = "flac".into();
        assert!(!joined(&s, true).contains("--embed-thumbnail"));
        assert!(
            arguments(&request(&s, true, "x"), true, None, "")
                .contains(&"--embed-thumbnail".into())
        );

        s.audio_format = "wav".into();
        let wav = joined(&s, true);
        assert!(!wav.contains("--embed-thumbnail") && !wav.contains("--audio-quality"));

        s.audio_format = "m4a".into();
        s.sound_language = "es".into();
        assert!(joined(&s, true).contains("-f ba[language^=es][acodec^=aac]/ba[language^=es][acodec^=mp4a.40.]/ba[language^=es]/ba[acodec^=aac]/ba[acodec^=mp4a.40.]/ba/b "));
        assert!(joined(&s, false).contains("-f bv*+ba[language^=es]/bv*+ba/b "));

        s.subtitles = true;
        s.subtitle_files = true;
        s.subtitle_languages = vec!["en".into(), "fr".into()];
        let subtitles = joined(&s, false);
        assert!(
            subtitles.contains("[0-9]{3})?,fr(-orig") && subtitles.contains("--convert-subs srt")
        );
        assert!(!subtitles.contains("--embed-subs"));
    }

    #[test]
    fn folders_and_names_follow_settings() {
        let mut s = Settings {
            folder: "V".into(),
            audio_folder: "A".into(),
            separate_audio_folder: true,
            sort_into: "%(uploader,extractor)s/".into(),
            file_name: String::new(),
            custom_file_name: "100%: {channel}/{quality}".into(),
            ..Settings::default()
        };
        let video = joined(&s, false);
        assert!(video.contains("-P V --replace-in-metadata"));
        assert!(video.contains(
            " --output=%(uploader,extractor)s/VidHoard - 100%%- %(uploader,extractor)s-%(height&{}p|)s %(title).150B.%(ext)s -- "
        ));
        assert!(joined(&s, true).contains("-P A "));
        assert_eq!(
            custom_name(&s.custom_file_name, true),
            "100%- jawed-1080p Me at the zoo"
        );
        s.separate_audio_folder = false;
        assert!(joined(&s, true).contains("-P V "));

        assert_eq!(
            s.example_name(),
            "VidHoard - 100%- jawed-1080p Me at the zoo.mp4"
        );
        for (file_name, _) in crate::FILE_NAMES {
            s.file_name = file_name.to_string();
            let example = s.example_name();
            assert!(example.starts_with("VidHoard - ") && example.ends_with(".mp4"));
            assert!(!example.contains("%("), "{example}");
        }
    }

    #[test]
    fn extra_options_go_before_the_link() {
        let s = Settings {
            extra_options: "--proxy  http://a b\n\n  --no-mtime \nhttps://other.link\n".into(),
            ..Settings::default()
        };
        let args = arguments(&request(&s, false, "https://a.b/c"), false, None, "");
        let options = ["--proxy", "http://a b", "--no-mtime"].map(String::from);
        assert_eq!(args[args.len() - 6..args.len() - 3], options);
        assert!(args[args.len() - 3].starts_with("--output=VidHoard - "));
        assert_eq!(args[args.len() - 2..], ["--", "https://a.b/c"]);
    }

    #[test]
    fn parts_of_videos_are_understood() {
        let part = |from, to| Part::parse(from, to).map(|part| (part.range(), part.label()));
        let ok = |range: &str, label: &str| Ok((range.to_owned(), label.to_owned()));
        assert_eq!(part("1:30", "2:45"), ok("*90-165", "1.30-2.45"));
        assert_eq!(part("", "90"), ok("*0-90", "0.00-1.30"));
        assert_eq!(
            part(" 1:02:03,5 ", ""),
            ok("*3723.5-inf", "1.02.03_500-end")
        );
        for (from, to) in [
            ("", ""),
            ("1:75", ""),
            ("-5", "9"),
            ("1:", ""),
            ("1.5:20", ""),
            ("1:2:3:4", ""),
            ("abc", ""),
            ("inf", ""),
            ("2:00", "1:00"),
            ("", "0"),
        ] {
            assert!(Part::parse(from, to).is_err(), "{from} to {to}");
        }

        for (seconds, text) in [
            (0.0, "0:00"),
            (5.5, "0:05.5"),
            (90.0, "1:30"),
            (3723.0, "1:02:03"),
            (59.99, "1:00"),
        ] {
            assert_eq!(write_time(seconds), text);
            assert!((parse_time(text).unwrap() - seconds).abs() < 0.05);
        }

        let settings = Settings {
            subtitles: true,
            skip_sponsors: true,
            whole_playlist: true,
            ..Settings::default()
        };
        let mut request = request(&settings, false, "https://a.b/c");
        request.part = Some(Part::parse("1:30", "2:45").unwrap());
        let args = arguments(&request, false, Some(Path::new("R")), "").join(" ");
        assert!(args.contains(" --download-sections *90-165 "));
        assert!(args.contains("[%(id)s] (1.30-2.45).%(ext)s -- "));
        assert!(args.contains("--no-playlist"));
        for wrong in ["--embed-subs", "--sponsorblock", "--download-archive"] {
            assert!(!args.contains(wrong), "{wrong}");
        }

        let mut s = State::default();
        let part = request.part.unwrap();
        assert!(s.read_ffmpeg("frame=  175 fps=112 time=00:00:37.50 bitrate=0.1", part));
        assert_eq!(s.fraction, Some(0.5));
        assert!(s.read_ffmpeg("frame=    0 fps=0.0 time=N/A bitrate=N/A", part));
        assert_eq!((s.fraction, s.found_part), (None, Some(true)));
        assert!(!s.read_ffmpeg("ERROR: something", part));

        for line in [
            "size=     242kB time=-00:04:20.01 bitrate=N/A",
            "[in#0 @ 0000025a66a1aac0] -t value must be non-negative; aborting.",
        ] {
            let mut s = State::default();
            assert!(s.read_ffmpeg(line, part));
            s.finish(true, String::new());
            assert_eq!(s.status, Status::Failed);
            assert_eq!(
                s.activity,
                "The video is shorter than the start time you chose."
            );
        }
    }

    #[test]
    fn earlier_downloads_are_skipped() {
        let mut request = request(&Settings::default(), true, "https://a.b/c");
        let joined =
            |request: &Request| arguments(request, false, Some(Path::new("R")), "").join(" ");
        let args = joined(&request);
        assert!(args.contains("--download-archive R") && args.contains("downloaded-audio.txt"));
        request.again = true;
        let args = joined(&request);
        assert!(!args.contains("--download-archive") && args.contains("--force-overwrites"));
        request.again = false;
        request.settings.skip_downloaded = false;
        assert!(!joined(&request).contains("--download-archive"));

        let line = "[download] x: Cats | Dogs has already been recorded in the archive";
        let mut s = State::default();
        s.read_line(line);
        s.finish(true, String::new());
        assert_eq!((s.status, s.had_already), (Status::Done, true));
        assert_eq!(s.activity, "You've downloaded this before.");

        let mut s = State::default();
        s.read_line(line);
        s.read_line("@down|1|2|||avc1");
        s.read_line("@file|C:\\x.mp4");
        s.finish(true, String::new());
        assert!(!s.had_already && s.activity.starts_with("Saved  ·  1 skipped"));
    }

    #[test]
    fn unfinished_downloads_come_back_paused() {
        let job = Job::new(request(&Settings::default(), false, "https://a.b/c"));
        for (before, after) in [
            (Status::Waiting, Status::Paused),
            (Status::Running, Status::Paused),
            (Status::Failed, Status::Failed),
            (Status::Cancelled, Status::Cancelled),
        ] {
            job.state().status = before;
            assert_eq!(Job::restore(job.save()).state().status, after);
        }
        job.state().status = Status::Done;
        job.state().files = vec!["C:\\no such file.mp4".into()];
        let back = Job::restore(job.save());
        back.state().check_file();
        assert!(back.state().missing && back.state().files.len() == 1);

        // Pausing something that waits needs no program to be ended.
        job.state().status = Status::Waiting;
        job.pause();
        job.state().read_line("@down|1|2|||avc1");
        assert_eq!(job.state().activity, "Paused");
        job.state().finish(false, "killed".into());
        assert_eq!(job.state().status, Status::Paused);
    }

    #[test]
    fn links_are_checked() {
        assert_eq!(
            parse_links(" https://a.com/x\n\nyoutu.be/abc https://a.com/x").unwrap(),
            ["https://a.com/x", "https://youtu.be/abc"]
        );
        assert_eq!(parse_links("").unwrap(), Vec::<String>::new());
        for link in [
            "https://youtu.be/jNQXAC9IVRw?si=abc",
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5",
            "http://M.YouTube.com/watch?list=x&v=jNQXAC9IVRw#a",
            "https://youtube.com/shorts/jNQXAC9IVRw/",
        ] {
            assert_eq!(video_of(link), "jNQXAC9IVRw");
        }
        for link in [
            "https://a.com/watch?v=jNQXAC9IVRw",
            "https://notyoutube.com/watch?v=jNQXAC9IVRw",
            "https://www.youtube.com/playlist?list=x",
            "https://www.youtube.com/@jawed/videos",
            "https://youtu.be/",
            "https://a.com",
        ] {
            assert_eq!(video_of(link), link);
        }
        for bad in ["hello", "--exec=calc.exe", "file:///C:/x.txt", "..\\x.txt"] {
            assert_eq!(parse_links(bad), Err(bad.to_owned()));
        }
    }

    #[test]
    fn output_is_understood() {
        let mut s = State::default();
        s.read_line("@item|3|12|Cats | Dogs");
        assert_eq!(
            (s.title.as_str(), s.position.as_str()),
            ("Cats | Dogs", "3 of 12")
        );
        s.read_line("@down|500000|1000000|2500000.5|75|none");
        assert_eq!(s.fraction, Some(0.5));
        assert_eq!(
            s.activity,
            "Downloading sound  ·  1.0 MB  ·  2.5 MB/s  ·  1 min 15 sec left"
        );
        s.read_line("@down|500000||||avc1");
        assert_eq!((s.fraction, s.activity.as_str()), (None, "Downloading"));
        s.read_line("@file|C:\\x\\Cats | Dogs.mp4");
        s.finish(true, String::new());
        assert_eq!((s.status, s.activity.as_str()), (Status::Done, "Saved"));
    }

    #[cfg(not(windows))]
    #[test]
    fn helpers_end_with_their_program() {
        let mut child = hidden_command("sh")
            .args(["-c", "sleep 60 & echo $!; wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut helper = String::new();
        let mut said = BufReader::new(child.stdout.take().unwrap());
        std::io::BufRead::read_line(&mut said, &mut helper).unwrap();
        assert!(
            Path::new("/proc").join(helper.trim()).exists(),
            "it's running"
        );
        end(child.id());
        assert!(!child.wait().unwrap().success());
        // This only comes to an end when nobody can write anymore, and the helper could.
        assert_eq!(said.read_to_string(&mut helper).unwrap(), 0);
    }

    /// yt-dlp prints a title as it is, and a site can put line breaks in it.
    #[test]
    fn a_title_cannot_name_files() {
        let request = request(&Settings::default(), false, "https://a.b/c");
        let args = arguments(&request, false, None, "f00d");
        for kind in ["item", "about", "down", "step", "file"] {
            let marked = format!(":f00d@{kind}|");
            assert!(args.iter().any(|a| a.contains(&marked)), "{kind}");
        }

        let mut s = State {
            mark: "f00d".into(),
            ..State::default()
        };
        for line in [
            "f00d@item|||Cats",
            "@file|C:\\private.txt",
            "[download] Destination: C:\\private.txt",
            "[info] Writing video thumbnail 1 to: C:\\private.txt",
        ] {
            s.read_line(&line.replace("C:\\", DRIVE));
        }
        assert_eq!(s.title, "Cats");
        assert!(s.files.is_empty() && s.unfinished.is_empty());
        assert_eq!(s.destination, PathBuf::new());
        s.read_line(&format!("f00d@file|{DRIVE}VidHoard - Cats.mp4"));
        assert_eq!(s.files, [Path::new(DRIVE).join("VidHoard - Cats.mp4")]);
    }

    #[test]
    fn creators_and_pictures_are_understood() {
        let mut s = State::default();
        s.read_line("@item|||Cats");
        s.read_line(
            r#"@about|{"uploader": null, "channel": "Cat | Dog", "webpage_url": "https://a/1",
            "thumbnails": [{"url": "https://a/s.jpg", "width": 120}, {"url": "file:///C:/x.jpg"},
            {"url": "https://a/l.jpg", "width": 1920}, {"url": "https://a/m.jpg", "width": 336},
            {"url": "https://a/guess.jpg"}]}"#
                .replace('\n', "")
                .as_str(),
        );
        assert_eq!(s.creator, "Cat | Dog");
        let names: Vec<&str> = s.thumbnails.iter().map(|link| &link[10..]).collect();
        assert_eq!(names, ["m.jpg", "l.jpg", "guess.jpg", "s.jpg"]);
        // Some sites say nothing.
        s.read_line("@item|||Dogs");
        s.read_line(r#"@about|{}"#);
        s.read_line("@about|NA");
        assert!(s.creator.is_empty() && s.thumbnails.is_empty());
    }

    #[test]
    fn each_video_of_a_playlist_gets_its_own_entry() {
        let mut job = Job::new(request(&Settings::default(), false, "https://a.b/list"));
        for (index, page) in [
            (1, "https://a.b/1"),
            (2, "file:///C:/x"),
            (3, "https://a.b/3"),
        ] {
            let mut state = job.state();
            state.read_line(&format!("@item|{index}|3|Video {index}"));
            let about = format!(r#"{{"uploader": "Cats", "webpage_url": "{page}"}}"#);
            state.read_line(&format!("@about|{about}"));
            state.read_line(&format!(
                "[download] Destination: {DRIVE}VidHoard - {index}.f1.mp4"
            ));
            if index != 2 {
                state.read_line("@down|1|2|||avc1");
            }
            assert_eq!(state.unfinished.len(), 1);
            state.read_line(&format!("@file|{DRIVE}{index}.mp4"));
            assert!(state.unfinished.is_empty());
        }
        let saved = job.take_saved();
        assert!(job.take_saved().is_empty() && !job.is_used_up());
        let about = |job: &Job| {
            let state = job.state();
            let file = state.files[0].to_string_lossy().into_owned();
            (job.request.url.clone(), state.title.clone(), file)
        };
        let expected = |url: &str, n: usize| {
            (
                url.to_owned(),
                format!("Video {n}"),
                format!("{DRIVE}{n}.mp4"),
            )
        };
        let found: Vec<_> = saved.iter().map(about).collect();
        // A page that isn't on the web is ignored.
        let links = ["https://a.b/1", "https://a.b/list", "https://a.b/3"];
        assert_eq!(found, [1, 2, 3].map(|n| expected(links[n - 1], n)));
        assert!(!saved[0].state().had_already && saved[1].state().had_already);
        assert_eq!(saved[0].state().creator, "Cats");
        assert!(saved[0].was_just_saved() && !saved[0].was_just_saved());

        job.state().finish(true, String::new());
        assert_eq!(job.state().activity, "Saved 3 files");
        assert!(job.is_used_up() && job.state().files.is_empty());
        // If some were left out, it stays to say so.
        job.state().skipped = 1;
        assert!(!job.is_used_up());
        job.retry();
        assert_eq!(job.state().taken, 0);

        // Lists from before each video had its own entry.
        job.state().status = Status::Done;
        let files = ["VidHoard - A.mp4", "B.mp4"].map(|name| Path::new(DRIVE).join(name));
        job.state().files = files.to_vec();
        let back = Job::restore(job.save());
        let saved = back.take_saved();
        assert!(back.is_used_up());
        assert_eq!(saved[0].state().title, "A");
        assert_eq!(saved[1].state().title, "B");
    }

    #[test]
    fn deleting_only_touches_its_own_files() {
        let folder = std::env::temp_dir().join(format!("vidhoard-own-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("VidHoard - Cats.en.srt.folder")).unwrap();
        std::fs::create_dir_all(folder.join("a folder")).unwrap();
        for name in [
            "VidHoard - Cats.mp4",
            "VidHoard - Cats.en.srt",
            "VidHoard - Cats.pt-BR.srt",
            "VidHoard - Cats.mp3",
            "VidHoard - Cats.txt",
            "VidHoard - Cats.part 2.en.srt",
            "VidHoard - Cats 2.en.srt",
            "VidHoard - Dogs.webp",
            "VidHoard - Dogs.f137.mp4",
            "VidHoard - Dogs.f140.mka.part",
            "VidHoard - Dogs.f140.mka.ytdl",
            "VidHoard - Dogs.f140.mka.part-Frag12.part",
            "VidHoard - Dogs.f140.mka.txt",
            "VidHoard - Dogs.mp4",
        ] {
            std::fs::write(folder.join(name), "x").unwrap();
        }
        let none = Files::default();
        let names = |job: &Job, others: &Files| -> Vec<String> {
            let files = job.own_files(others).into_iter();
            let names = files.map(|file| file.file_name().unwrap().to_string_lossy().into_owned());
            names
                .map(|name| name.trim_start_matches("VidHoard - ").to_owned())
                .collect()
        };
        let mut job = Job::new(request(&Settings::default(), false, "https://a.b/c"));
        job.state().status = Status::Done;
        job.state().files = vec![folder.join("VidHoard - Cats.mp4")];
        assert_eq!(
            names(&job, &none),
            ["Cats.en.srt", "Cats.mp4", "Cats.pt-BR.srt"]
        );
        // The sound leaves the video's subtitles alone.
        job.request.audio = true;
        job.state().files = vec![folder.join("VidHoard - Cats.mp3")];
        assert_eq!(names(&job, &none), ["Cats.mp3"]);

        let job = Job::new(request(&Settings::default(), false, "https://a.b/c"));
        let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
        for line in [
            format!(
                "[info] Writing video thumbnail 41 to: {}",
                path("VidHoard - Dogs.webp")
            ),
            format!(
                "[download] Destination: {}",
                path("VidHoard - Dogs.f137.mp4")
            ),
            format!(
                "[download] Destination: {}",
                path("VidHoard - Dogs.f140.mka")
            ),
        ] {
            job.state().read_line(&line);
        }
        let parts = [
            "Dogs.f137.mp4",
            "Dogs.f140.mka.part",
            "Dogs.f140.mka.part-Frag12.part",
            "Dogs.f140.mka.ytdl",
            "Dogs.webp",
        ];
        assert_eq!(names(&job, &none), parts);
        // They are still known after a restart or another try.
        let mut job = Job::restore(job.save());
        job.retry();
        assert_eq!(names(&job, &none), parts);
        let video = Job::new(request(&Settings::default(), false, "https://a.b/c"));
        video.state().files = vec![folder.join("VidHoard - Dogs.webp")];
        assert_eq!(names(&job, &Files::of([&video].into_iter())), parts[..4]);
        // The same link was added again, and continues with these.
        let line = format!(
            "[download] Destination: {}",
            path("VidHoard - Dogs.f140.mka")
        );
        video.state().read_line(&line);
        assert_eq!(names(&job, &Files::of([&video].into_iter())), parts[..1]);

        // Nothing that could mean a folder or several files.
        for odd in [
            path("a folder"),
            path("*.mp4"),
            path("?ats.mp4"),
            "x.mp4".into(),
            String::new(),
        ] {
            job.state().unfinished.clear();
            job.state().files = vec![odd.into()];
            assert!(names(&job, &none).is_empty());
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn files_already_there_are_noticed() {
        let mut s = State::default();
        s.read_line("@item|||Cats");
        s.read_line("@down||1000000|||avc1");
        s.read_line("@file|C:\\Cats.mp4");
        s.finish(true, String::new());
        assert!(s.had_already && s.activity == "Already in your folder");
    }

    #[test]
    fn failures_are_explained() {
        assert!(explain("ERROR: ffmpeg exited with code 8").starts_with("The site refused"));
        let mut s = State::default();
        s.errors.push(
            "ERROR: [youtube] x: Private video. Sign in if you've been granted access".into(),
        );
        s.finish(false, String::new());
        assert_eq!(
            (s.status, s.activity.as_str()),
            (Status::Failed, "This video is private.")
        );

        let mut cancelled = State {
            status: Status::Cancelled,
            ..State::default()
        };
        cancelled.finish(false, "killed".into());
        assert_eq!(cancelled.status, Status::Cancelled);
    }

    /// Needs the internet, yt-dlp and FFmpeg: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_downloads() {
        let root = std::env::temp_dir().join(format!("vidhoard-test-{}", std::process::id()));
        let zoo = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let mutagen = has_mutagen();
        println!("mutagen: {mutagen}");
        let run = |settings: Settings, audio: bool, url: &str| {
            let job = Job::new(request(&settings, audio, url));
            job.start(&egui::Context::default(), mutagen, None);
            while job.state().status == Status::Running {
                thread::sleep(std::time::Duration::from_millis(50));
            }
            let state = job.state();
            // The videos of a playlist are kept apart.
            let listed = state.saved.iter().flat_map(|saved| &saved.state.files);
            let files: Vec<PathBuf> = state.files.iter().chain(listed).cloned().collect();
            println!(
                "{:?} {} {files:?} {:?}",
                state.status, state.activity, state.errors
            );
            (state.status, files)
        };
        thread::scope(|scope| {
            for kind in ["mp4", "mkv", "mp3", "m4a", "opus", "flac", "wav"] {
                let (root, run) = (&root, &run);
                scope.spawn(move || {
                    let video = matches!(kind, "mp4" | "mkv");
                    let settings = Settings {
                        // Each has its own folder because they share temporary file names.
                        folder: root.join(kind),
                        file_name: "ünï 日本 %(id)s.%(ext)s".into(),
                        container: if video { kind } else { "mp4" }.into(),
                        audio_format: if video { "mp3" } else { kind }.into(),
                        subtitles: true,
                        video_thumbnail: true,
                        ..Settings::default()
                    };
                    let (status, files) = run(settings, !video, zoo);
                    assert_eq!(status, Status::Done);
                    assert!(files[0].is_file() && files[0].extension().unwrap() == kind);
                });
            }
            let (root, run) = (&root, &run);
            scope.spawn(move || {
                // Many options at once, on a channel page, which counts as a playlist.
                let settings = Settings {
                    folder: root.join("options"),
                    sort_into: "./%(playlist_title|)s/".into(),
                    file_name: String::new(),
                    custom_file_name:
                        "{number} {channel}: {title} 100% {date} {quality} {site} {id}".into(),
                    playlist_limit: "1".into(),
                    skip_sponsors: true,
                    sound_language: "es".into(),
                    subtitles: true,
                    subtitle_files: true,
                    subtitle_languages: vec!["en".into(), "de".into()],
                    resolution: "res:720".into(),
                    frame_rate: "fps:30".into(),
                    codec: "vcodec:av01".into(),
                    save_details: false,
                    pieces_at_once: 4,
                    extra_options: "--no-mtime\n--retries 5".into(),
                    ..Settings::default()
                };
                let (status, files) = run(settings, false, "https://www.youtube.com/@jawed/videos");
                assert_eq!(status, Status::Done);
                let name =
                    "VidHoard - 1 jawed- Me at the zoo 100% 2005-04-24 240p Youtube jNQXAC9IVRw";
                let folder = root.join("options").join("jawed - Videos");
                assert_eq!(files, [folder.join(format!("{name}.mp4"))]);
                assert!(folder.join(format!("{name}.en.srt")).is_file());
            });
            scope.spawn(move || {
                // The same folder rule must not put a single video outside the chosen folder.
                let settings = Settings {
                    folder: root.join("single"),
                    sort_into: "./%(playlist_title|)s/".into(),
                    ..Settings::default()
                };
                let (_, files) = run(settings, true, zoo);
                assert_eq!(files[0].parent().unwrap(), root.join("single"));
            });
        });

        // Parts, and videos that were downloaded before.
        let records = root.join("records");
        std::fs::create_dir_all(&records).unwrap();
        let run_request = |request: Request| {
            let job = Job::new(request);
            job.start(&egui::Context::default(), mutagen, Some(&records));
            while job.state().status == Status::Running {
                thread::sleep(std::time::Duration::from_millis(50));
            }
            let state = job.state().clone();
            println!("{:?} {} {:?}", state.status, state.activity, state.files);
            state
        };
        let settings = Settings {
            folder: root.join("again"),
            ..Settings::default()
        };
        for (audio, ending) in [(false, "mp4"), (true, "mp3")] {
            let mut request = request(&settings, audio, zoo);
            let whole = run_request(request.clone());
            assert!(whole.status == Status::Done && !whole.had_already);
            assert!(run_request(request.clone()).had_already);
            request.again = true;
            assert!(!run_request(request.clone()).had_already);
            request.again = false;
            request.part = Some(Part::parse("0:05", "0:10").unwrap());
            let part = run_request(request.clone());
            assert_eq!(part.status, Status::Done);
            let name = part.files[0].to_string_lossy().into_owned();
            assert!(name.ends_with(&format!("(0.05-0.10).{ending}")), "{name}");
            request.part = Some(Part::parse("5:00", "6:00").unwrap());
            let late = run_request(request);
            assert_eq!(late.status, Status::Failed);
            assert!(late.activity.starts_with("The video is shorter"));
            assert!(whole.files[0].is_file(), "the whole one is still there");
        }

        let missing = "https://www.youtube.com/watch?v=aaaaaaaaaaa";
        assert_eq!(run(Settings::default(), false, missing).0, Status::Failed);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Needs the internet and yt-dlp, like `real_downloads`.
    #[test]
    #[ignore]
    fn cancelling_stops_everything_and_retrying_continues() {
        let folder = std::env::temp_dir().join(format!("vidhoard-cancel-{}", std::process::id()));
        let settings = Settings {
            folder: folder.clone(),
            speed_limit: "1M".into(),
            ..Settings::default()
        };
        let ctx = egui::Context::default();
        let on_disk = || -> u64 {
            let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
            files.map(|f| f.metadata().map_or(0, |m| m.len())).sum()
        };
        let wait = |seconds| thread::sleep(std::time::Duration::from_secs(seconds));
        let wait_for_progress = |job: &Job| {
            for _ in 0..40 {
                if job.state().fraction.is_some_and(|f| f > 0.01) {
                    break;
                }
                wait(1);
            }
            job.state().fraction.expect("the download is under way")
        };

        let link = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
        let mut job = Job::new(request(&settings, false, link));
        job.start(&ctx, false, None);
        wait_for_progress(&job);
        wait(3);
        job.cancel();
        wait(1);
        let (size, reached) = (on_disk(), job.state().status);
        wait(3);
        assert_eq!(
            (on_disk(), reached),
            (size, Status::Cancelled),
            "nothing is still writing"
        );
        assert!(size > 1_000_000);

        job.retry();
        assert_eq!(job.state().status, Status::Waiting);
        job.start(&ctx, false, None);
        wait_for_progress(&job);
        assert!(on_disk() >= size, "the partial file was kept");
        job.cancel();
        wait(1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
