// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clip;
mod download;
mod github;
mod languages;
mod log;
mod look;
mod news;
mod one_window;
mod pictures;
mod recycle;
mod tools;

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};

use clip::{Clip, Lookup};
use download::{
    Delete, Job, Part, Request, SavedJob, Settings, State, Status, hidden_command, is_lossless,
    parse_links, video_of, write_time,
};
use eframe::egui::{
    self, Align, AtomExt as _, Button, CentralPanel, Event, Frame, Id, Image, Label, Layout,
    Margin, Modal, OpenUrl, Panel, Rect, RichText, Role, ScrollArea, Sense, Spinner, Stroke,
    StrokeKind, TextEdit, ThemePreference, Ui, UserAttentionType, Vec2, ViewportBuilder,
    ViewportCommand, WidgetInfo, vec2,
};
use languages::t;
use look::{
    button_setting, card, chips, dropdown, palette, primary_button, setting, strong, switch,
    toggles,
};
use pictures::{Picture, Pictures, Source};
use serde::{Deserialize, Serialize};

const APP_NAME: &str = "VidHoard";
const MIN_SIZE: [f32; 2] = [480.0, 400.0];
/// Below this width, the tabs on the left are only symbols.
const SMALL_WINDOW: f32 = 840.0;
/// Everything in the sidebar starts this far in, so the symbols and words line up.
const SIDEBAR_INSET: f32 = 10.0;
/// The same for every tab, so nothing jumps sideways when changing between them.
const WIDEST_PAGE: f32 = 1800.0;
/// The Downloads tab gets as many columns as fit, if each is at least this wide.
const NARROWEST_DOWNLOAD: f32 = 500.0;
#[cfg(windows)]
const INSTALL_COMMAND: &str = "winget install yt-dlp.yt-dlp";
#[cfg(windows)]
const MUTAGEN_COMMAND: &str = "python -m pip install mutagen";
/// For the app's language and look.
const SAME_AS_SYSTEM: &str = if cfg!(windows) {
    "Same as Windows"
} else {
    "Same as this computer"
};

/// (what yt-dlp is given, words shown)
type Choices = [(&'static str, &'static str)];

const RESOLUTIONS: &Choices = &[
    ("res", "Best available"),
    ("res:2160", "4K"),
    ("res:1440", "1440p"),
    ("res:1080", "1080p"),
    ("res:720", "720p"),
    ("res:480", "480p"),
    ("res:360", "360p"),
];
const CONTAINERS: &Choices = &[("mp4", "MP4"), ("mkv", "MKV")];
const FRAME_RATES: &Choices = &[("fps", "Smoothest"), ("fps:30", "Up to 30 per second")];
const CODECS: &Choices = &[
    ("vcodec:h264", "Works everywhere"),
    ("vcodec:av01", "Smaller files"),
];
const AUDIO_FORMATS: &Choices = &[
    ("mp3", "MP3"),
    ("m4a", "M4A"),
    ("opus", "Opus"),
    ("flac", "FLAC"),
    ("wav", "WAV"),
    ("best", "Keep original"),
];
const AUDIO_QUALITIES: &Choices = &[
    ("0", "Best"),
    ("192K", "Good (192 kbps)"),
    ("128K", "Small file (128 kbps)"),
];
const FILE_NAMES: &Choices = &[
    ("%(title).150B [%(id)s].%(ext)s", "Title [video ID]"),
    ("%(title).150B.%(ext)s", "Title"),
    (
        "%(uploader,extractor)s - %(title).150B.%(ext)s",
        "Channel - Title",
    ),
    (
        "%(upload_date>%Y-%m-%d&{} - |)s%(title).150B.%(ext)s",
        "Date - Title",
    ),
    (
        "%(playlist_index&{} - |)s%(title).150B.%(ext)s",
        "Playlist number - Title",
    ),
    ("", "My own…"),
];
const FOLDERS: &Choices = &[
    ("", "Don't sort"),
    ("./%(uploader,extractor)s/", "One per channel"),
    // The dot matters: without it, videos outside a playlist would be saved to C:\\.
    ("./%(playlist_title|)s/", "One per playlist"),
    ("./%(extractor_key)s/", "One per website"),
];
const SPEED_LIMITS: &Choices = &[
    ("", "No limit"),
    ("1M", "1 MB per second"),
    ("2M", "2 MB per second"),
    ("5M", "5 MB per second"),
    ("10M", "10 MB per second"),
];
const PLAYLIST_LIMITS: &Choices = &[
    ("", "All"),
    ("5", "5"),
    ("10", "10"),
    ("25", "25"),
    ("50", "50"),
    ("100", "100"),
];
const SKIPPED_PARTS: &Choices = &[
    ("sponsor", "Sponsors"),
    ("selfpromo", "Self-promotion"),
    ("interaction", "Reminders to subscribe"),
    ("intro", "Intros"),
    ("outro", "End screens"),
    ("preview", "Recaps and previews"),
    ("music_offtopic", "Talking in music videos"),
];
const BROWSERS: &Choices = &[
    ("", "Don't use one"),
    ("firefox", "Firefox"),
    ("chrome", "Chrome"),
    ("edge", "Edge"),
    ("brave", "Brave"),
    ("opera", "Opera"),
    ("vivaldi", "Vivaldi"),
];
/// Languages for sound and subtitles. The app's own languages are in `languages::ALL`.
const SPOKEN_LANGUAGES: &Choices = &[
    ("en", "English"),
    ("ar", "Arabic"),
    ("zh", "Chinese"),
    ("nl", "Dutch"),
    ("fr", "French"),
    ("de", "German"),
    ("hi", "Hindi"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("es", "Spanish"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
];
const LOOKS: &[(ThemePreference, &str)] = &[
    (ThemePreference::System, SAME_AS_SYSTEM),
    (ThemePreference::Light, "Light"),
    (ThemePreference::Dark, "Dark"),
];
const TEXT_SIZES: &[(f32, &str)] = &[
    (0.9, "Small"),
    (1.0, "Normal"),
    (1.15, "Large"),
    (1.3, "Very large"),
];

/// The same choices, with the words shown in the app's language.
fn translated<T: Copy>(choices: &[(T, &'static str)]) -> Vec<(T, &'static str)> {
    choices
        .iter()
        .map(|(value, words)| (*value, t(words)))
        .collect()
}

#[cfg(test)]
fn words_in_tables() -> impl Iterator<Item = &'static str> {
    // Names, which are the same in every language.
    let same = |words: &&str| {
        !words.starts_with(|c: char| c.is_ascii_digit())
            && !["MP4", "MKV", "MP3", "M4A", "Opus", "FLAC", "WAV"].contains(words)
    };
    [
        RESOLUTIONS,
        CONTAINERS,
        FRAME_RATES,
        CODECS,
        AUDIO_FORMATS,
        AUDIO_QUALITIES,
        FILE_NAMES,
        FOLDERS,
        PLAYLIST_LIMITS,
        SKIPPED_PARTS,
        &BROWSERS[..1],
        SPOKEN_LANGUAGES,
    ]
    .into_iter()
    .flatten()
    .map(|(_, words)| *words)
    .chain(SPEED_LIMITS.iter().map(|(_, words)| *words))
    .chain(LOOKS.iter().map(|(_, words)| *words))
    .chain(TEXT_SIZES.iter().map(|(_, words)| *words))
    .chain(Section::ALL.iter().map(|(_, words)| *words))
    .chain(look::ACCENTS.iter().map(|(_, words, ..)| *words))
    .chain(
        news::NEWS
            .iter()
            .flat_map(|(_, changes)| *changes)
            .flat_map(|(title, text)| [*title, *text]),
    )
    .filter(same)
}

/// On Wayland, the desktop says when to draw. If the graphics driver queues the pictures as well,
/// the window stays a step behind on GNOME 50 without a monitor, such as over remote desktop.
/// eframe avoids that queue only when it draws with OpenGL.
#[cfg(not(windows))]
fn without_queue(mut options: eframe::NativeOptions) -> eframe::NativeOptions {
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) {
        options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    options
}

fn main() -> eframe::Result {
    tools::add_to_path();
    let Some(only_window) = one_window::claim(&tools::app_folder()) else {
        // VidHoard was open already and is in front now.
        return Ok(());
    };
    log::start(&log::folder());
    let exe = github::exe();
    github::clean_up(exe.clone());
    if eframe::storage_dir(APP_NAME).is_some_and(|folder| bring_back_settings(&folder)) {
        log::write("The settings were damaged, so the copy is used");
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([980.0, 760.0])
            .with_min_inner_size(MIN_SIZE)
            .with_icon(icon),
        ..Default::default()
    };
    #[cfg(not(windows))]
    let options = without_queue(options);
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            let saved = cc
                .storage
                .and_then(|storage| eframe::get_value(storage, eframe::APP_KEY));
            let is_new = saved.is_none();
            let mut settings: Settings = saved.unwrap_or_default();
            settings.find_moved_folders();
            let memory = cc
                .storage
                .and_then(|storage| eframe::get_value(storage, MEMORY_KEY))
                .unwrap_or_else(|| Memory {
                    // Up to 1.1.0, only the settings were saved.
                    version: if is_new { github::VERSION } else { "1.1.0" }.into(),
                    ..Memory::default()
                });
            let mut app = App::new(&cc.egui_ctx, settings, memory);
            app.records = eframe::storage_dir(APP_NAME);
            app.pictures.folder = Some(tools::app_folder().join("pictures"));
            app.pictures.keep_only(app.jobs.iter().map(picture_source));
            app.offer(copied_link());
            app.check_tools(&cc.egui_ctx);
            #[cfg(not(windows))]
            {
                one_window::answer(&tools::app_folder(), cc.egui_ctx.clone());
                follow_desktop(cc.egui_ctx.clone());
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(error) = &result {
        log::write(&format!("The window didn't open: {error}"));
    }
    log::closed();
    // Only now has everything been saved, so the new version can read it.
    if github::REOPEN.load(Ordering::Relaxed) {
        drop(only_window);
        let _ = Command::new(exe).spawn();
    }
    result
}

/// Finds out whether the desktop is light or dark, which egui only knows on Windows and macOS.
// shortcut: only asks on start, listen for `SettingChanged` if people miss that.
#[cfg(not(windows))]
fn follow_desktop(ctx: egui::Context) {
    thread::spawn(move || {
        let answer = hidden_command("dbus-send")
            .args(["--session", "--print-reply"])
            .arg("--dest=org.freedesktop.portal.Desktop")
            .arg("/org/freedesktop/portal/desktop")
            .arg("org.freedesktop.portal.Settings.Read")
            .args(["string:org.freedesktop.appearance", "string:color-scheme"])
            .output();
        let Ok(answer) = answer.map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        else {
            return;
        };
        // 1 is dark. 0 is "no preference", which is what desktops say when they're light.
        if answer.contains("uint32") {
            let dark = answer.contains("uint32 1");
            let theme = if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            };
            ctx.options_mut(|options| options.fallback_theme = theme);
            ctx.request_repaint();
        }
    });
}

/// What the app remembers between starts, apart from the settings. It's saved separately, so a
/// change to its shape can't lose anyone's settings.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    /// The version that saved this. Empty from 1.2.0, which didn't write it down.
    #[serde(default)]
    version: String,
    jobs: Vec<SavedJob>,
    /// The last copied link the app offered, so it doesn't offer it again.
    offered_link: String,
}

/// For someone who has never opened the app.
impl Default for Memory {
    fn default() -> Self {
        Self {
            version: github::VERSION.into(),
            jobs: Vec::new(),
            offered_link: String::new(),
        }
    }
}

const MEMORY_KEY: &str = "memory";

/// Where eframe saves the settings and the list of downloads, and the copy of the last good one.
/// eframe empties the file before it writes, so a full drive or a power cut can leave half of it.
fn settings_files(folder: &Path) -> (PathBuf, PathBuf) {
    (folder.join("app.ron"), folder.join("app.ron.copy"))
}

fn is_whole(file: &Path) -> bool {
    // Line breaks inside the values are written as `\n`, so only the real end looks like this.
    fs::read(file).is_ok_and(|text| text.ends_with(b"\n}"))
}

fn copy_settings(folder: &Path) {
    let (file, copy) = settings_files(folder);
    let part = folder.join("app.ron.part");
    // Renamed at the end, or a full drive could ruin the copy too.
    if is_whole(&file) && fs::copy(&file, &part).is_ok() && is_whole(&part) {
        let _ = fs::rename(&part, copy);
    }
}

/// Returns whether the copy was needed.
fn bring_back_settings(folder: &Path) -> bool {
    let (file, copy) = settings_files(folder);
    // Someone who deleted the file wants to start over.
    let damaged = file.exists() && !is_whole(&file) && is_whole(&copy);
    let brought_back = damaged && fs::rename(copy, file).is_ok();
    copy_settings(folder);
    brought_back
}
/// How many finished downloads are remembered. Unfinished ones always are.
const REMEMBERED_JOBS: usize = 1000;

fn copied_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// The link on the clipboard, if that's all there is on it.
fn copied_link() -> Option<String> {
    let text = copied_text()?;
    let link = text.trim();
    let is_link = link.starts_with("https://") || link.starts_with("http://");
    (is_link && link.len() < 2000 && !link.contains(char::is_whitespace)).then(|| link.to_owned())
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Video,
    Audio,
    Downloads,
    Settings,
}

/// The parts of the Settings tab.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    General,
    Downloads,
    Languages,
    Appearance,
    Advanced,
}

impl Section {
    const ALL: &[(Self, &str)] = &[
        (Self::General, "General"),
        (Self::Downloads, "Downloads"),
        (Self::Languages, "Languages"),
        (Self::Appearance, "Appearance"),
        (Self::Advanced, "Advanced"),
    ];
}

#[derive(Clone, Copy, PartialEq)]
enum Question {
    Close,
    Reset,
    ClearFinished,
}

#[derive(Clone, Default)]
enum Tool {
    #[default]
    Checking,
    Missing,
    Found(String),
}

#[derive(Clone, Default)]
struct Tools {
    ytdlp: Tool,
    ffmpeg: Tool,
    deno: Tool,
    mutagen: bool,
    /// The ones the app fetched itself, so it can replace them.
    ours: Vec<&'static str>,
    updating: bool,
    /// What yt-dlp said when it was asked to update itself.
    update_result: String,
    /// How much of the missing tools has been fetched, from 0 to 1.
    setup: Option<f32>,
    setup_problem: String,
    /// In bytes. 0 if the app didn't need to fetch any.
    fetched_size: u64,
}

impl Tools {
    fn find() -> Self {
        // All at once, because yt-dlp takes seconds to start.
        let (ytdlp, ffmpeg, deno, mutagen) = thread::scope(|scope| {
            let ytdlp = scope.spawn(|| version("yt-dlp", "--version", 0));
            let ffmpeg = scope.spawn(|| version("ffmpeg", "-version", 2));
            let deno = scope.spawn(|| version("deno", "--version", 1));
            let mutagen = download::has_mutagen();
            let found = |tool: thread::ScopedJoinHandle<Tool>| tool.join().unwrap_or(Tool::Missing);
            (found(ytdlp), found(ffmpeg), found(deno), mutagen)
        });
        Self {
            ytdlp,
            ffmpeg,
            deno,
            mutagen,
            ours: ["yt-dlp", "ffmpeg", "deno"]
                .into_iter()
                .filter(|program| tools::is_ours(program))
                .collect(),
            fetched_size: tools::size(&tools::folder()),
            ..Self::default()
        }
    }

    /// For whoever reads problem reports, so it's in English.
    fn versions(&self) -> String {
        let names = [
            ("yt-dlp", "yt-dlp", &self.ytdlp),
            ("ffmpeg", "FFmpeg", &self.ffmpeg),
            ("deno", "Deno", &self.deno),
        ];
        let names = names.map(|(program, name, tool)| match tool {
            Tool::Found(version) if self.ours.contains(&program) => {
                format!("{name} {version} (fetched by the app)")
            }
            Tool::Found(version) => format!("{name} {version}"),
            _ => format!("{name}: not found"),
        });
        names.join("\n")
    }

    fn missing(&self) -> Vec<&'static str> {
        [
            ("yt-dlp", &self.ytdlp),
            ("ffmpeg", &self.ffmpeg),
            ("deno", &self.deno),
        ]
        .into_iter()
        .filter(|(_, tool)| matches!(tool, Tool::Missing))
        .map(|(program, _)| program)
        .collect()
    }
}

