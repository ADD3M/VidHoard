//! Everything that talks to yt-dlp: building its arguments, running it and reading its output.

use std::{
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard},
    thread,
};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::languages::t;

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

    /// Empty means the same as Windows.
    pub language: String,
    pub sound_language: String,
    pub subtitle_languages: Vec<String>,

    pub theme: egui::ThemePreference,
    pub accent: String,
    pub text_size: f32,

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
        let home = std::env::home_dir().unwrap_or_default();
        Self {
            folder: home.join("Downloads"),
            separate_audio_folder: false,
            audio_folder: home.join("Music"),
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
            language: String::new(),
            sound_language: String::new(),
            subtitle_languages: vec!["en".into()],
            theme: egui::ThemePreference::System,
            accent: "mint".into(),
            text_size: 1.0,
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

fn arguments(s: &Settings, audio: bool, url: &str, has_mutagen: bool) -> Vec<String> {
    let mut args: Vec<String> = [
        "--ignore-config",
        "--encoding",
        "utf-8",
        "--color",
        "never",
        "--newline",
        "--progress",
        "--print",
        "before_dl:@item|%(playlist_index|)s|%(n_entries|)s|%(title)s",
        "--print",
        "after_move:@file|%(filepath)s",
        "--progress-template",
        "download:@down|%(progress.downloaded_bytes|)s|%(progress.total_bytes,progress.total_bytes_estimate|)s|%(progress.speed|)s|%(progress.eta|)s|%(info.vcodec|)s",
        "--progress-template",
        "postprocess:@step|%(progress.postprocessor)s",
    ]
    .map(String::from)
    .to_vec();
    let mut add = |new: &[&str]| args.extend(new.iter().map(|a| a.to_string()));

    let mut name = s.sort_into.clone();
    if s.file_name.is_empty() {
        name += &custom_name(&s.custom_file_name, false);
        name += ".%(ext)s";
    } else {
        name += &s.file_name;
    }
    add(&["-P", &s.folder_for(audio).to_string_lossy(), "-o", &name]);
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
    add(&[if s.whole_playlist {
        "--yes-playlist"
    } else {
        "--no-playlist"
    }]);
    if !s.playlist_limit.is_empty() {
        add(&["--playlist-end", &s.playlist_limit]);
    }
    if s.skip_sponsors && !s.skipped_parts.is_empty() {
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
        if s.subtitles && !s.subtitle_languages.is_empty() {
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
    // One option per line: its name, then everything after the first space as its value.
    for line in s.extra_options.lines().map(str::trim) {
        if line.starts_with('-') {
            match line.split_once(char::is_whitespace) {
                Some((option, value)) => add(&[option, value.trim_start()]),
                None => add(&[line]),
            }
        }
    }
    // Everything after "--" is a link, even if it starts with a dash.
    add(&["--", url]);
    args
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

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Status {
    #[default]
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Default)]
pub struct State {
    pub status: Status,
    pub title: String,
    /// "3 of 12" when downloading a playlist.
    pub position: String,
    pub activity: String,
    /// 0 to 1, or `None` when the size isn't known.
    pub fraction: Option<f32>,
    pub files: Vec<PathBuf>,
    pub errors: Vec<String>,
    received_data: bool,
    pid: u32,
}

impl State {
    /// Handles one line of yt-dlp output, in the formats set up by `arguments`.
    fn read_line(&mut self, line: &str) {
        let Some((kind, rest)) = line.split_once('|') else {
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
                self.title = parts.next().unwrap_or("").to_owned();
                self.activity = t("Starting…").into();
                self.fraction = None;
            }
            "@down" => {
                self.received_data = true;
                let parts: Vec<&str> = rest.split('|').collect();
                let number = |i: usize| parts.get(i).and_then(|p| p.parse::<f64>().ok());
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
            "@file" => self.files.push(rest.into()),
            _ => {}
        }
    }

    fn finish(&mut self, success: bool, last_message: String) {
        self.fraction = None;
        self.position.clear();
        if self.status == Status::Cancelled {
            return;
        }
        if success && !self.files.is_empty() {
            self.status = Status::Done;
            self.activity = match (self.files.len(), self.received_data) {
                (1, true) => t("Saved").into(),
                (1, false) => t("Already in your folder").into(),
                (n, _) => t("Saved {n} files").replace("{n}", &n.to_string()),
            };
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
        self.activity = match self.files.len() {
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

fn duration(seconds: u64) -> String {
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
fn explain(error: &str) -> String {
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
        t(
            "Windows won't allow saving there. Pick a different folder in Settings, or close the file if it's open.",
        )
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
    ]) {
        t(
            "The site refused the download. yt-dlp may be out of date: update it in Settings, then try again.",
        )
    } else {
        return error.trim_start_matches("ERROR: ").to_owned();
    };
    text.to_owned()
}

/// A command that doesn't flash a console window.
pub fn hidden_command(program: &str) -> Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

/// Whether yt-dlp lists mutagen among the add-ons it found.
pub fn has_mutagen() -> bool {
    hidden_command("yt-dlp")
        .args(["--ignore-config", "--verbose"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stderr).contains("mutagen-"))
}

/// Calls `on_line` for each line. Bytes that aren't valid text are replaced rather than ending the read.
fn for_each_line(source: impl Read, mut on_line: impl FnMut(&str)) {
    let mut source = BufReader::new(source);
    let mut buffer = Vec::new();
    while matches!(source.read_until(b'\n', &mut buffer), Ok(n) if n > 0) {
        on_line(String::from_utf8_lossy(&buffer).trim_end());
        buffer.clear();
    }
}

pub struct Job {
    pub url: String,
    pub audio: bool,
    settings: Settings,
    state: Arc<Mutex<State>>,
}

impl Job {
    pub fn new(settings: &Settings, audio: bool, url: String) -> Self {
        Self {
            settings: settings.clone(),
            url,
            audio,
            state: Arc::default(),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn start(&self, ctx: &egui::Context, has_mutagen: bool) {
        let mut state = self.state();
        let child = hidden_command("yt-dlp")
            .args(arguments(
                &self.settings,
                self.audio,
                &self.url,
                has_mutagen,
            ))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                state.status = Status::Failed;
                state.activity = t("Couldn't start yt-dlp. See Settings for how to get it.").into();
                state.errors.push(error.to_string());
                return;
            }
        };
        state.status = Status::Running;
        state.activity = t("Looking up the link…").into();
        state.pid = child.id();
        drop(state);

        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let shared = self.state.clone();
        let error_reader = thread::spawn({
            let shared = shared.clone();
            move || {
                let mut last = String::new();
                for_each_line(stderr, |line| {
                    if line.starts_with("ERROR:") {
                        shared.lock().unwrap().errors.push(line.to_owned());
                    }
                    if !line.is_empty() {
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
            shared.lock().unwrap().finish(success, last_message);
            ctx.request_repaint();
        });
    }

    pub fn cancel(&self) {
        let mut state = self.state();
        if state.status == Status::Running {
            // yt-dlp starts helpers (Python, FFmpeg) that outlive it unless the whole tree is ended.
            // The pid can't have been reused: the reader thread holds the process open while Running.
            let _ = hidden_command("taskkill")
                .args(["/T", "/F", "/PID", &state.pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if matches!(state.status, Status::Running | Status::Waiting) {
            state.status = Status::Cancelled;
            state.activity = t("Cancelled").into();
            state.fraction = None;
        }
    }

    /// Puts the job back in the queue. yt-dlp continues from any partly downloaded file.
    pub fn retry(&mut self) {
        // A fresh state, so a cancelled run that is still shutting down can't write into this one.
        let title = std::mem::take(&mut self.state().title);
        self.state = Arc::new(Mutex::new(State {
            title,
            ..State::default()
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(settings: &Settings, audio: bool) -> String {
        arguments(settings, audio, "https://a.b/c", false).join(" ")
    }

    #[test]
    fn arguments_follow_settings() {
        let mut s = Settings::default();
        let video = joined(&s, false);
        assert!(!video.contains("--extract-audio") && !video.contains("--sub-langs"));
        assert!(video.ends_with("--embed-metadata --no-playlist -f bv*+ba/b -S res:1080,fps,lang,quality,hdr:12,vcodec:h264,acodec:aac --merge-output-format mp4 --remux-video mp4 -- https://a.b/c"));

        let mp3 = joined(&s, true);
        assert!(mp3.contains("-f ba/b --audio-quality 0 --embed-thumbnail --"));

        s.audio_format = "flac".into();
        assert!(!joined(&s, true).contains("--embed-thumbnail"));
        assert!(arguments(&s, true, "x", true).contains(&"--embed-thumbnail".into()));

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
        assert!(joined(&s, false).contains(
            "-P V -o %(uploader,extractor)s/100%%- %(uploader,extractor)s-%(height&{}p|)s %(title).150B.%(ext)s --replace-in-metadata"
        ));
        assert!(joined(&s, true).contains("-P A -o "));
        assert_eq!(
            custom_name(&s.custom_file_name, true),
            "100%- jawed-1080p Me at the zoo"
        );
        s.separate_audio_folder = false;
        assert!(joined(&s, true).contains("-P V -o "));
    }

    #[test]
    fn extra_options_go_before_the_link() {
        let s = Settings {
            extra_options: "--proxy  http://a b\n\n  --no-mtime \nhttps://other.link\n".into(),
            ..Settings::default()
        };
        let args = arguments(&s, false, "https://a.b/c", false);
        assert!(args.ends_with(
            &["--proxy", "http://a b", "--no-mtime", "--", "https://a.b/c"].map(String::from)
        ));
    }

    #[test]
    fn links_are_checked() {
        assert_eq!(
            parse_links(" https://a.com/x\n\nyoutu.be/abc https://a.com/x").unwrap(),
            ["https://a.com/x", "https://youtu.be/abc"]
        );
        assert_eq!(parse_links("").unwrap(), Vec::<String>::new());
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

    #[test]
    fn failures_are_explained() {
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
            let job = Job::new(&settings, audio, url.into());
            job.start(&egui::Context::default(), mutagen);
            while job.state().status == Status::Running {
                thread::sleep(std::time::Duration::from_millis(50));
            }
            let state = job.state();
            println!(
                "{:?} {} {:?} {:?}",
                state.status, state.activity, state.files, state.errors
            );
            (state.status, state.files.clone())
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
                let name = "1 jawed- Me at the zoo 100% 2005-04-24 240p Youtube jNQXAC9IVRw";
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

        let mut job = Job::new(
            &settings,
            false,
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into(),
        );
        job.start(&ctx, false);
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
        job.start(&ctx, false);
        wait_for_progress(&job);
        assert!(on_disk() >= size, "the partial file was kept");
        job.cancel();
        wait(1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