/// Newer versions of the app and its tools.
#[derive(Clone, Default)]
struct Updates {
    checking: bool,
    /// What the last check found, shown next to its button.
    result: String,
    /// (program, its newest version)
    found: Vec<(&'static str, String)>,
    /// How far the updating is, from 0 to 1.
    progress: Option<f32>,
    problem: String,
    /// The programs that couldn't be updated, for trying again.
    failed: Vec<&'static str>,
    /// The new version of the app is in place and is used the next time it opens.
    ready: bool,
}

impl Updates {
    /// The newest version of the app itself, if it's newer than this one.
    fn find_app() -> Result<Option<(&'static str, String)>, String> {
        let newest = tools::newest(github::PAGE)?;
        Ok(tools::is_newer(&newest, github::VERSION).then_some((APP_NAME, newest)))
    }

    /// Adds what the quick check for the app itself found, unless the full check was faster.
    fn add_app(&mut self, app: (&'static str, String)) {
        if !self.found.iter().any(|(program, _)| *program == APP_NAME) {
            self.found.insert(0, app);
        }
    }

    /// Asks GitHub for newer versions. Only looks at the tools the app fetched itself.
    fn find(tools: &Tools) -> Result<Vec<(&'static str, String)>, String> {
        let mut found: Vec<_> = Self::find_app()?.into_iter().collect();
        for (program, page, tool) in [
            ("yt-dlp", "https://github.com/yt-dlp/yt-dlp", &tools.ytdlp),
            ("deno", "https://github.com/denoland/deno", &tools.deno),
        ] {
            if let Tool::Found(version) = tool
                && tools.ours.contains(&program)
                && let newest = tools::newest(page)?
                && tools::is_newer(&newest, version)
            {
                found.push((program, newest));
            }
        }
        // Deno is rarely urgent, so it isn't worth bothering anyone for on its own.
        if found.iter().all(|(program, _)| *program == "deno") {
            found.clear();
        }
        Ok(found)
    }

    /// Keeps what a check found, except what was updated while it was still looking.
    fn keep(&mut self, mut found: Vec<(&'static str, String)>, tools: &Tools) {
        found.retain(|(program, newest)| {
            let tool = match *program {
                "yt-dlp" => &tools.ytdlp,
                "deno" => &tools.deno,
                _ => return true,
            };
            !matches!(tool, Tool::Found(version) if !tools::is_newer(newest, version))
        });
        self.found = found;
    }

    fn names(&self) -> Vec<String> {
        let name = |(program, version): &(&str, String)| format!("{program} {version}");
        self.found.iter().map(name).collect()
    }
}

struct App {
    settings: Settings,
    tab: Tab,
    section: Section,
    links: String,
    link_problem: String,
    /// Whether to save only a part of the video, and the times as they were typed.
    part: bool,
    part_from: String,
    part_to: String,
    /// The video to choose a part of, and the link it belongs to.
    clip: Option<Clip>,
    clip_link: Option<String>,
    clip_link_since: Instant,
    /// A copied link to offer.
    copied_link: Option<String>,
    offered_link: String,
    jobs: Vec<Job>,
    /// The folder with yt-dlp's lists of earlier downloads.
    records: Option<PathBuf>,
    pictures: Pictures,
    /// How files are deleted. Tests have their own way.
    delete: Delete,
    /// Where "Paste" gets the text. Tests have their own.
    clipboard: fn() -> Option<String>,
    /// Whether it's the one for audio, and where the answer comes from.
    #[cfg(not(windows))]
    choosing_folder: Option<(bool, std::sync::mpsc::Receiver<Option<PathBuf>>)>,
    /// Whether the Downloads tab was on screen, so its files are checked when it comes back.
    was_looking: bool,
    was_busy: bool,
    tools: Arc<Mutex<Tools>>,
    updates: Arc<Mutex<Updates>>,
    /// The programs to update as soon as nothing is using them.
    to_update: Vec<&'static str>,
    question: Option<Question>,
    /// Shows what's new since this version.
    news_since: Option<String>,
    close_confirmed: bool,
}

impl App {
    fn new(ctx: &egui::Context, settings: Settings, memory: Memory) -> Self {
        look::install_fonts(ctx);
        // Before the jobs, because they come back with words in the app's language.
        languages::choose(&settings.language);
        let jobs: Vec<Job> = memory.jobs.into_iter().map(Job::restore).collect();
        let unfinished = jobs.iter().any(|job| job.state().status == Status::Paused);
        let app = Self {
            settings,
            tab: if unfinished {
                Tab::Downloads
            } else {
                Tab::Video
            },
            section: Section::General,
            links: String::new(),
            link_problem: String::new(),
            part: false,
            part_from: String::new(),
            part_to: String::new(),
            clip: None,
            clip_link: None,
            clip_link_since: Instant::now(),
            copied_link: None,
            offered_link: memory.offered_link,
            jobs,
            records: None,
            pictures: Pictures::default(),
            delete: recycle::recycle,
            clipboard: copied_text,
            #[cfg(not(windows))]
            choosing_folder: None,
            was_looking: false,
            was_busy: false,
            tools: Arc::default(),
            updates: Arc::default(),
            to_update: Vec::new(),
            question: None,
            news_since: news::since(&memory.version)
                .next()
                .map(|_| memory.version.clone()),
            close_confirmed: false,
        };
        app.apply_look(ctx);
        app
    }

    /// Puts the settings that change the app itself into effect.
    fn apply_look(&self, ctx: &egui::Context) {
        languages::choose(&self.settings.language);
        look::apply_colours(ctx, &self.settings.accent);
        ctx.set_theme(self.settings.theme);
        ctx.set_zoom_factor(self.settings.text_size);
        // Bigger text needs a bigger window: this is measured in the new text size.
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_SIZE.into()));
    }

    fn memory(&self) -> Memory {
        let mut jobs: Vec<SavedJob> = self.jobs.iter().map(Job::save).collect();
        let too_old = jobs.len().saturating_sub(REMEMBERED_JOBS);
        let mut index = 0;
        jobs.retain(|job| {
            index += 1;
            index > too_old || !job.is_finished()
        });
        Memory {
            version: github::VERSION.into(),
            jobs,
            offered_link: self.offered_link.clone(),
        }
    }

    /// Offers a copied link, unless it was offered or added before.
    fn offer(&mut self, link: Option<String>) {
        self.copied_link = link.filter(|link| {
            self.settings.offer_copied_links
                && *link != self.offered_link
                && !self.jobs.iter().any(|job| job.request.url == *link)
        });
        if let Some(link) = &self.copied_link {
            self.offered_link.clone_from(link);
        }
    }

    /// Finds the tools, and fetches any that are missing. Then looks for updates.
    fn check_tools(&self, ctx: &egui::Context) {
        let (tools, ctx) = (self.tools.clone(), ctx.clone());
        let updates = self.settings.check_updates.then(|| self.updates.clone());
        *tools.lock().unwrap() = Tools::default();
        if let Some(updates) = updates.clone() {
            // This needs none of the tools, so nobody has to wait for them to see it.
            let ctx = ctx.clone();
            thread::spawn(move || {
                let app = Updates::find_app();
                log::write(&format!("Looked for a newer version of the app: {app:?}"));
                if let Ok(Some(app)) = app {
                    updates.lock().unwrap().add_app(app);
                    ctx.request_repaint();
                }
            });
        }
        thread::spawn(move || {
            let mut found = Tools::find();
            let missing = found.missing();
            if !missing.is_empty() {
                let fetched = missing.iter().enumerate().try_for_each(|(index, program)| {
                    let on_progress = |done: f32| {
                        let all = (index as f32 + done) / missing.len() as f32;
                        tools.lock().unwrap().setup = Some(all);
                        ctx.request_repaint();
                    };
                    on_progress(0.0);
                    tools::fetch(&tools::folder(), program, on_progress)
                        .map_err(|error| format!("{program}: {error}"))
                });
                found = Tools::find();
                found.setup_problem = match (fetched, found.missing().first()) {
                    (Err(problem), _) => problem,
                    (Ok(()), Some(program)) => {
                        t("{tool} was downloaded, but it won't start.").replace("{tool}", program)
                    }
                    (Ok(()), None) => String::new(),
                };
            }
            *tools.lock().unwrap() = found.clone();
            ctx.request_repaint();
            log::write(&format!(
                "{}\n{}",
                github::system_version(),
                found.versions()
            ));
            if !found.setup_problem.is_empty() {
                log::write(&format!("Couldn't get the tools: {}", found.setup_problem));
            }
            // Without the internet this just finds nothing. Nobody asked, so it stays quiet.
            if let Some(updates) = updates
                && let Ok(newer) = Updates::find(&found)
            {
                let now = tools.lock().unwrap().clone();
                updates.lock().unwrap().keep(newer, &now);
                ctx.request_repaint();
            }
        });
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        let (tools, updates, ctx) = (self.tools.clone(), self.updates.clone(), ctx.clone());
        {
            let mut updates = updates.lock().unwrap();
            updates.checking = true;
            updates.result.clear();
            updates.problem.clear();
        }
        thread::spawn(move || {
            let before = tools.lock().unwrap().clone();
            let found = Updates::find(&before);
            log::write(&format!("Looked for updates: {found:?}"));
            let now = tools.lock().unwrap().clone();
            let mut updates = updates.lock().unwrap();
            updates.checking = false;
            updates.result = match &found {
                Ok(newer) if newer.is_empty() => t("You have the newest version."),
                // The button says so.
                Ok(_) => "",
                Err(_) => t("Couldn't look for updates. Check your internet connection."),
            }
            .into();
            if let Ok(newer) = found {
                updates.keep(newer, &now);
            }
            ctx.request_repaint();
        });
    }

    /// Starts the updates that were asked for, once no download is using the tools.
    fn start_updates(&mut self, ctx: &egui::Context) {
        if self.to_update.is_empty() || !self.can_update() {
            return;
        }
        let programs = std::mem::take(&mut self.to_update);
        // It may be using the tools. It opens again by itself.
        self.clip = None;
        let (tools, updates, ctx) = (self.tools.clone(), self.updates.clone(), ctx.clone());
        let ours = {
            let mut tools = tools.lock().unwrap();
            tools.updating = programs.iter().any(|program| *program != APP_NAME);
            tools.update_result.clear();
            tools.ours.clone()
        };
        {
            let mut updates = updates.lock().unwrap();
            updates.progress = Some(0.0);
            updates.problem.clear();
            updates.failed.clear();
        }
        thread::spawn(move || {
            let mut said = String::new();
            for (index, program) in programs.iter().enumerate() {
                let on_progress = |done: f32| {
                    let all = (index as f32 + done) / programs.len() as f32;
                    updates.lock().unwrap().progress = Some(all);
                    ctx.request_repaint();
                };
                on_progress(0.0);
                let result = if *program == APP_NAME {
                    github::update_app(&github::exe(), on_progress)
                } else if ours.contains(program) {
                    tools::fetch(&tools::folder(), program, on_progress)
                } else {
                    tools::update_users_ytdlp(&tools::folder(), on_progress).map(|text| said = text)
                };
                log::write(&format!("Updated {program}: {result:?}"));
                let mut updates = updates.lock().unwrap();
                match result {
                    Ok(()) => {
                        updates.found.retain(|(found, _)| found != program);
                        updates.ready |= *program == APP_NAME;
                    }
                    Err(problem) => {
                        updates.problem = format!("{program}: {problem}");
                        updates.failed.push(program);
                    }
                }
            }
            if programs.iter().any(|program| *program != APP_NAME) {
                let mut found = Tools::find();
                found.update_result = said;
                *tools.lock().unwrap() = found;
            }
            let mut updates = updates.lock().unwrap();
            updates.progress = None;
            updates.result.clear();
            ctx.request_repaint();
        });
    }

    fn can_update(&self) -> bool {
        let tools = self.tools.lock().unwrap();
        let updating = self.updates.lock().unwrap().progress.is_some();
        let running = |job: &Job| job.state().status == Status::Running;
        let only_the_app = self.to_update == [APP_NAME];
        let tools_are_free = !matches!(tools.ytdlp, Tool::Checking)
            && !self.pictures.is_busy()
            && !self.jobs.iter().any(running);
        !updating && (only_the_app || tools_are_free)
    }

    /// Keeps the list tidy: removes what was deleted, gives each video of a playlist its own
    /// entry, and shows each file only once.
    fn sort_out(&mut self) {
        let before = self.jobs.len();
        self.jobs.retain_mut(|job| !job.is_deleted());
        let mut removed = self.jobs.len() < before;

        let mut index = 0;
        while index < self.jobs.len() {
            // Newer ones are shown higher, so the playlist itself stays above its videos.
            let saved = self.jobs[index].take_saved();
            let count = saved.len();
            self.jobs.splice(index..index, saved);
            index += count;
            if self.jobs[index].is_used_up() {
                self.jobs.remove(index);
            } else {
                index += 1;
            }
        }

        let saved = self.jobs.iter().filter(|job| job.was_just_saved()).count();
        if saved > 0 {
            let mut seen = HashSet::new();
            let mut keep: Vec<bool> = self
                .jobs
                .iter()
                .rev()
                .map(|job| {
                    let state = job.state();
                    match state.files.first() {
                        Some(file) if state.status == Status::Done => seen.insert(file.clone()),
                        _ => true,
                    }
                })
                .collect();
            removed |= keep.contains(&false);
            self.jobs.retain(|_| keep.pop().unwrap_or(true));
        }
        if removed {
            self.pictures
                .keep_only(self.jobs.iter().map(picture_source));
        }
    }

    fn active_jobs(&self) -> usize {
        self.jobs
            .iter()
            .filter(|job| matches!(job.state().status, Status::Waiting | Status::Running))
            .count()
    }

    fn start_waiting_jobs(&self, ctx: &egui::Context) {
        let mutagen = {
            let tools = self.tools.lock().unwrap();
            // yt-dlp is being looked for, fetched or replaced, or is about to be.
            let about_to_be = self.to_update.iter().any(|program| *program != APP_NAME);
            if matches!(tools.ytdlp, Tool::Checking) || tools.updating || about_to_be {
                return;
            }
            tools.mutagen
        };
        let with_status = |status| self.jobs.iter().filter(move |j| j.state().status == status);
        let mut running: Vec<&str> = with_status(Status::Running)
            .map(|j| video_of(&j.request.url))
            .collect();
        for job in with_status(Status::Waiting) {
            if running.len() >= self.settings.at_once {
                break;
            }
            // Two downloads of one video would fight over the same temporary files.
            let video = video_of(&job.request.url);
            if !running.contains(&video) {
                job.start(ctx, mutagen, self.records.as_deref());
                running.push(video);
            }
        }
    }

    /// The part to save. `None` if the bar covers the whole video.
    fn chosen_part(&self) -> Result<Option<Part>, &'static str> {
        let part = Part::parse(&self.part_from, &self.part_to)?;
        let Some(length) = self.clip.as_ref().and_then(Clip::duration) else {
            return Ok(Some(part));
        };
        if download::parse_time(self.part_from.trim()).is_some_and(|from| from >= length) {
            return Err(t("The video is shorter than the start time you chose."));
        }
        let (from, to) = self.times(length);
        // Sites round the length, so the end of the bar means the very end of the video.
        match (from <= 0.05, to >= length - 0.05) {
            (true, true) => Ok(None),
            (false, true) => Part::parse(&self.part_from, "").map(Some),
            _ => Ok(Some(part)),
        }
    }

    /// The times in the boxes, as far as they make sense for a video this long.
    fn times(&self, length: f64) -> (f64, f64) {
        let read = |text: &str, otherwise: f64| {
            let time = download::parse_time(text.trim()).unwrap_or(otherwise);
            time.clamp(0.0, length)
        };
        let (from, to) = (read(&self.part_from, 0.0), read(&self.part_to, length));
        if from < to { (from, to) } else { (0.0, length) }
    }

    /// Looks up the video as soon as there's one link, and forgets it when the link changes.
    fn update_clip(&mut self, ctx: &egui::Context) {
        let link = match parse_links(&self.links) {
            Ok(mut links) if self.part && links.len() == 1 => links.pop(),
            _ => None,
        };
        if link != self.clip_link {
            if self.clip.take().is_some() {
                // They were for the other video.
                self.part_from.clear();
                self.part_to.clear();
            }
            self.clip_link = link;
            self.clip_link_since = Instant::now();
        }
        let ready = {
            let tools = self.tools.lock().unwrap();
            let found = |tool: &Tool| matches!(tool, Tool::Found(_));
            found(&tools.ytdlp) && found(&tools.ffmpeg) && !tools.updating
        };
        if let Some(link) = &self.clip_link
            && self.clip.is_none()
            && ready
        {
            // Someone may still be typing it.
            let pause = Duration::from_millis(600);
            match pause.checked_sub(self.clip_link_since.elapsed()) {
                Some(rest) => ctx.request_repaint_after(rest),
                None => self.clip = Some(Clip::open(link, &self.settings, ctx)),
            }
        }
        if let Some(clip) = &mut self.clip {
            clip.update(ctx);
            let length = clip.duration();
            let begin = length.is_some() && !std::mem::replace(&mut clip.begun, length.is_some());
            if let Some(length) = length
                && self.part_from.is_empty()
                && self.part_to.is_empty()
            {
                self.part_from = write_time(0.0);
                self.part_to = write_time(length);
            }
            if begin && let Some(length) = length {
                // The times may have been typed before the video was found.
                let (from, _) = self.times(length);
                if let Some(clip) = &mut self.clip {
                    clip.show(from, false);
                }
            }
        }
    }

    fn add_links(&mut self, audio: bool) {
        let part = match self.part.then(|| self.chosen_part()) {
            Some(Err(problem)) => {
                self.link_problem = problem.into();
                return;
            }
            Some(Ok(part)) => part,
            None => None,
        };
        match parse_links(&self.links) {
            Ok(links) if links.is_empty() => self.link_problem = t("Paste a link first.").into(),
            Ok(links) => {
                for url in links {
                    self.jobs.push(Job::new(Request {
                        url,
                        audio,
                        settings: self.settings.clone(),
                        part,
                        again: false,
                    }));
                }
                // The times belong to these links, so the next ones start without them.
                self.part = false;
                self.part_from.clear();
                self.part_to.clear();
                self.clip = None;
                self.clip_link = None;
                self.links.clear();
                self.link_problem.clear();
                self.tab = Tab::Downloads;
            }
            Err(word) => {
                self.link_problem =
                    t("“{word}” isn't a web link. Links look like https://www.example.com/…")
                        .replace("{word}", &word);
            }
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        let small = ui.available_width() < SMALL_WINDOW;
        let small_sidebar = small || self.settings.small_sidebar;
        Panel::left("tabs")
            .exact_size(if small_sidebar { 64.0 } else { 224.0 })
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(if small_sidebar { 10 } else { 12 }),
            )
            .show(ui, |ui| self.sidebar(ui, small_sidebar, !small));

        // On a big screen the page is in the middle, and not so wide that it's hard to read.
        let edge =
            ((ui.available_width() - WIDEST_PAGE) / 2.0).max(if small { 16.0 } else { 28.0 });

        if let Tab::Video | Tab::Audio = self.tab {
            Panel::bottom("action")
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(p.card)
                        .inner_margin(Margin::symmetric(0, 14)),
                )
                .show(ui, |ui| {
                    look::with_edges(ui, edge, |ui| self.action_bar(ui))
                });
        }

        CentralPanel::default()
            .frame(Frame::new().fill(p.background))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt(self.tab as u8)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        let margin = if small { 18.0 } else { 28.0 };
                        ui.add_space(margin);
                        look::with_edges(ui, edge, |ui| {
                            let top = ui.cursor().top();
                            self.setup_notice(ui);
                            self.update_problem(ui);
                            if ui.cursor().top() > top {
                                ui.add_space(10.0);
                            }
                            match self.tab {
                                Tab::Video => self.video_page(ui),
                                Tab::Audio => self.audio_page(ui),
                                Tab::Downloads => self.downloads_page(ui),
                                Tab::Settings => self.settings_page(ui),
                            }
                        });
                        ui.add_space(margin);
                    });
            });

        if let Some(question) = self.question {
            self.ask(ui, question);
        } else if let Some(before) = self.news_since.clone() {
            self.show_news(ui, &before);
        }
    }

    /// `room` says whether the window is big enough for the names of the tabs.
    fn sidebar(&mut self, ui: &mut Ui, small: bool, room: bool) {
        // First, because the tabs get the room that's left.
        Panel::bottom("updates")
            .frame(Frame::new().inner_margin(Margin {
                top: 10,
                ..Margin::ZERO
            }))
            .show(ui, |ui| self.update_corner(ui, small));
        let p = palette(ui);
        let icon = Image::new(&look::app_icon(ui.ctx())).fit_to_exact_size(vec2(28.0, 28.0));
        ui.add_space(6.0);
        let resized = if small {
            ui.vertical_centered(|ui| ui.add(icon));
            let name = t("Make the sidebar bigger");
            let size = vec2(ui.available_width(), 32.0);
            room && {
                ui.add_space(4.0);
                look::sidebar_button(ui, size, small, name).clicked()
            }
        } else {
            ui.horizontal(|ui| {
                ui.add_space(SIDEBAR_INSET);
                ui.add(icon);
                ui.label(strong(APP_NAME).size(18.0));
                let name = t("Make the sidebar smaller");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    look::sidebar_button(ui, vec2(36.0, 32.0), small, name).clicked()
                })
                .inner
            })
            .inner
        };
        if resized {
            self.settings.small_sidebar = !small;
        }
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if !small {
            ui.spacing_mut().button_padding.x = SIDEBAR_INSET;
        }
        let active = self.active_jobs();
        for (tab, icon, label) in [
            (Tab::Video, look::VIDEO, t("Video")),
            (Tab::Audio, look::AUDIO, t("Audio")),
            (Tab::Downloads, look::DOWNLOAD, t("Downloads")),
            (Tab::Settings, look::SETTINGS, t("Settings")),
        ] {
            let chosen = self.tab == tab;
            let count = if tab == Tab::Downloads { active } else { 0 };
            // For screen readers. On screen, the number is in a badge.
            let name = match count {
                0 => label.to_owned(),
                n => format!("{label} ({n})"),
            };
            let size = vec2(ui.available_width(), 40.0);
            let symbol = look::symbol(icon).color(if chosen { p.accent } else { p.weak });
            let button = if small {
                Button::selectable(chosen, symbol)
            } else {
                let words = if chosen { strong(label) } else { label.into() };
                Button::selectable(chosen, (symbol, words.color(p.text))).gap(SIDEBAR_INSET)
            };
            let button = if chosen {
                button.fill(p.sidebar.lerp_to_gamma(p.accent, 0.2))
            } else {
                button
            };
            let response = if small {
                ui.add(button.min_size(size)).on_hover_text(&name)
            } else {
                // Left-aligned text; a plain `add` would centre it.
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    ui.add(button.min_size(size))
                })
                .inner
            };
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &name));
            if count > 0 {
                let place = if small {
                    response.rect.right_top() + vec2(-9.0, 10.0)
                } else {
                    response.rect.right_center() - vec2(20.0, 0.0)
                };
                look::badge(ui, place, count);
            }
            if response.clicked() {
                self.tab = tab;
            }
        }
    }

    fn setup_notice(&mut self, ui: &mut Ui) {
        let tools = self.tools.lock().unwrap().clone();
        if tools.setup.is_some() {
            card(ui, |ui| {
                ui.label(strong(t("Getting things ready…")));
                hint(
                    ui,
                    t(
                        "Fetching the free tools this app needs. This only happens once, and you can already add links.",
                    ),
                );
                look::progress(ui, tools.setup);
            });
        } else if !tools.setup_problem.is_empty() {
            card(ui, |ui| {
                ui.colored_label(
                    palette(ui).bad,
                    t("Couldn't get everything ready. Check your internet connection and try again."),
                );
                hint(ui, &tools.setup_problem);
                ui.horizontal_wrapped(|ui| {
                    if !tools.updating && ui.button(t("Try again")).clicked() {
                        self.check_tools(ui.ctx());
                    }
                    if ui.button(t("Show me how to do it myself")).clicked() {
                        self.tab = Tab::Settings;
                        self.section = Section::Advanced;
                    }
                });
            });
        }
    }

    /// Says what went wrong with an update. Everything else about updates is in `update_corner`.
    fn update_problem(&mut self, ui: &mut Ui) {
        let updates = self.updates.lock().unwrap().clone();
        if updates.problem.is_empty() || updates.progress.is_some() || !self.to_update.is_empty() {
            return;
        }
        card(ui, |ui| {
            ui.colored_label(
                palette(ui).bad,
                t("The update didn't work, so you still have the version from before."),
            );
            hint(ui, &updates.problem);
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Try again")).clicked() {
                    self.to_update.clone_from(&updates.failed);
                }
                if updates.failed.contains(&APP_NAME)
                    && ui.button(t("Get it from the website")).clicked()
                {
                    open_releases(ui);
                }
                if ui.button(t("Not now")).clicked() {
                    self.updates.lock().unwrap().problem.clear();
                }
            });
        });
    }

    /// The place for updates at the bottom left, which is there on every tab.
    fn update_corner(&mut self, ui: &mut Ui, small: bool) {
        let updates = self.updates.lock().unwrap().clone();
        let names = updates.names().join(", ");
        let version = t("Version {version}.").replace("{version}", github::VERSION);
        let busy = updates.checking || updates.progress.is_some();
        // What to say, what else there is to know, and the button.
        let (title, details, button) = if updates.progress.is_some() {
            // The app itself can be replaced while it downloads.
            let waits = self.tools.lock().unwrap().updating;
            let details = t("New downloads wait until this is finished.");
            (t("Updating…"), if waits { details } else { "" }, "")
        } else if updates.checking {
            (t("Checking…"), "", t("Look for updates"))
        } else if !self.to_update.is_empty() {
            let details = t(
                "The update starts by itself when the downloads that are running now have finished.",
            );
            (t("Waiting to update"), details, t("Don't update now"))
        } else if updates.ready {
            let details = t(
                "Close and open the app to use it. Your settings and downloads stay as they are.",
            );
            (t("The new version is ready"), details, t("Do it now"))
        } else if !updates.found.is_empty() {
            (t("An update is ready"), names.as_str(), t("Update now"))
        } else {
            let result = updates.result.as_str();
            (version.as_str(), result, t("Look for updates"))
        };
        let wants_attention = button == t("Update now") || button == t("Do it now");
        let mut symbol = look::symbol(look::UPDATE);
        if !wants_attention {
            symbol = symbol.weak();
        }

        let clicked = if small {
            let lines = [button, title, details];
            let lines: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
            let label = lines.join("\n");
            let size = vec2(ui.available_width(), 40.0);
            if busy {
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
                let middle = Rect::from_center_size(rect.center(), vec2(20.0, 20.0));
                Spinner::new().paint_at(ui, middle);
                response.on_hover_text(label);
                false
            } else {
                let symbol = Button::selectable(wants_attention, symbol);
                let response = ui.add(symbol.min_size(size));
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, button));
                if response.hovered() && !updates.result.is_empty() {
                    // A normal one goes away with a click, just when there's something to say.
                    response.show_tooltip_text(label);
                } else {
                    response.clone().on_hover_text(label);
                }
                response.clicked()
            }
        } else {
            ui.spacing_mut().item_spacing.y = 6.0;
            let inset = Margin::symmetric(SIDEBAR_INSET as i8, 0);
            Frame::new().inner_margin(inset).show(ui, |ui| {
                if wants_attention || updates.progress.is_some() || !self.to_update.is_empty() {
                    ui.label(strong(title));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        hint(ui, title);
                        if !busy && ui.link(RichText::new(t("What's new")).small()).clicked() {
                            // Those of this version, which someone may have closed too fast.
                            self.news_since = Some(news::before_this());
                        }
                    });
                }
                // In a very low window, the tabs need the room.
                let room = ui.ctx().content_rect().height() > 480.0;
                if !details.is_empty() {
                    let details = Label::new(RichText::new(details).small().weak());
                    ui.add(if room { details } else { details.truncate() });
                }
                if updates
                    .found
                    .iter()
                    .any(|(program, _)| *program == APP_NAME)
                    && button == t("Update now")
                    && ui.link(RichText::new(t("What's new")).small()).clicked()
                {
                    open_releases(ui);
                }
                if updates.progress.is_some() {
                    look::progress(ui, updates.progress);
                }
            });
            if updates.progress.is_some() {
                false
            } else {
                // Like a tab, but smaller, until there's something to do.
                let size = vec2(ui.available_width(), 36.0);
                ui.spacing_mut().button_padding.x = SIDEBAR_INSET;
                let mut words = RichText::new(button);
                if !wants_attention {
                    words = words.small();
                }
                // Otherwise the symbol would make room for long words, and not the words themselves.
                let atoms = (symbol, words.atom_shrink(true));
                let row = Button::selectable(wants_attention, atoms)
                    .gap(SIDEBAR_INSET)
                    .min_size(size);
                let response = ui
                    .with_layout(Layout::top_down_justified(Align::Min), |ui| {
                        ui.add_enabled(!busy, row)
                    })
                    .inner;
                response.widget_info(|| WidgetInfo::labeled(Role::Button, !busy, button));
                response.clicked()
            }
        };
        if !clicked {
            return;
        }
        if !self.to_update.is_empty() {
            self.to_update.clear();
        } else if updates.ready {
            github::REOPEN.store(true, Ordering::Relaxed);
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        } else if !updates.found.is_empty() {
            let found = updates.found.iter().map(|(program, _)| *program);
            self.to_update = found.collect();
            // The tools go first, because the app may be closed as soon as it's ready.
            self.to_update.sort_by_key(|program| *program == APP_NAME);
        } else {
            self.check_updates(ui.ctx());
        }
    }

    /// Adds links to the box, on lines of their own.
    fn add_text(&mut self, text: &str) {
        if !self.links.is_empty() && !self.links.ends_with('\n') {
            self.links.push('\n');
        }
        self.links += &text.trim().replace("\r\n", "\n");
        self.links.push('\n');
        self.link_problem.clear();
    }

    fn copied_link_offer(&mut self, ui: &mut Ui) {
        let Some(link) = self.copied_link.clone() else {
            return;
        };
        if self.links.contains(&link) {
            // It was pasted by hand in the meantime.
            self.copied_link = None;
            return;
        }
        ui.separator();
        ui.label(t("You copied this link. Do you want to use it?"));
        ui.add(Label::new(RichText::new(&link).small().weak()).truncate());
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("Use it")).clicked() {
                self.add_text(&link);
                self.copied_link = None;
            }
            if ui.button(t("No thanks")).clicked() {
                self.copied_link = None;
            }
        });
    }

    fn part_setting(&mut self, ui: &mut Ui) {
        ui.separator();
        let before = (self.part, self.part_from.clone(), self.part_to.clone());
        switch(
            ui,
            t("Save only a part"),
            t("Choose one scene or song on a bar with pictures from the video."),
            &mut self.part,
        );
        self.update_clip(ui.ctx());
        if self.part {
            self.part_chooser(ui);
        }
        if before != (self.part, self.part_from.clone(), self.part_to.clone()) {
            self.link_problem.clear();
        }
    }

    fn part_chooser(&mut self, ui: &mut Ui) {
        let before = (self.part_from.clone(), self.part_to.clone());
        let lookup = self.clip.as_ref().map(Clip::lookup);
        let length = self.clip.as_ref().and_then(Clip::duration);
        match lookup {
            Some(Lookup::Found(_)) => {}
            Some(Lookup::Looking) => {
                hint(ui, t("Looking up the link…"));
                preview_skeleton(ui);
            }
            Some(Lookup::Failed(problem)) => {
                hint(
                    ui,
                    t("There's no preview for this link, but you can still type the times."),
                );
                if !problem.is_empty() {
                    hint(ui, &problem);
                }
                if ui.button(t("Try again")).clicked() {
                    self.clip = None;
                }
            }
            None if self.clip_link.is_some() => {
                // The tools are being looked for or fetched, or couldn't be.
                let tools = self.tools.lock().unwrap();
                let missing = [&tools.ytdlp, &tools.ffmpeg]
                    .into_iter()
                    .any(|tool| matches!(tool, Tool::Missing));
                if missing {
                    hint(
                        ui,
                        t("There's no preview for this link, but you can still type the times."),
                    );
                } else {
                    hint(ui, t("Looking up the link…"));
                    preview_skeleton(ui);
                }
            }
            None if self.links.split_whitespace().nth(1).is_some() => hint(
                ui,
                t("With several links, the same times are used for each of them."),
            ),
            None => hint(ui, t("Add a link above to see the video here.")),
        }

        if let Some(length) = length {
            let old = self.times(length);
            let mut range = old;
            let clip = self.clip.as_mut().expect("its length is known");
            clip.prepare(old.0, old.1, ui.ctx());
            if clip.has_pictures() {
                preview(ui, clip);
            }
            ui.horizontal(|ui| {
                if clip.playing().is_some() {
                    if ui.button(t("Stop")).clicked() {
                        clip.stop();
                    }
                } else if ui.button(t("Play this part")).clicked() {
                    clip.play(old.0, old.1, ui.ctx());
                }
                ui.weak(download::duration((old.1 - old.0).round() as u64));
            });
            let names = [
                t("The part to save"),
                t("Start of the part"),
                t("End of the part"),
            ];
            let (tried, playing) = (clip.tried(), clip.playing());
            look::range_bar(ui, names, &mut range, length, &clip.strip, tried, playing);
            if range.0 != old.0 {
                self.part_from = write_time(range.0);
            }
            if range.1 != old.1 {
                self.part_to = write_time(range.1);
            }
            hint(
                ui,
                t("Drag the ends to choose what to save, or drag the middle to move it."),
            );
        }

        ui.horizontal_wrapped(|ui| {
            for (label, text, example) in [
                (t("From"), &mut self.part_from, "1:30"),
                (t("To"), &mut self.part_to, "2:45"),
            ] {
                // As high as the box, so the word is level with it.
                let row = vec2(look::button_width(ui, label) + 100.0, 37.0);
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                    let label = ui.label(label);
                    ui.add(
                        TextEdit::singleline(text)
                            .hint_text(example)
                            .desired_width(80.0)
                            .margin(8),
                    )
                    .labelled_by(label.id);
                    ui.add_space(8.0);
                });
            }
        });
        if length.is_none() {
            hint(
                ui,
                t("Leave one empty to save from the start or to the end."),
            );
        }
        hint(
            ui,
            t("Parts are saved without subtitles, and sponsors aren't cut out."),
        );

        if let (Some(length), Some(clip)) = (length, &mut self.clip)
            && before != (self.part_from.clone(), self.part_to.clone())
        {
            // Shows the end that was moved. What was playing isn't the part any more.
            clip.stop();
            let moved_end = before.0 == self.part_from;
            let (from, to) = self.times(length);
            if let Some(clip) = &mut self.clip {
                clip.show(if moved_end { to } else { from }, moved_end);
            }
        }
    }

    fn links_card(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            let links_id = Id::unique("links");
            let title = ui
                .horizontal(|ui| {
                    let label = ui.label(strong(t("Links")));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("Paste")).clicked() {
                            // `RequestPaste` needs the box to have the focus, which it loses
                            // with every click outside it.
                            match (self.clipboard)().filter(|text| !text.trim().is_empty()) {
                                Some(text) => self.add_text(&text),
                                None => {
                                    self.link_problem =
                                        t("There's no text to paste. Copy a link first.").into();
                                }
                            }
                        }
                    });
                    label
                })
                .inner;
            hint(
                ui,
                t("One per line. Works with YouTube and many other sites."),
            );
            if ui.memory(|m| m.has_focus(links_id)) {
                // End the line after a pasted link, so the next paste can't run into it.
                ui.input_mut(|i| {
                    for event in &mut i.events {
                        if let Event::Paste(text) = event
                            && text.trim_start().starts_with("http")
                        {
                            text.truncate(text.trim_end().len());
                            text.push('\n');
                        }
                    }
                });
            }
            let editor = ui
                .add(
                    TextEdit::multiline(&mut self.links)
                        .id(links_id)
                        .hint_text("https://www.youtube.com/watch?v=…")
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .margin(10),
                )
                .labelled_by(title.id);
            if editor.changed() {
                self.link_problem.clear();
            }
            self.copied_link_offer(ui);
            self.part_setting(ui);
            if !self.link_problem.is_empty() {
                ui.colored_label(palette(ui).bad, &self.link_problem);
            }
        });
    }

    fn action_bar(&mut self, ui: &mut Ui) {
        let audio = self.tab == Tab::Audio;
        if ui.available_width() < 460.0 {
            // Too narrow for one line.
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Change…")).clicked() {
                        self.choose_folder(audio, ui.ctx());
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        self.save_to(ui, audio);
                    });
                });
            });
            ui.vertical_centered_justified(|ui| {
                if primary_button(ui, t("Download")).clicked() {
                    self.add_links(audio);
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, t("Download")).clicked() {
                    self.add_links(audio);
                }
                if ui.button(t("Change…")).clicked() {
                    self.choose_folder(audio, ui.ctx());
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.save_to(ui, audio);
                });
            });
        });
    }

    fn save_to(&self, ui: &mut Ui, audio: bool) {
        ui.label(RichText::new(t("Save to")).weak());
        let folder = self.settings.folder_for(audio).to_string_lossy();
        ui.add(Label::new(folder).truncate());
    }

    #[cfg_attr(windows, expect(unused_variables))]
    fn choose_folder(&mut self, audio: bool, ctx: &egui::Context) {
        let dialog = rfd::FileDialog::new()
            .set_title(t("Choose where to save downloads"))
            .set_directory(self.settings.folder_for(audio));
        #[cfg(windows)]
        self.use_folder(audio, dialog.pick_folder());
        // The window would stop answering meanwhile, and Linux desktops then offer to end the app.
        #[cfg(not(windows))]
        if self.choosing_folder.is_none() {
            let (sender, answer) = std::sync::mpsc::channel();
            self.choosing_folder = Some((audio, answer));
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _ = sender.send(dialog.pick_folder());
                ctx.request_repaint();
            });
        }
    }

    /// Uses the folder once someone has chosen one.
    #[cfg(not(windows))]
    fn take_chosen_folder(&mut self) {
        let Some((audio, answer)) = &self.choosing_folder else {
            return;
        };
        let (audio, folder) = match answer.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            answer => (*audio, answer.unwrap_or_default()),
        };
        self.choosing_folder = None;
        self.use_folder(audio, folder);
    }

    fn use_folder(&mut self, audio: bool, folder: Option<PathBuf>) {
        let Some(folder) = folder else {
            return;
        };
        if audio && self.settings.separate_audio_folder {
            self.settings.audio_folder = folder;
        } else {
            self.settings.folder = folder;
        }
    }

    fn video_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Download video"),
            t("Paste a link, choose how you want it, and press Download."),
        );
        look::two_columns(ui, self, Self::links_card, Self::video_options);
    }

    fn video_options(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        card(ui, |ui| {
            chips(
                ui,
                t("Quality"),
                &mut s.resolution,
                &translated(RESOLUTIONS),
            );
            hint(
                ui,
                t("If a video isn't available in this quality, you get the closest one."),
            );
            ui.add_space(8.0);
            chips(
                ui,
                t("File type"),
                &mut s.container,
                &translated(CONTAINERS),
            );
            hint(
                ui,
                match s.container.as_str() {
                    "mkv" => t(
                        "Keeps the site's best picture and sound. Some phones and TVs can't play it.",
                    ),
                    _ => t("Plays on almost every phone, TV and computer."),
                },
            );
        });
        card(ui, |ui| {
            switch(
                ui,
                t("Include subtitles"),
                t("Adds subtitles you can turn on and off in your player."),
                &mut s.subtitles,
            );
            if s.subtitles {
                ui.separator();
                let chosen: Vec<&str> = SPOKEN_LANGUAGES
                    .iter()
                    .filter(|(code, _)| s.subtitle_languages.iter().any(|l| l == code))
                    .map(|(_, name)| t(name))
                    .collect();
                let chosen = match chosen.join(", ") {
                    none if none.is_empty() => t("None chosen, so no subtitles are added.").into(),
                    names => names,
                };
                if button_setting(ui, t("Subtitle languages"), &chosen, t("Change…")) {
                    self.tab = Tab::Settings;
                    self.section = Section::Languages;
                }
                ui.separator();
                switch(
                    ui,
                    t("Save subtitles as separate files"),
                    t("Makes .srt files next to the video instead of putting subtitles inside it."),
                    &mut s.subtitle_files,
                );
                ui.separator();
                switch(
                    ui,
                    t("Allow automatic captions"),
                    t(
                        "Uses computer-made captions when there are no proper subtitles. They can contain mistakes.",
                    ),
                    &mut s.auto_captions,
                );
            }
            ui.separator();
            switch(
                ui,
                t("Use the video's thumbnail"),
                t("Shows the thumbnail as the file's picture in your folders."),
                &mut s.video_thumbnail,
            );
        });
        card(ui, |ui| {
            chips(
                ui,
                t("Smoothness"),
                &mut s.frame_rate,
                &translated(FRAME_RATES),
            );
            hint(
                ui,
                t("Smoother video makes bigger files. This only matters if the site offers both."),
            );
            if s.container == "mp4" {
                ui.add_space(8.0);
                chips(ui, t("Compatibility"), &mut s.codec, &translated(CODECS));
                hint(
                    ui,
                    match s.codec.as_str() {
                        "vcodec:av01" => t(
                            "Same quality in less space, but older phones, TVs and computers may not play it.",
                        ),
                        _ => t(
                            "The safe choice. Above 1080p, sites often only offer newer formats, so you may get one of those.",
                        ),
                    },
                );
            }
        });
    }

    fn audio_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Download audio"),
            t("Get just the sound: music, podcasts, talks and more."),
        );
        look::two_columns(ui, self, Self::links_card, Self::audio_options);
    }

    fn audio_options(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        card(ui, |ui| {
            chips(
                ui,
                t("File type"),
                &mut s.audio_format,
                &translated(AUDIO_FORMATS),
            );
            hint(
                ui,
                match s.audio_format.as_str() {
                    "mp3" => t("Plays on everything. The safe choice."),
                    "m4a" => t("Good sound in a small file. Great for Apple devices."),
                    "opus" => {
                        t("The best sound for its size, but some older players can't open it.")
                    }
                    "flac" => t(
                        "A big file for editing or archiving. It won't sound better than the original.",
                    ),
                    "wav" => t("A very big file for editing software. It can't hold cover art."),
                    _ => {
                        t("Saves the sound exactly as the site has it. Fastest, with nothing lost.")
                    }
                },
            );
            if s.audio_format != "best" && !is_lossless(&s.audio_format) {
                ui.add_space(8.0);
                chips(
                    ui,
                    t("Quality"),
                    &mut s.audio_quality,
                    &translated(AUDIO_QUALITIES),
                );
            }
        });
        if s.audio_format == "wav" {
            return;
        }
        let tools = self.tools.lock().unwrap();
        let unavailable = matches!(tools.ytdlp, Tool::Found(_))
            && !tools.mutagen
            && download::cover_art_needs_mutagen(&s.audio_format);
        card(ui, |ui| {
            #[cfg(not(windows))]
            if unavailable {
                ui.label(t("Add cover art"));
                hint(
                    ui,
                    t(
                        "Your yt-dlp needs a free add-on called mutagen to do this for anything but MP3. Until it's installed, files are saved without a picture.",
                    ),
                );
                return;
            }
            #[cfg(windows)]
            if unavailable {
                setting(
                    ui,
                    t("Add cover art"),
                    t(
                        "Your yt-dlp needs a free add-on to do this for anything but MP3. Open Terminal, paste this command and press Enter, then reopen this app. Until then, files are saved without a picture.",
                    ),
                    look::button_width(ui, t("Copy")),
                    |ui| copy_button(ui, MUTAGEN_COMMAND),
                );
                ui.code(MUTAGEN_COMMAND);
                return;
            }
            switch(
                ui,
                t("Add cover art"),
                t("Uses the video's thumbnail as the album picture."),
                &mut s.cover_art,
            );
        });
    }

    fn downloads_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Downloads"),
            if cfg!(windows) {
                t(
                    "Your downloads, old and new. Deleting one here also moves its file to the Recycle Bin.",
                )
            } else {
                t("Your downloads, old and new. Deleting one here also moves its file to the bin.")
            },
        );
        if self.jobs.is_empty() {
            card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    ui.label(strong(t("Nothing here yet")).size(18.0));
                    ui.weak(t(
                        "Add a link on the Video or Audio tab and it will show up here.",
                    ));
                    ui.add_space(30.0);
                });
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("Open folder")).clicked() {
                open(&self.settings.folder);
            }
            let any = |wanted: &[Status]| {
                let mut jobs = self.jobs.iter();
                jobs.any(|job| wanted.contains(&job.state().status))
            };
            let (failed, paused, active, finished) = (
                any(&[Status::Failed]),
                any(&[Status::Paused]),
                any(&[Status::Waiting, Status::Running]),
                any(FINISHED),
            );
            if active && ui.button(t("Pause all")).clicked() {
                // The waiting ones first, so none of them starts in between.
                for status in [Status::Waiting, Status::Running] {
                    let jobs = self.jobs.iter();
                    jobs.filter(|job| job.state().status == status)
                        .for_each(Job::pause);
                }
            }
            if paused && ui.button(t("Resume all")).clicked() {
                self.retry_all(Status::Paused);
            }
            if failed && ui.button(t("Retry all failed")).clicked() {
                self.retry_all(Status::Failed);
            }
            if finished && ui.button(t("Clear finished")).clicked() {
                self.question = Some(Question::ClearFinished);
            }
        });
        ui.add_space(4.0);

        let ffmpeg_is_free = {
            let tools = self.tools.lock().unwrap();
            matches!(tools.ffmpeg, Tool::Found(_)) && !tools.updating && self.to_update.is_empty()
        };
        let (mut delete, mut report) = (None, None);
        // Newest first.
        let last = self.jobs.len() - 1;
        let numbers: Vec<usize> = self.jobs.iter().rev().map(|job| job.number).collect();
        look::grid(ui, &numbers, NARROWEST_DOWNLOAD, |ui, position| {
            let index = last - position;
            let job = &mut self.jobs[index];
            // The first time, all of them are drawn to learn how high they are.
            let place = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 90.0));
            let picture = if ui.is_rect_visible(place) {
                self.pictures
                    .get(ui.ctx(), picture_source(job), ffmpeg_is_free)
            } else {
                Picture::None
            };
            match job_row(ui, job, picture) {
                Some(Action::Cancel) => job.cancel(),
                Some(Action::Pause) => job.pause(),
                Some(Action::Retry) => job.retry(),
                Some(Action::Again) => job.download_again(),
                Some(Action::Delete) => delete = Some(index),
                Some(Action::Report) => report = Some(job.state().errors.clone()),
                None => {}
            }
        });
        self.pictures.free_unused();
        if let Some(index) = delete {
            let others = self.jobs.iter().enumerate().filter(|(i, _)| *i != index);
            let others = download::Files::of(others.map(|(_, job)| job));
            self.jobs[index].delete(&others, self.delete, ui.ctx());
            self.sort_out();
        }
        if let Some(errors) = report {
            self.report_problem(ui, &errors);
        }
    }

    fn retry_all(&mut self, status: Status) {
        for job in &mut self.jobs {
            if job.state().status == status {
                job.retry();
            }
        }
    }

    /// Opens a page on GitHub with the details filled in. Nothing is sent from here.
    fn report_problem(&self, ui: &Ui, errors: &[String]) {
        let tools = self.tools.lock().unwrap().versions();
        let address = github::report(&tools, errors);
        ui.ctx().open_url(OpenUrl::new_tab(address));
    }

    fn settings_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Settings"),
            t("Changes are saved automatically and apply to new downloads."),
        );
        ui.horizontal_wrapped(|ui| {
            // Closer together, so they fit on one line in every language.
            ui.spacing_mut().button_padding.x = 9.0;
            ui.spacing_mut().item_spacing.x = 5.0;
            for (section, name) in translated(Section::ALL) {
                ui.selectable_value(&mut self.section, section, name);
            }
        });
        ui.add_space(8.0);
        match self.section {
            Section::General => self.general_settings(ui),
            Section::Downloads => self.download_settings(ui),
            Section::Languages => self.language_settings(ui),
            // With nothing next to it, so the choices aren't spread across a big screen.
            Section::Appearance => {
                look::two_columns(ui, self, Self::appearance_settings, |_, _| ());
            }
            Section::Advanced => self.advanced_settings(ui),
        }
    }

    fn general_settings(&mut self, ui: &mut Ui) {
        look::two_columns(ui, self, Self::file_settings, Self::app_settings);
    }

    fn file_settings(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            self.folder_setting(ui, t("Save downloads to"), false);
            ui.separator();
            switch(
                ui,
                t("Keep audio in its own folder"),
                t("Saves downloads from the Audio tab somewhere else."),
                &mut self.settings.separate_audio_folder,
            );
            if self.settings.separate_audio_folder {
                ui.separator();
                self.folder_setting(ui, t("Save audio to"), true);
            }
            ui.separator();
            dropdown(
                ui,
                t("Sort into folders"),
                t("Makes folders inside your download folder."),
                &mut self.settings.sort_into,
                &translated(FOLDERS),
            );
        });
        let s = &mut self.settings;
        card(ui, |ui| {
            dropdown(
                ui,
                t("Name files by"),
                t("Keeping the video ID stops two videos with the same title from clashing."),
                &mut s.file_name,
                &translated(FILE_NAMES),
            );
            if s.file_name.is_empty() {
                let label = ui.label(t("Type your own name. These words are filled in for you:"));
                let words: Vec<&str> = download::NAME_PARTS
                    .iter()
                    .map(|(word, ..)| *word)
                    .collect();
                ui.add(Label::new(RichText::new(words.join("  ")).monospace()).wrap());
                text_box(ui, &mut s.custom_file_name).labelled_by(label.id);
            }
            hint(
                ui,
                &t("Example: {name}").replace("{name}", &s.example_name()),
            );
            ui.separator();
            switch(
                ui,
                t("Save details inside the file"),
                t("Adds the title, channel, date and chapters, so players can show them."),
                &mut s.save_details,
            );
        });
    }

    fn app_settings(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        card(ui, |ui| {
            switch(
                ui,
                t("Tell me when everything is done"),
                t("Flashes the app's button on the taskbar when the last download finishes."),
                &mut s.flash_when_done,
            );
            ui.separator();
            switch(
                ui,
                t("Offer links I've copied"),
                t(
                    "If you copied a link before opening the app, it asks whether you want to use it.",
                ),
                &mut s.offer_copied_links,
            );
            ui.separator();
            switch(
                ui,
                t("Look for updates when the app opens"),
                t("Tells you when there's a newer version. Nothing is changed until you say so."),
                &mut s.check_updates,
            );
        });
    }

    fn folder_setting(&mut self, ui: &mut Ui, title: &str, audio: bool) {
        let folder = self
            .settings
            .folder_for(audio)
            .to_string_lossy()
            .into_owned();
        if button_setting(ui, title, &folder, t("Change…")) {
            self.choose_folder(audio, ui.ctx());
        }
    }

    fn download_settings(&mut self, ui: &mut Ui) {
        look::two_columns(ui, self, Self::download_basics, Self::download_extras);
    }

    fn download_basics(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        card(ui, |ui| {
            let numbers = [(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")];
            chips(
                ui,
                t("Downloads at the same time"),
                &mut s.at_once,
                &numbers,
            );
            hint(ui, t("Extra downloads wait their turn."));
            ui.separator();
            dropdown(
                ui,
                t("Speed limit"),
                t("For each download. Useful if downloads slow down your internet."),
                &mut s.speed_limit,
                &translated(SPEED_LIMITS),
            );
        });
        let records = self.records.as_deref();
        card(ui, |ui| {
            switch(
                ui,
                t("Skip what I've downloaded before"),
                t(
                    "Handy for playlists: you only get what's new, even if you've moved the files. You can always download something again from the Downloads tab.",
                ),
                &mut s.skip_downloaded,
            );
            if let Some(folder) = records
                && [false, true]
                    .map(|audio| download::record(folder, audio))
                    .iter()
                    .any(|r| r.exists())
            {
                ui.separator();
                if button_setting(
                    ui,
                    t("Earlier downloads"),
                    t(
                        "The app keeps a list on this PC of what you've downloaded. Forgetting it doesn't touch your files.",
                    ),
                    t("Forget them"),
                ) {
                    for audio in [false, true] {
                        let _ = fs::remove_file(download::record(folder, audio));
                    }
                }
            }
        });
    }

    fn download_extras(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        card(ui, |ui| {
            switch(
                ui,
                t("Download whole playlists"),
                t(
                    "When a video link is part of a playlist, download the playlist too. Links to a playlist itself always do this.",
                ),
                &mut s.whole_playlist,
            );
            ui.separator();
            chips(
                ui,
                t("Most videos to take from a playlist"),
                &mut s.playlist_limit,
                &translated(PLAYLIST_LIMITS),
            );
            hint(ui, t("Counts from the start of the playlist."));
        });
        card(ui, |ui| {
            switch(
                ui,
                t("Cut out parts of YouTube videos"),
                t(
                    "Uses times marked by other viewers (SponsorBlock), so not every video has them.",
                ),
                &mut s.skip_sponsors,
            );
            if s.skip_sponsors {
                ui.separator();
                toggles(
                    ui,
                    t("What to cut out"),
                    &mut s.skipped_parts,
                    &translated(SKIPPED_PARTS),
                );
            }
        });
        card(ui, |ui| {
            dropdown(
                ui,
                t("Use my sign-in from"),
                t(
                    "For private and age-restricted videos. Uses the accounts you're signed in to in this browser. Firefox is the most reliable.",
                ),
                &mut s.browser,
                &translated(BROWSERS),
            );
        });
    }

    fn language_settings(&mut self, ui: &mut Ui) {
        look::two_columns(ui, self, Self::main_languages, Self::subtitle_languages);
    }

    fn main_languages(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        let changed = card(ui, |ui| {
            // Each language is shown in its own words, so anyone can find theirs.
            let mut choices = vec![("", t(SAME_AS_SYSTEM))];
            choices.extend(languages::ALL);
            dropdown(
                ui,
                t("App language"),
                t("The language of the buttons and text in this app."),
                &mut s.language,
                &choices,
            )
        });
        card(ui, |ui| {
            let mut choices = vec![("", t("Original"))];
            choices.extend(translated(SPOKEN_LANGUAGES));
            dropdown(
                ui,
                t("Sound language"),
                t(
                    "Some videos are dubbed. If yours isn't available in this language, you get the original.",
                ),
                &mut s.sound_language,
                &choices,
            );
        });
        if changed {
            self.apply_look(ui.ctx());
        }
    }

    fn subtitle_languages(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        card(ui, |ui| {
            toggles(
                ui,
                t("Subtitle languages"),
                &mut s.subtitle_languages,
                &translated(SPOKEN_LANGUAGES),
            );
            hint(
                ui,
                t("Choose as many as you like. Turn subtitles on or off on the Video tab."),
            );
        });
    }

    fn appearance_settings(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        let changed = card(ui, |ui| {
            let look = chips(ui, t("Look"), &mut s.theme, &translated(LOOKS));
            ui.add_space(8.0);
            let accents: Vec<_> = look::ACCENTS
                .iter()
                .map(|(key, name, ..)| (*key, *name))
                .collect();
            let accent = chips(ui, t("Colour"), &mut s.accent, &translated(&accents));
            ui.add_space(8.0);
            let size = chips(
                ui,
                t("Text size"),
                &mut s.text_size,
                &translated(TEXT_SIZES),
            );
            look || accent || size
        });
        if changed {
            self.apply_look(ui.ctx());
        }
    }

    fn advanced_settings(&mut self, ui: &mut Ui) {
        look::two_columns(ui, self, Self::tools_settings, Self::expert_settings);
    }

    fn tools_settings(&mut self, ui: &mut Ui) {
        section(ui, t("Tools this app uses"));
        card(ui, |ui| self.tools_card(ui));
    }

    fn expert_settings(&mut self, ui: &mut Ui) {
        section(ui, t("For experts"));
        let s = &mut self.settings;
        card(ui, |ui| {
            let numbers = [(1, "1"), (2, "2"), (4, "4"), (8, "8")];
            chips(
                ui,
                t("Pieces to download at once"),
                &mut s.pieces_at_once,
                &numbers,
            );
            hint(
                ui,
                t(
                    "Can be faster on sites that send videos in pieces. If downloads start failing, go back to 1.",
                ),
            );
            ui.separator();
            let label = ui.label(strong(t("Extra yt-dlp options")));
            hint(
                ui,
                t("One per line. These can break downloads, so only add what you understand."),
            );
            ui.add(
                TextEdit::multiline(&mut s.extra_options)
                    .hint_text("--proxy http://127.0.0.1:8080")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .margin(10),
            )
            .labelled_by(label.id);
        });

        card(ui, |ui| {
            if button_setting(
                ui,
                t("Something not working?"),
                t(
                    "Opens a page on GitHub with the versions filled in, where you can describe the problem. It needs a free account, and nothing is sent until you press the button there.",
                ),
                t("Report a problem"),
            ) {
                self.report_problem(ui, &[]);
            }
            ui.separator();
            if button_setting(
                ui,
                t("Log"),
                t(
                    "Notes what the app does and what goes wrong. It stays on this PC unless you share it. It doesn't contain full links, but an error can show which video it was about.",
                ),
                t("Show the log"),
            ) {
                match log::path() {
                    Some(file) => show_in_folder(&file),
                    None => open(&log::folder()),
                }
            }
            ui.separator();
            if button_setting(
                ui,
                t("Start over"),
                t("Puts every setting back to how it was when you first opened the app."),
                t("Reset settings"),
            ) {
                self.question = Some(Question::Reset);
            }
        });
    }

    fn tools_card(&mut self, ui: &mut Ui) {
        let tools = self.tools.lock().unwrap().clone();
        let describe = |tool: &Tool, purpose: &str| match tool {
            Tool::Checking => t("Checking…").to_owned(),
            Tool::Missing => format!("{} {purpose}", t("Not installed.")),
            Tool::Found(version) => {
                let version = t("Version {version}.").replace("{version}", version);
                format!("{version} {purpose}")
            }
        };
        for (program, name, tool, purpose) in [
            (
                "yt-dlp",
                "yt-dlp",
                &tools.ytdlp,
                t("Does the downloading. If a site stops working, update it."),
            ),
            (
                "ffmpeg",
                "FFmpeg",
                &tools.ffmpeg,
                t("Joins and converts files."),
            ),
            (
                "deno",
                "Deno",
                &tools.deno,
                t("Some sites, such as YouTube, need it."),
            ),
        ] {
            if program != "yt-dlp" {
                ui.separator();
            }
            let text = describe(tool, purpose);
            // Any copy of yt-dlp can update itself. The others can't.
            let can_update = matches!(tool, Tool::Found(_))
                && (program == "yt-dlp" || tools.ours.contains(&program));
            if tools.updating {
                setting(ui, name, &text, 32.0, |ui| drop(ui.spinner()));
            } else if matches!(tool, Tool::Checking) {
                // The button comes back here once it's found.
                let width = look::button_width(ui, t("Update"));
                setting(ui, name, &text, width, |ui| {
                    look::skeleton(ui, vec2(width, 32.0), 8);
                });
            } else if !can_update {
                setting(ui, name, &text, 0.0, |_| {});
            } else if button_setting(ui, name, &text, t("Update"))
                && !self.to_update.contains(&program)
            {
                self.to_update.push(program);
            }
            if program == "yt-dlp" && !tools.update_result.is_empty() {
                hint(ui, &tools.update_result);
            }
        }

        if tools.fetched_size > 0 {
            ui.separator();
            let text = t("Holds the tools the app fetched for itself. It takes up {size}.")
                .replace("{size}", &download::size(tools.fetched_size as f64));
            if button_setting(ui, t("Tools folder"), &text, t("Open folder")) {
                open(&tools::folder());
            }
        }

        if !tools.missing().is_empty() {
            ui.separator();
            ui.label(strong(t("How to install what's missing")));
            #[cfg(windows)]
            {
                ui.label(t(
                    "1. Open the Start menu, type “Terminal” and press Enter.",
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("2. Paste this and press Enter:"));
                    ui.code(INSTALL_COMMAND);
                    copy_button(ui, INSTALL_COMMAND);
                });
                ui.label(t("3. When it finishes, close this app and open it again."));
            }
            if ui.link(t("Other ways to install")).clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(
                    "https://github.com/yt-dlp/yt-dlp/wiki/Installation",
                ));
            }
        }
    }

    /// What's new, once after an update and whenever someone asks for it.
    fn show_news(&mut self, ui: &mut Ui, before: &str) {
        let window = ui.ctx().content_rect().size();
        let roomy = window.y > 560.0;
        let mut done = false;
        let modal = Modal::new(Id::unique("news"))
            .frame(Frame::popup(ui.style()).inner_margin(24).corner_radius(14))
            .show(ui.ctx(), |ui| {
                ui.set_width((window.x - 90.0).min(480.0));
                ui.vertical_centered(|ui| {
                    // In a small window, the list needs the room.
                    if roomy {
                        ui.add(
                            Image::new(&look::app_icon(ui.ctx()))
                                .fit_to_exact_size(vec2(64.0, 64.0)),
                        );
                    }
                    ui.heading(t("What's new in VidHoard"));
                    ui.weak(
                        t("You now have version {version}.").replace("{version}", github::VERSION),
                    );
                });
                ui.add_space(10.0);
                ScrollArea::vertical()
                    .max_height((window.y - if roomy { 330.0 } else { 250.0 }).max(80.0))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (version, changes) in news::since(before) {
                            if *version != github::VERSION {
                                section(ui, &t("Version {version}.").replace("{version}", version));
                            }
                            for (title, text) in *changes {
                                ui.label(strong(t(title)));
                                hint(ui, t(text));
                                ui.add_space(10.0);
                            }
                        }
                    });
                ui.add_space(8.0);
                ui.vertical_centered_justified(|ui| {
                    done = primary_button(ui, t("Got it")).clicked();
                });
                ui.vertical_centered(|ui| {
                    if ui.link(t("All changes")).clicked() {
                        open_releases(ui);
                    }
                });
            });
        if done || modal.should_close() {
            self.news_since = None;
        }
    }

    fn ask(&mut self, ui: &mut Ui, question: Question) {
        let (title, text, no, yes) = match question {
            Question::Close => (
                t("Downloads are still running"),
                t(
                    "Closing the app stops them. They stay in your list, so you can carry on the next time you open it.",
                ),
                t("Keep downloading"),
                t("Stop and close"),
            ),
            Question::Reset => (
                t("Reset all settings?"),
                t(
                    "Your folders, languages, colours and everything else go back to normal. Your downloaded files are not touched.",
                ),
                t("Keep my settings"),
                t("Reset settings"),
            ),
            Question::ClearFinished => (
                t("Clear finished downloads?"),
                t("They disappear from this list, but the files stay in your folder."),
                t("Keep the list"),
                t("Clear finished"),
            ),
        };
        let mut agreed = false;
        let modal = Modal::new(Id::unique("question"))
            .frame(Frame::popup(ui.style()).inner_margin(20).corner_radius(12))
            .show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().content_rect().width() - 80.0).min(400.0));
                ui.label(strong(title).size(18.0));
                ui.label(text);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(no).clicked() {
                        self.question = None;
                    }
                    agreed = ui.button(yes).clicked();
                });
            });
        if modal.should_close() || agreed {
            self.question = None;
        }
        if self.question.is_none() && !agreed {
            // They'd rather keep downloading, so closing later is just closing.
            github::REOPEN.store(false, Ordering::Relaxed);
        }
        match question {
            Question::Close if agreed => {
                self.close_confirmed = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            Question::Reset if agreed => {
                self.settings = Settings::default();
                self.apply_look(ui.ctx());
            }
            Question::ClearFinished if agreed => {
                self.jobs
                    .retain(|job| !FINISHED.contains(&job.state().status));
                self.pictures
                    .keep_only(self.jobs.iter().map(picture_source));
            }
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !matches!(self.tab, Tab::Video | Tab::Audio)
            && let Some(clip) = &mut self.clip
        {
            // Nobody expects to hear a video they can't see.
            clip.stop();
        }
        #[cfg(not(windows))]
        self.take_chosen_folder();
        self.sort_out();
        self.start_updates(ctx);
        self.start_waiting_jobs(ctx);
        // The files may have been moved or deleted while someone was elsewhere.
        let in_front = ctx.input(|i| i.viewport().focused != Some(false));
        let looking = in_front && self.tab == Tab::Downloads;
        if looking && !self.was_looking {
            download::check_files(&self.jobs, ctx);
        }
        self.was_looking = looking;
        let busy = self.active_jobs() > 0;
        if self.was_busy && !busy && self.settings.flash_when_done {
            // Windows ignores this if the app is already in front.
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                UserAttentionType::Informational,
            ));
        }
        self.was_busy = busy;
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_confirmed && busy {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.question = Some(Question::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.sort_out();
        if let Some(folder) = &self.records {
            // What was saved the last time, because the new one is only written after this.
            copy_settings(folder);
        }
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
        eframe::set_value(storage, MEMORY_KEY, &self.memory());
    }

    fn on_exit(&mut self) {
        tools::stop();
        self.clip = None;
        for job in &self.jobs {
            job.cancel();
        }
    }
}

enum Action {
    Cancel,
    Pause,
    Retry,
    /// Download it even though it was downloaded before.
    Again,
    /// Remove it from the list, and its files from this PC.
    Delete,
    Report,
}

const FINISHED: &[Status] = &[Status::Done, Status::Cancelled];

/// Where to get the picture for a download.
fn picture_source(job: &Job) -> Source {
    let state = job.state();
    let is_there = state.status == Status::Done && !state.missing;
    Source {
        links: state.thumbnails.clone(),
        file: state.files.first().filter(|_| is_there).cloned(),
        audio: job.request.audio,
    }
}

fn job_row(ui: &mut Ui, job: &Job, picture: Picture) -> Option<Action> {
    let state = job.state();
    let mut action = None;
    let title = match state.title.as_str() {
        "" => &job.request.url,
        title => title,
    };
    let file = state.files.first();
    let file = file.filter(|_| state.status == Status::Done && !state.missing);
    // yt-dlp hasn't said yet what's behind the link.
    let unknown = state.status == Status::Running && state.title.is_empty();
    let picture = match picture {
        Picture::None if unknown => Picture::Coming,
        picture => picture,
    };
    ui.horizontal_top(|ui| {
        // In a small space, long translations need the room for their buttons.
        let scale = match ui.available_width() {
            ..400.0 => 0.6,
            ..560.0 => 0.8,
            _ => 1.0,
        };
        if scale < 1.0 {
            ui.spacing_mut().button_padding.x = 10.0;
        }
        let size = vec2(160.0, 90.0) * scale;
        if thumbnail(ui, size, job.request.audio, picture, file.is_some())
            && let Some(file) = file
        {
            open(file);
        }
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(Label::new(strong(title)).truncate());
            if !state.creator.is_empty() {
                ui.add(Label::new(RichText::new(&state.creator).weak()).truncate());
            } else if unknown {
                ui.add_space(4.0);
                look::skeleton(ui, vec2(ui.available_width().min(140.0), 12.0), 4);
                ui.add_space(4.0);
            }
            status_line(ui, job, &state);
            if state.status == Status::Running {
                look::progress(ui, state.fraction);
            }
            ui.add_space(2.0);
            if !job.is_being_deleted() {
                ui.horizontal_wrapped(|ui| action = job_buttons(ui, &state, file));
            }
        });
    });
    if state.status == Status::Failed && !state.errors.is_empty() {
        ui.collapsing(t("Technical details"), |ui| {
            ui.label(RichText::new(state.errors.join("\n")).small().weak());
            if ui.link(t("Report a problem")).clicked() {
                action = Some(Action::Report);
            }
        });
    }
    action
}

/// The picture of a download, with a sign for video or audio. Returns whether it was clicked.
fn thumbnail(ui: &mut Ui, size: Vec2, audio: bool, picture: Picture, can_play: bool) -> bool {
    let sense = if can_play {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let kind = if audio { t("Audio") } else { t("Video") };
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, kind));
    let p = palette(ui);
    let symbol = if audio { look::AUDIO } else { look::VIDEO };
    let picture = match picture {
        Picture::Ready(picture) => picture,
        Picture::Coming => {
            look::paint_skeleton(ui, rect, 8);
            return response.clicked();
        }
        Picture::None => {
            ui.painter().rect_filled(rect, 8, p.control);
            look::paint_symbol(ui, rect, symbol, 26.0, p.weak);
            return response.clicked();
        }
    };
    Image::new(&picture).corner_radius(8).paint_at(ui, rect);
    // The dark corner keeps the sign visible on any picture.
    let corner = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(26.0, 24.0));
    ui.painter()
        .rect_filled(corner, 6, clip::NO_PICTURE.gamma_multiply(0.65));
    look::paint_symbol(ui, corner, symbol, 14.0, clip::ON_PICTURE);
    if can_play && (response.hovered() || response.has_focus()) {
        let edge = Stroke::new(2.0, p.accent);
        ui.painter().rect_stroke(rect, 8, edge, StrokeKind::Outside);
    }
    response.clicked()
}

/// What a download is doing, or how it ended.
fn status_line(ui: &mut Ui, job: &Job, state: &State) {
    let p = palette(ui);
    let (text, colour) = match state.status {
        _ if job.is_being_deleted() => (t("Deleting…"), p.weak),
        _ if job.not_deleted => (
            t("The file wasn't deleted. If it's open in another app, close it and try again."),
            p.bad,
        ),
        Status::Waiting => (t("Waiting for its turn"), p.weak),
        Status::Done if state.missing => (t("The file has been moved or deleted."), p.weak),
        Status::Done => (state.activity.as_str(), p.accent),
        Status::Failed => (state.activity.as_str(), p.bad),
        Status::Running | Status::Cancelled | Status::Paused => (state.activity.as_str(), p.weak),
    };
    let text = match state.position.as_str() {
        "" => text.to_owned(),
        position => format!("{position}  ·  {text}"),
    };
    ui.colored_label(colour, text);
}

fn job_buttons(ui: &mut Ui, state: &State, file: Option<&PathBuf>) -> Option<Action> {
    let mut action = None;
    let mut button = |ui: &mut Ui, label: &str, does: Action| {
        if ui.button(label).clicked() {
            action = Some(does);
        }
    };
    match state.status {
        Status::Waiting | Status::Running => {
            button(ui, t("Pause"), Action::Pause);
            button(ui, t("Cancel"), Action::Cancel);
        }
        Status::Done => {
            if let Some(file) = file {
                if ui.button(t("Play")).clicked() {
                    open(file);
                }
                if ui.button(t("Show in folder")).clicked() {
                    show_in_folder(file);
                }
            }
            if state.had_already || state.missing {
                button(ui, t("Download it again"), Action::Again);
            }
            button(ui, t("Delete"), Action::Delete);
        }
        Status::Failed | Status::Cancelled | Status::Paused => {
            let retry = match state.status {
                Status::Paused => t("Resume"),
                _ => t("Try again"),
            };
            button(ui, retry, Action::Retry);
            button(ui, t("Delete"), Action::Delete);
        }
    }
    action
}

/// The place for the preview, which is the same before and after the video is found.
fn preview_place(ui: &mut Ui) -> (Rect, egui::Response) {
    let [w, h] = clip::PICTURE.map(|side| side as f32);
    // As big as fits, but the bar below it should stay in view. The rest of the page takes 720.
    let window = ui.ctx().content_rect().height();
    let highest = (window * 0.42).clamp(160.0, 320.0).max(window - 720.0);
    let width = ui.available_width().min(highest * w / h);
    let place = vec2(ui.available_width(), width * h / w);
    let (rect, response) = ui.allocate_exact_size(place, Sense::hover());
    let rect = Rect::from_center_size(rect.center(), vec2(width, place.y));
    (rect, response)
}

/// Keeps the room for the preview, its button and the bar while the video is being looked up.
fn preview_skeleton(ui: &mut Ui) {
    let (rect, _) = preview_place(ui);
    look::paint_skeleton(ui, rect, 8);
    let button = look::button_width(ui, t("Play this part"));
    look::skeleton(ui, vec2(button, ui.spacing().interact_size.y), 8);
    look::skeleton(ui, vec2(ui.available_width(), look::RANGE_BAR), 4);
}

fn preview(ui: &mut Ui, clip: &Clip) {
    let (rect, response) = preview_place(ui);
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, t("The part to save")));
    match &clip.picture {
        Some(picture) => Image::new(picture).corner_radius(8).paint_at(ui, rect),
        None => look::paint_skeleton(ui, rect, 8),
    }
    if clip.is_loading() {
        // The circle keeps it visible on any picture.
        let dark = clip::NO_PICTURE.gamma_multiply(0.6);
        let light = clip::ON_PICTURE;
        ui.painter().circle_filled(rect.center(), 30.0, dark);
        let middle = Rect::from_center_size(rect.center(), vec2(32.0, 32.0));
        Spinner::new().color(light).paint_at(ui, middle);
    }
}

fn page_title(ui: &mut Ui, title: &str, explanation: &str) {
    ui.heading(title);
    ui.weak(explanation);
    ui.add_space(10.0);
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(strong(title).color(palette(ui).weak));
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}

fn text_box(ui: &mut Ui, text: &mut String) -> egui::Response {
    ui.add(
        TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .margin(8),
    )
}

#[cfg(windows)]
fn copy_button(ui: &mut Ui, command: &str) {
    if ui.button(t("Copy")).clicked() {
        ui.ctx().copy_text(command.into());
    }
}

fn open_releases(ui: &Ui) {
    let page = format!("{}/releases/latest", github::PAGE);
    ui.ctx().open_url(OpenUrl::new_tab(page));
}

/// Opens a folder, or a file in its usual app.
#[cfg(not(windows))]
fn open(path: &Path) {
    let mut command = hidden_command("xdg-open");
    command.arg(path);
    // It may take as long as that app is open.
    thread::spawn(move || {
        let result = command.output();
        if !result.as_ref().is_ok_and(|output| output.status.success()) {
            log::write(&format!("xdg-open: {result:?}"));
        }
    });
}

#[cfg(not(windows))]
fn show_in_folder(file: &Path) {
    let file = file.to_owned();
    thread::spawn(move || {
        // Every file manager answers to this. A plain address, or commas would split it.
        let path = file.to_string_lossy();
        let path: Vec<String> = path.split('/').map(github::encoded).collect();
        let shown = hidden_command("dbus-send")
            .args(["--session", "--print-reply"])
            .arg("--dest=org.freedesktop.FileManager1")
            .arg("/org/freedesktop/FileManager1")
            .arg("org.freedesktop.FileManager1.ShowItems")
            .arg(format!("array:string:file://{}", path.join("/")))
            .arg("string:")
            .output();
        if !shown.is_ok_and(|output| output.status.success())
            && let Some(folder) = file.parent()
        {
            open(folder);
        }
    });
}

/// Opens a folder, or a file in its usual app.
#[cfg(windows)]
fn open(path: &Path) {
    let _ = Command::new("explorer").arg(path).spawn();
}

#[cfg(windows)]
fn show_in_folder(file: &Path) {
    use std::os::windows::process::CommandExt;
    // Explorer needs the quotes around the path only, which `arg` would not do.
    let _ = Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", file.display()))
        .spawn();
}

/// Asks a program for its version, which is the given word of the first line it prints.
fn version(program: &str, argument: &str, word: usize) -> Tool {
    match hidden_command(program).arg(argument).output() {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            let line = text.lines().next().unwrap_or("");
            Tool::Found(line.split_whitespace().nth(word).unwrap_or("").into())
        }
        _ => Tool::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    /// The app without a window, the internet or anything really starting.
    fn harness(settings: Settings, memory: Memory) -> Harness<'static, App> {
        let settings = Settings {
            // With no downloads allowed at once, nothing really starts.
            at_once: 0,
            language: "en".into(),
            ..settings
        };
        // Tall, because only what is on screen can be clicked.
        let mut ui = Harness::builder()
            .with_size([980.0, 1400.0])
            .build_eframe(|cc| App::new(&cc.egui_ctx, settings, memory));
        ui.run();
        ui
    }

    fn click(ui: &mut Harness<App>, label: &str) {
        ui.get_by_label(label).click();
        ui.run();
    }

    fn add_job(ui: &mut Harness<App>, url: &str, status: Status) {
        let job = Job::new(Request {
            url: url.into(),
            audio: false,
            settings: Settings::default(),
            part: None,
            again: false,
        });
        job.state().status = status;
        // A known size, because an unknown one is shown with an endless animation.
        job.state().fraction = Some(0.5);
        ui.state_mut().jobs.push(job);
    }

    fn statuses(ui: &Harness<App>) -> Vec<Status> {
        let jobs = ui.state().jobs.iter();
        jobs.map(|job| job.state().status).collect()
    }

    #[test]
    fn damaged_settings_come_back() {
        let folder = std::env::temp_dir().join(format!("vidhoard-copy-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (file, copy) = settings_files(&folder);
        let start = || {
            bring_back_settings(&folder);
            fs::read_to_string(&file).unwrap_or_default()
        };
        assert_eq!(start(), "", "a first start");
        let good = "{\n    \"app\": \"(a:1)\",\n}";
        fs::write(&file, good).unwrap();
        assert_eq!(start(), good);
        for damaged in ["", "{\n    \"app\": \"(a:1)", "{\n    \"app\": \"(x:{\\n}"] {
            fs::write(&file, damaged).unwrap();
            copy_settings(&folder);
            assert_eq!(fs::read_to_string(&copy).unwrap(), good, "kept");
            assert_eq!(start(), good, "{damaged:?}");
        }
        fs::remove_file(&file).unwrap();
        assert_eq!(start(), "", "deleted to start over");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn one_video_is_not_downloaded_twice_at_once() {
        let mut ui = harness(Settings::default(), Memory::default());
        // There's no such video, in case this ever starts it.
        let links = [
            "https://youtu.be/aaaaaaaaaaa?si=x",
            "https://www.youtube.com/watch?v=aaaaaaaaaaa",
        ];
        add_job(&mut ui, links[0], Status::Running);
        add_job(&mut ui, links[1], Status::Waiting);
        ui.state().tools.lock().unwrap().ytdlp = Tool::Missing;
        ui.state_mut().settings.at_once = 5;
        ui.run();
        assert_eq!(statuses(&ui), [Status::Running, Status::Waiting]);
    }

    #[test]
    fn a_part_can_be_chosen() {
        let mut ui = harness(Settings::default(), Memory::default());
        ui.state_mut().links = "https://example.com/a".into();
        ui.get_by_role_and_label(egui::Role::Switch, "Save only a part")
            .click();
        ui.run();
        for (from, to, problem) in [
            ("", "", "Write times like 1:30 or 1:02:03."),
            ("soon", "", "Write times like 1:30 or 1:02:03."),
            ("2:00", "1:00", "The end has to be later than the start."),
        ] {
            ui.state_mut().part_from = from.into();
            ui.state_mut().part_to = to.into();
            click(&mut ui, "Download");
            ui.get_by_label(problem);
            assert!(ui.state().jobs.is_empty());
        }

        ui.state_mut().part_from.clear();
        ui.state_mut().part_to.clear();
        for (label, time) in [("From", "1:30"), ("To", "2:45")] {
            ui.get_by_role_and_label(egui::Role::TextInput, label)
                .focus();
            ui.run();
            ui.event(Event::Text(time.into()));
            ui.run();
        }
        assert!(
            ui.query_by_label("The end has to be later than the start.")
                .is_none()
        );
        click(&mut ui, "Download");
        let app = ui.state();
        assert_eq!(app.jobs[0].request.part, Part::parse("1:30", "2:45").ok());
        assert!(!app.part && app.part_from.is_empty() && app.part_to.is_empty());
    }

    #[test]
    fn a_part_is_chosen_on_the_bar() {
        let mut ui = harness(Settings::default(), Memory::default());
        ui.state_mut().links = "https://example.com/a".into();
        ui.state_mut().part = true;
        ui.run();
        // Without the tools nothing is looked up, but it doesn't ask for a link that's there.
        assert!(ui.state().clip.is_none());
        ui.get_by_label("Looking up the link…");
        ui.state().tools.lock().unwrap().ffmpeg = Tool::Missing;
        ui.run();
        ui.get_by_label_contains("There's no preview");
        ui.state_mut().clip = Some(Clip::example(200.0));
        ui.run();
        let times = |ui: &Harness<'_, App>| {
            let app = ui.state();
            (app.part_from.clone(), app.part_to.clone())
        };
        assert_eq!(times(&ui), ("0:00".into(), "3:20".into()));
        assert_eq!(ui.state().chosen_part(), Ok(None), "all of it is no part");
        ui.state_mut().part_from = "5:00".into();
        ui.state_mut().part_to = "6:00".into();
        assert_eq!(
            ui.state().chosen_part(),
            Err("The video is shorter than the start time you chose.")
        );
        ui.state_mut().part_from = "0:00".into();
        ui.state_mut().part_to = "3:20".into();

        let drag = |ui: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2| {
            ui.event(Event::PointerMoved(from));
            ui.run();
            for (at, pressed) in [(from, true), (to, false)] {
                ui.event(Event::PointerMoved(at));
                ui.run();
                ui.event(Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                });
                ui.run();
            }
        };
        let place = |ui: &Harness<'_, App>, name: &str| ui.get_by_label(name).rect();
        let bar = place(&ui, "The part to save").shrink2(vec2(12.0, 0.0));
        let at = |share: f32| egui::pos2(bar.left() + bar.width() * share, bar.center().y);

        let start = place(&ui, "Start of the part").center();
        drag(&mut ui, start, at(0.25) - vec2(6.0, 0.0));
        let end = place(&ui, "End of the part").center();
        drag(&mut ui, end, at(0.5) + vec2(6.0, 0.0));
        let near = |ui: &Harness<'_, App>, from: f64, to: f64| {
            let range = ui.state().times(200.0);
            let near = |a: f64, b: f64| (a - b).abs() < 1.0;
            assert!(near(range.0, from) && near(range.1, to), "{range:?}");
        };
        near(&ui, 50.0, 100.0);
        // The middle moves all of it, but not past the end.
        drag(&mut ui, at(0.375), at(0.625));
        near(&ui, 100.0, 150.0);
        drag(&mut ui, at(0.625), at(1.0));
        near(&ui, 150.0, 200.0);
        // Outside the part, the nearest end comes to the pointer.
        drag(&mut ui, at(0.1), at(0.2));
        near(&ui, 40.0, 200.0);
        let part = ui.state().chosen_part().unwrap().unwrap();
        let from = ui.state().part_from.clone();
        assert_eq!(part, Part::parse(&from, "").unwrap(), "up to the very end");
        // The start can't pass the end.
        ui.state_mut().part_to = "1:00".into();
        ui.run();
        let start = place(&ui, "Start of the part").center();
        drag(&mut ui, start, at(0.9));
        near(&ui, 59.5, 60.0);

        // Typing moves the bar, and nonsense is left for the Download button to explain.
        ui.state_mut().part_from = "x".into();
        ui.run();
        assert!(ui.state().chosen_part().is_err());

        ui.state_mut().clip = Some(Clip::failed("This video is private."));
        ui.run();
        ui.get_by_label("This video is private.");
        // Another link has its own times.
        ui.state_mut().links = "https://example.com/b".into();
        ui.run();
        assert!(ui.state().clip.is_none() && ui.state().part_from.is_empty());
        ui.state_mut().links += " https://example.com/c";
        ui.run();
        ui.get_by_label_contains("With several links");
    }

    #[test]
    fn copied_links_are_offered_once() {
        let question = "You copied this link. Do you want to use it?";
        let link = || Some("https://example.com/copied".to_owned());
        let mut ui = harness(Settings::default(), Memory::default());
        assert!(ui.query_by_label(question).is_none());

        ui.state_mut().links = "https://example.com/typed".into();
        ui.state_mut().offer(link());
        ui.run();
        ui.get_by_label(question);
        click(&mut ui, "Use it");
        assert_eq!(
            ui.state().links,
            "https://example.com/typed\nhttps://example.com/copied\n"
        );
        assert!(ui.query_by_label(question).is_none());

        // Neither again now, nor after opening the app again.
        ui.state_mut().offer(link());
        assert!(ui.state().copied_link.is_none());
        let memory = ui.state().memory();
        let mut ui = harness(Settings::default(), memory);
        ui.state_mut().offer(link());
        assert!(ui.state().copied_link.is_none());

        ui.state_mut()
            .offer(Some("https://example.com/other".into()));
        ui.run();
        click(&mut ui, "No thanks");
        assert!(ui.query_by_label(question).is_none() && ui.state().links.is_empty());

        ui.state_mut()
            .offer(Some("https://example.com/pasted".into()));
        ui.state_mut().links = "https://example.com/pasted".into();
        ui.run();
        assert!(ui.query_by_label(question).is_none());

        add_job(&mut ui, "https://example.com/listed", Status::Done);
        ui.state_mut()
            .offer(Some("https://example.com/listed".into()));
        assert!(ui.state().copied_link.is_none());
        ui.state_mut().settings.offer_copied_links = false;
        ui.state_mut().offer(Some("https://example.com/new".into()));
        assert!(ui.state().copied_link.is_none());
    }

    #[test]
    fn downloads_are_paused_and_retried() {
        use Status::{Cancelled, Done, Failed, Paused, Waiting};
        let mut ui = harness(Settings::default(), Memory::default());
        ui.state_mut().tab = Tab::Downloads;
        add_job(&mut ui, "https://example.com/a", Waiting);
        ui.run();
        click(&mut ui, "Pause");
        assert_eq!(statuses(&ui), [Paused]);
        assert!(ui.query_by_label("Pause all").is_none());
        click(&mut ui, "Resume");
        assert_eq!(statuses(&ui), [Waiting]);

        add_job(&mut ui, "https://example.com/b", Waiting);
        add_job(&mut ui, "https://example.com/c", Failed);
        add_job(&mut ui, "https://example.com/d", Done);
        add_job(&mut ui, "https://example.com/e", Cancelled);
        ui.run();
        click(&mut ui, "Pause all");
        assert_eq!(statuses(&ui), [Paused, Paused, Failed, Done, Cancelled]);
        click(&mut ui, "Retry all failed");
        assert_eq!(statuses(&ui), [Paused, Paused, Waiting, Done, Cancelled]);
        click(&mut ui, "Resume all");
        assert_eq!(statuses(&ui), [Waiting, Waiting, Waiting, Done, Cancelled]);

        assert!(ui.query_by_label("Download it again").is_none());
        ui.state().jobs[3].state().had_already = true;
        ui.run();
        click(&mut ui, "Download it again");
        assert_eq!(statuses(&ui)[3], Waiting);
        assert!(ui.state().jobs[3].request.again);
    }

    /// Deletes for good, because tests shouldn't fill anyone's Recycle Bin.
    fn delete_for_good(files: &[PathBuf]) -> bool {
        files.iter().all(|file| std::fs::remove_file(file).is_ok())
    }

    #[test]
    fn deleting_removes_the_entry_and_its_file() {
        let folder = std::env::temp_dir().join(format!("vidhoard-list-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut ui = harness(Settings::default(), Memory::default());
        ui.state_mut().tab = Tab::Downloads;
        let add = |ui: &mut Harness<App>, name: &str, title: &str| {
            let file = folder.join(name);
            std::fs::write(&file, "x").unwrap();
            add_job(ui, &format!("https://example.com/{title}"), Status::Done);
            let job = ui.state().jobs.last().unwrap();
            let mut state = job.state();
            state.title = title.into();
            state.creator = "Cat Channel".into();
            state.files = vec![file.clone()];
            file
        };
        let wait = |ui: &mut Harness<App>| {
            for _ in 0..200 {
                ui.step();
                if !ui.state().jobs.iter().any(Job::is_being_deleted) {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            ui.run();
        };

        let dogs = add(&mut ui, "Dogs.mp4", "Dogs");
        let cats = add(&mut ui, "Cats.mp4", "Cats");
        ui.state_mut().delete = |_| false;
        ui.run();
        assert_eq!(ui.get_all_by_label("Cat Channel").count(), 2);
        // The newest is at the top.
        ui.get_all_by_label("Delete").next().unwrap().click();
        wait(&mut ui);
        ui.get_by_label_contains("The file wasn't deleted.");
        assert!(cats.exists() && ui.state().jobs.len() == 2);

        ui.state_mut().delete = delete_for_good;
        ui.get_all_by_label("Delete").next().unwrap().click();
        wait(&mut ui);
        assert!(!cats.exists() && dogs.exists());
        assert_eq!(ui.state().jobs.len(), 1);
        assert_eq!(ui.state().jobs[0].state().title, "Dogs");

        // Clearing the list is something else: the files stay.
        click(&mut ui, "Clear finished");
        click(&mut ui, "Keep the list");
        assert_eq!(ui.state().jobs.len(), 1);
        click(&mut ui, "Clear finished");
        ui.get_all_by_label("Clear finished")
            .last()
            .unwrap()
            .click();
        ui.run();
        assert!(ui.state().jobs.is_empty() && dogs.exists());

        // A file someone deleted themselves can be downloaded again.
        let gone = add(&mut ui, "Gone.mp4", "Gone");
        std::fs::remove_file(gone).unwrap();
        ui.state().jobs[0].state().check_file();
        ui.run();
        ui.get_by_label("The file has been moved or deleted.");
        assert!(ui.query_by_label("Play").is_none());
        click(&mut ui, "Download it again");
        assert_eq!(statuses(&ui), [Status::Waiting]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_long_list_is_drawn_only_where_it_is_seen() {
        let mut ui = harness(Settings::default(), Memory::default());
        ui.state_mut().tab = Tab::Downloads;
        for index in 0..REMEMBERED_JOBS {
            add_job(
                &mut ui,
                &format!("https://example.com/{index}"),
                Status::Done,
            );
        }
        ui.run();
        ui.run();
        let drawn = ui.query_all_by_label("Delete").count();
        assert!((5..30).contains(&drawn), "{drawn}");
        ui.get_by_label("https://example.com/999");
        assert!(ui.query_by_label("https://example.com/5").is_none());
    }

    #[test]
    fn late_checks_do_not_offer_what_was_just_updated() {
        let tools = Tools {
            ytdlp: Tool::Found("2026.12.12".into()),
            deno: Tool::Found("2.5.0".into()),
            ..Tools::default()
        };
        let mut updates = Updates::default();
        let found = [
            (APP_NAME, "9.0.0"),
            ("yt-dlp", "2026.12.12"),
            ("deno", "2.6.0"),
        ];
        updates.keep(found.map(|(p, v)| (p, v.to_owned())).to_vec(), &tools);
        assert_eq!(updates.names(), ["VidHoard 9.0.0", "deno 2.6.0"]);
    }

    #[test]
    fn the_app_itself_does_not_wait_for_the_tools() {
        let mut updates = Updates::default();
        updates.add_app((APP_NAME, "9.0.0".into()));
        updates.add_app((APP_NAME, "9.0.0".into()));
        assert_eq!(updates.names(), ["VidHoard 9.0.0"]);

        let mut ui = harness(Settings::default(), Memory::default());
        *ui.state().updates.lock().unwrap() = updates;
        ui.run();
        ui.get_by_label("An update is ready");
        let app = ui.state_mut();
        assert!(matches!(app.tools.lock().unwrap().ytdlp, Tool::Checking));
        app.to_update = vec![APP_NAME];
        assert!(app.can_update());
        app.to_update = vec!["yt-dlp", APP_NAME];
        assert!(!app.can_update(), "yt-dlp is still being looked for");
        app.to_update.clear();
    }

    #[test]
    fn news_is_shown_once_after_an_update() {
        let title = "What's new in VidHoard";
        let from = |version: &str| Memory {
            version: version.into(),
            ..Memory::default()
        };
        // Someone new has nothing to catch up on.
        let ui = harness(Settings::default(), Memory::default());
        assert!(ui.query_by_label(title).is_none());

        // Version 1.2.0 saved no version.
        let mut storage = Saved::default();
        eframe::set_value(&mut storage, MEMORY_KEY, &from(""));
        let saved = eframe::Storage::get_string(&storage, MEMORY_KEY).unwrap();
        let older = saved.replace("version:\"\",", "");
        assert_ne!(saved, older);
        eframe::Storage::set_string(&mut storage, MEMORY_KEY, older);
        let memory: Memory = eframe::get_value(&storage, MEMORY_KEY).unwrap();
        let mut ui = harness(Settings::default(), memory);
        for size in [MIN_SIZE, [980.0, 760.0]] {
            ui.set_size(size.into());
            ui.run();
            // A long list takes three frames to get its new height. Moving the mouse draws them.
            ui.run_steps(4);
            let window = Rect::from_min_size(egui::pos2(0.0, 0.0), size.into());
            for label in [title, "Got it", "All changes"] {
                let place = ui.get_by_label(label).rect();
                assert!(
                    window.contains_rect(place),
                    "{label} at {place} in {size:?}"
                );
            }
        }
        click(&mut ui, "Got it");
        assert!(ui.query_by_label(title).is_none());

        // It doesn't come back, but can be opened again.
        eframe::App::save(ui.state_mut(), &mut storage);
        let memory: Memory = eframe::get_value(&storage, MEMORY_KEY).unwrap();
        assert_eq!(memory.version, github::VERSION);
        let mut ui = harness(Settings::default(), memory);
        assert!(ui.query_by_label(title).is_none());
        click(&mut ui, "What's new");
        ui.get_by_label(title);
    }

    #[test]
    fn updates_are_offered() {
        let mut ui = harness(Settings::default(), Memory::default());
        let offer = "An update is ready";
        assert!(ui.query_by_label(offer).is_none());
        let found = |version: &str| vec![(APP_NAME, version.to_owned()), ("yt-dlp", "3".into())];
        let set = |ui: &mut Harness<App>, updates| {
            *ui.state().updates.lock().unwrap() = updates;
            ui.run();
        };
        set(
            &mut ui,
            Updates {
                found: found("9.0.0"),
                ..Updates::default()
            },
        );
        ui.get_by_label("VidHoard 9.0.0, yt-dlp 3");
        ui.get_by_label("What's new");
        // It's there on every tab, and in a small window as a symbol.
        for size in [MIN_SIZE, [980.0, 1400.0]] {
            ui.set_size(size.into());
            for tab in [Tab::Audio, Tab::Downloads, Tab::Settings, Tab::Video] {
                ui.state_mut().tab = tab;
                ui.run();
                let button = ui.get_by_label("Update now").rect();
                assert!(button.right() < 216.0 && button.bottom() > size[1] - 40.0);
            }
        }

        // The tools are found, so only the running download holds the update back.
        add_job(&mut ui, "https://example.com/a", Status::Running);
        add_job(&mut ui, "https://example.com/b", Status::Waiting);
        ui.state().tools.lock().unwrap().ytdlp = Tool::Found("1".into());
        click(&mut ui, "Update now");
        ui.get_by_label("Waiting to update");
        // Room for more downloads, but none may start now.
        ui.state_mut().settings.at_once = 5;
        ui.run();
        assert_eq!(ui.state().to_update, ["yt-dlp", APP_NAME]);
        assert_eq!(statuses(&ui), [Status::Running, Status::Waiting]);
        ui.state_mut().settings.at_once = 0;
        click(&mut ui, "Don't update now");
        assert!(ui.state().to_update.is_empty());
        ui.get_by_label(offer);
        // The app alone doesn't have to wait, but the tools do.
        ui.state_mut().to_update = vec![APP_NAME];
        assert!(ui.state().can_update());
        ui.state_mut().to_update = vec!["deno"];
        assert!(!ui.state().can_update());
        ui.state_mut().to_update.clear();
        ui.state_mut().jobs.clear();

        let wait = "New downloads wait until this is finished.";
        set(
            &mut ui,
            Updates {
                progress: Some(0.3),
                ..Updates::default()
            },
        );
        ui.get_by_label("Updating…");
        assert!(ui.query_by_label(wait).is_none() && !ui.state().can_update());
        ui.state().tools.lock().unwrap().updating = true;
        ui.run();
        ui.get_by_label(wait);

        // Back to looking for the tools, so that trying again can't start anything.
        // The app alone wouldn't wait for them, and this test would really update itself.
        *ui.state().tools.lock().unwrap() = Tools::default();
        set(
            &mut ui,
            Updates {
                found: found("9.0.1"),
                problem: "VidHoard: no internet".into(),
                failed: vec!["yt-dlp", APP_NAME],
                ..Updates::default()
            },
        );
        ui.get_by_label("VidHoard: no internet");
        ui.get_by_label("Get it from the website");
        click(&mut ui, "Try again");
        assert_eq!(ui.state().to_update, ["yt-dlp", APP_NAME]);
        click(&mut ui, "Don't update now");
        click(&mut ui, "Not now");
        assert!(ui.query_by_label("VidHoard: no internet").is_none());
        ui.get_by_label(offer);

        set(
            &mut ui,
            Updates {
                ready: true,
                ..Updates::default()
            },
        );
        ui.get_by_label("The new version is ready");
        ui.get_by_label("Do it now");
        set(&mut ui, Updates::default());
        ui.get_by_label("Look for updates");
    }

    #[derive(Default)]
    struct Saved(std::collections::HashMap<String, String>);

    impl eframe::Storage for Saved {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn the_list_is_remembered() {
        let mut ui = harness(Settings::default(), Memory::default());
        add_job(&mut ui, "https://example.com/unfinished", Status::Running);
        add_job(&mut ui, "https://example.com/failed", Status::Failed);
        for index in 0..REMEMBERED_JOBS + 5 {
            add_job(
                &mut ui,
                &format!("https://example.com/{index}"),
                Status::Done,
            );
        }
        {
            let app = ui.state_mut();
            app.jobs[0].request.part = Part::parse("1:30", "").ok();
            app.jobs[0].state().title = "Cats | \"Dogs\" é".into();
            app.jobs[1].state().errors = vec!["ERROR: x\ny".into()];
            app.offered_link = "https://example.com/offered".into();
            app.settings.audio_format = "flac".into();
        }

        let mut storage = Saved::default();
        eframe::App::save(ui.state_mut(), &mut storage);
        let settings = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        let memory = eframe::get_value(&storage, MEMORY_KEY).unwrap();
        let ui = harness(settings, memory);
        let app = ui.state();
        assert!(app.tab == Tab::Downloads, "unfinished downloads are shown");
        assert_eq!(app.settings.audio_format, "flac");
        assert_eq!(app.offered_link, "https://example.com/offered");
        assert_eq!(app.jobs.len(), REMEMBERED_JOBS + 2);
        assert_eq!(
            statuses(&ui)[..3],
            [Status::Paused, Status::Failed, Status::Done]
        );
        assert_eq!(app.jobs[0].request.part, Part::parse("1:30", "").ok());
        assert_eq!(app.jobs[0].state().title, "Cats | \"Dogs\" é");
        assert_eq!(app.jobs[1].state().errors, ["ERROR: x\ny"]);
        assert_eq!(app.jobs[2].request.url, "https://example.com/5");

        // Version 1.2.0 also saved this. Leaving it out mustn't lose anyone's list.
        let saved = eframe::Storage::get_string(&storage, MEMORY_KEY).unwrap();
        let older = saved.replacen('(', "(hidden_updates:[\"yt-dlp 3\"],", 1);
        eframe::Storage::set_string(&mut storage, MEMORY_KEY, older);
        let memory: Memory = eframe::get_value(&storage, MEMORY_KEY).unwrap();
        assert_eq!(memory.jobs.len(), REMEMBERED_JOBS + 2);

        // Something unreadable, such as from a much newer version, only loses the list.
        eframe::Storage::set_string(&mut storage, MEMORY_KEY, "(jobs: 5)".into());
        assert!(eframe::get_value::<Memory>(&storage, MEMORY_KEY).is_none());
        assert!(eframe::get_value::<Settings>(&storage, eframe::APP_KEY).is_some());
    }

    /// From the smallest window to a 4K screen, nothing may stick out at the sides.
    #[test]
    fn every_page_fits_every_window() {
        let mut ui = harness(Settings::default(), Memory::default());
        for status in [
            Status::Done,
            Status::Failed,
            Status::Cancelled,
            Status::Paused,
            Status::Running,
        ] {
            add_job(&mut ui, "https://example.com/a?long=0123456789", status);
        }
        let app = ui.state_mut();
        app.settings.subtitles = true;
        app.settings.skip_sponsors = true;
        app.settings.separate_audio_folder = true;
        app.settings.file_name.clear();
        app.offer(Some("https://example.com/copied?long=0123456789".into()));
        let pages: Vec<(Tab, Section)> = [Tab::Video, Tab::Audio, Tab::Downloads]
            .into_iter()
            .map(|tab| (tab, Section::General))
            .chain(
                Section::ALL
                    .iter()
                    .map(|(section, _)| (Tab::Settings, *section)),
            )
            .collect();
        for size in [
            MIN_SIZE,
            [683.0, 700.0],
            [SMALL_WINDOW - 1.0, 600.0],
            [SMALL_WINDOW, 600.0],
            [980.0, 760.0],
            [1366.0, 705.0],
            [1920.0, 1017.0],
            [3840.0, 2097.0],
        ] {
            ui.set_size(size.into());
            for (tab, section) in &pages {
                for clip in [None, Some(Clip::example(200.0))] {
                    let app = ui.state_mut();
                    // Everything that can go wrong at once, and then nothing.
                    let trouble = clip.is_none();
                    *app.tools.lock().unwrap() = Tools {
                        ytdlp: Tool::Missing,
                        setup_problem: if trouble { "yt-dlp: no internet" } else { "" }.into(),
                        fetched_size: 200_000_000,
                        ..Tools::default()
                    };
                    app.updates.lock().unwrap().problem = if trouble { "x: x" } else { "" }.into();
                    app.updates.lock().unwrap().failed = vec![APP_NAME];
                    app.question = trouble.then_some(Question::Reset);
                    (app.tab, app.section) = (*tab, *section);
                    app.links = "https://example.com/a".into();
                    app.part = true;
                    app.clip = clip;
                    ui.run();
                    let mut seen = 0;
                    for node in ui.root().children_recursive() {
                        let node = node.accesskit_node();
                        let (Some(rect), label) = (node.bounding_box(), node.label()) else {
                            continue;
                        };
                        assert!(
                            rect.x0 >= -0.5 && rect.x1 <= f64::from(size[0]) + 0.5,
                            "{label:?} is at {rect:?} in a window of {size:?}"
                        );
                        seen += 1;
                    }
                    assert!(seen > 8, "{seen}");
                }
            }
        }
    }

    #[test]
    fn the_sidebar_can_be_made_smaller() {
        let mut ui = harness(Settings::default(), Memory::default());
        let (smaller, bigger) = ("Make the sidebar smaller", "Make the sidebar bigger");
        let tab = |ui: &Harness<App>| ui.get_by_label("Audio").rect().width();
        let wide = tab(&ui);
        click(&mut ui, smaller);
        assert!(ui.state().settings.small_sidebar && tab(&ui) < 60.0);
        assert!(ui.query_by_label(smaller).is_none());
        // The tabs still work.
        click(&mut ui, "Audio");
        assert!(ui.state().tab == Tab::Audio);
        click(&mut ui, bigger);
        assert!(!ui.state().settings.small_sidebar && tab(&ui) == wide);
        // A small window has no room for the names, so there's nothing to choose.
        ui.set_size(MIN_SIZE.into());
        ui.run();
        assert!(ui.query_by_label(smaller).is_none() && ui.query_by_label(bigger).is_none());
    }

    #[test]
    fn a_big_screen_gets_columns() {
        let mut ui = harness(Settings::default(), Memory::default());
        let place = |ui: &Harness<App>, name: &str| ui.get_by_label(name).rect();
        assert!(place(&ui, "Quality").top() > place(&ui, "Links").top());
        ui.set_size(vec2(1920.0, 1000.0));
        ui.run();
        assert!(place(&ui, "Quality").left() > place(&ui, "Links").left() + 400.0);

        for index in 0..100 {
            let status = match index {
                98 => Status::Failed,
                _ => Status::Done,
            };
            add_job(&mut ui, &format!("https://example.com/{index}"), status);
        }
        ui.state_mut().tab = Tab::Downloads;
        ui.run();
        let title =
            |ui: &Harness<App>, index: usize| place(ui, &format!("https://example.com/{index}"));
        let [first, second, third, fourth] = [99, 98, 97, 96].map(|index| title(&ui, index));
        assert!(first.left() < second.left() && second.left() < third.left());
        assert!(first.top() == second.top() && second.top() == third.top());
        assert!(fourth.left() == first.left() && fourth.top() > first.bottom());
        // The failed one in the first row makes only that row higher, and only as much as needed.
        let fifth_row = title(&ui, 87).top() - title(&ui, 90).top();
        let first_row = fourth.top() - first.top();
        assert!((120.0..170.0).contains(&fifth_row), "{fifth_row}");
        assert!(
            (fifth_row..fifth_row + 60.0).contains(&first_row),
            "{first_row}"
        );
        assert!(
            ui.query_by_label("https://example.com/5").is_none(),
            "what's out of sight isn't drawn"
        );
        // Every button belongs to its own download.
        ui.state_mut().delete = |_| true;
        ui.get_by_label("Try again").click();
        ui.run();
        assert_eq!(statuses(&ui)[98], Status::Waiting);

        // Going back to a small window puts them below each other again.
        ui.set_size(vec2(600.0, 1000.0));
        ui.run();
        assert!(title(&ui, 98).top() > title(&ui, 99).bottom());
        ui.get_by_label("Settings").click();
        ui.run();
        assert!(ui.state().tab == Tab::Settings, "the symbols work as tabs");
    }

    #[test]
    fn tabs_open_and_links_are_queued() {
        let mut ui = harness(Settings::default(), Memory::default());

        ui.get_by_label("Download").click();
        ui.run();
        ui.get_by_label("Paste a link first.");

        ui.get_by_role(egui::Role::MultilineTextInput).focus();
        ui.run();
        for link in ["https://example.com/a", "https://example.com/b\r\n"] {
            ui.event(Event::Paste(link.into()));
            ui.run();
        }
        assert_eq!(
            ui.state().links,
            "https://example.com/a\nhttps://example.com/b\n"
        );

        // The button does the same, wherever the cursor is.
        ui.state_mut().links = "https://example.com/a".into();
        ui.state_mut().clipboard =
            || Some(" https://example.com/b\r\nhttps://example.com/c ".into());
        click(&mut ui, "Paste");
        assert_eq!(
            ui.state().links,
            "https://example.com/a\nhttps://example.com/b\nhttps://example.com/c\n"
        );
        ui.state_mut().clipboard = || None;
        click(&mut ui, "Paste");
        ui.get_by_label("There's no text to paste. Copy a link first.");

        ui.state_mut().links = "https://example.com/a\nnonsense".into();
        ui.get_by_label("Download").click();
        ui.run();
        assert!(
            ui.state().jobs.is_empty(),
            "nothing is queued if one link is wrong"
        );

        ui.get_by_label_contains("Audio").click();
        ui.run();
        ui.get_by_label("FLAC").click();
        ui.state_mut().links = "https://example.com/a".into();
        ui.run();
        assert_eq!(ui.state().settings.audio_format, "flac");
        ui.get_by_label("Download").click();
        ui.run();
        assert!(ui.state().tab == Tab::Downloads && ui.state().jobs[0].request.audio);
        ui.get_by_label_contains("Downloads (1)");

        ui.get_by_label("Cancel").click();
        ui.run();
        assert_eq!(ui.state().active_jobs(), 0);
        ui.get_by_label("Delete").click();
        ui.run();
        assert!(ui.state().jobs.is_empty());

        ui.get_by_label_contains("Settings").click();
        ui.run();
        for (section, name) in Section::ALL {
            // The last one: "Downloads" is also the name of a tab.
            ui.get_all_by_label(name).last().unwrap().click();
            ui.run();
            assert!(ui.state().section == *section, "{name} opens");
        }

        // The Advanced section is open, so this covers its rows about the tools too.
        *ui.state().tools.lock().unwrap() = Tools {
            setup: Some(0.4),
            ..Tools::default()
        };
        ui.run();
        ui.get_by_label("Getting things ready…");
        *ui.state().tools.lock().unwrap() = Tools {
            ytdlp: Tool::Missing,
            setup_problem: "yt-dlp: no internet".into(),
            fetched_size: 200_000_000,
            ..Tools::default()
        };
        ui.run();
        ui.get_by_label("yt-dlp: no internet");
        ui.get_by_label("Open folder");
        ui.get_by_label("Show me how to do it myself").click();
        ui.run();
        *ui.state().tools.lock().unwrap() = Tools::default();
        ui.run();

        ui.get_by_label("Reset settings").click();
        ui.run();
        ui.get_by_label("Keep my settings").click();
        ui.run();
        assert_eq!(ui.state().settings.audio_format, "flac");
        ui.get_by_label("Reset settings").click();
        ui.run();
        ui.get_all_by_label("Reset settings")
            .last()
            .unwrap()
            .click();
        ui.run();
        let settings = &ui.state().settings;
        assert_eq!(settings.audio_format, "mp3");
        assert_eq!(settings.subtitle_languages, [languages::of_windows()]);
    }
}
