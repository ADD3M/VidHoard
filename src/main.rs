// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod download;
mod languages;
mod look;
mod tools;

use std::{
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    thread,
};

use download::{Job, Settings, Status, hidden_command, is_lossless, parse_links};
use eframe::egui::{
    self, Align, Button, CentralPanel, Event, Frame, Id, Label, Layout, Margin, Modal, OpenUrl,
    Panel, RichText, ScrollArea, TextEdit, ThemePreference, Ui, UserAttentionType, ViewportBuilder,
    ViewportCommand, vec2,
};
use languages::t;
use look::{card, chips, dropdown, palette, primary_button, setting, strong, switch, toggles};

const APP_NAME: &str = "VidHoard";
const MIN_SIZE: [f32; 2] = [800.0, 520.0];
const INSTALL_COMMAND: &str = "winget install yt-dlp.yt-dlp";
const MUTAGEN_COMMAND: &str = "python -m pip install mutagen";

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
    (ThemePreference::System, "Same as Windows"),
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
    .filter(same)
}

fn main() -> eframe::Result {
    tools::add_to_path();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([980.0, 760.0])
            .with_min_inner_size(MIN_SIZE)
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            let saved = cc
                .storage
                .and_then(|storage| eframe::get_value(storage, eframe::APP_KEY));
            let settings = saved.unwrap_or_else(|| Settings {
                subtitle_languages: vec![languages::of_windows().into()],
                ..Settings::default()
            });
            let app = App::new(&cc.egui_ctx, settings);
            app.check_tools(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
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
    updating: bool,
    update_result: String,
    /// How much of the missing tools has been fetched, from 0 to 1.
    setup: Option<f32>,
    setup_problem: String,
    /// In bytes. 0 if the app didn't need to fetch any.
    fetched_size: u64,
}

impl Tools {
    fn find() -> Self {
        Self {
            ytdlp: version("yt-dlp", "--version", 0),
            ffmpeg: version("ffmpeg", "-version", 2),
            deno: version("deno", "--version", 1),
            mutagen: download::has_mutagen(),
            fetched_size: tools::size(&tools::folder()),
            ..Self::default()
        }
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

struct App {
    settings: Settings,
    tab: Tab,
    section: Section,
    links: String,
    link_problem: String,
    jobs: Vec<Job>,
    was_busy: bool,
    tools: Arc<Mutex<Tools>>,
    question: Option<Question>,
    close_confirmed: bool,
}

impl App {
    fn new(ctx: &egui::Context, settings: Settings) -> Self {
        look::install_fonts(ctx);
        let app = Self {
            settings,
            tab: Tab::Video,
            section: Section::General,
            links: String::new(),
            link_problem: String::new(),
            jobs: Vec::new(),
            was_busy: false,
            tools: Arc::default(),
            question: None,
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

    /// Finds the tools, and fetches any that are missing.
    fn check_tools(&self, ctx: &egui::Context) {
        let (tools, ctx) = (self.tools.clone(), ctx.clone());
        *tools.lock().unwrap() = Tools::default();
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
            *tools.lock().unwrap() = found;
            ctx.request_repaint();
        });
    }

    fn update_ytdlp(&self, ctx: &egui::Context) {
        let (tools, ctx) = (self.tools.clone(), ctx.clone());
        tools.lock().unwrap().updating = true;
        thread::spawn(move || {
            let result = match hidden_command("yt-dlp").arg("-U").output() {
                Ok(output) => {
                    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
                    text += &String::from_utf8_lossy(&output.stderr);
                    text.trim().to_owned()
                }
                Err(error) => format!(
                    "{} {error}",
                    t("Couldn't start yt-dlp. See Settings for how to get it.")
                ),
            };
            let version = version("yt-dlp", "--version", 0);
            let mut tools = tools.lock().unwrap();
            tools.ytdlp = version;
            tools.updating = false;
            tools.update_result = result;
            ctx.request_repaint();
        });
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
            // yt-dlp is being looked for, fetched or replaced.
            if matches!(tools.ytdlp, Tool::Checking) || tools.updating {
                return;
            }
            tools.mutagen
        };
        let with_status = |status| self.jobs.iter().filter(move |j| j.state().status == status);
        let mut running: Vec<&str> = with_status(Status::Running)
            .map(|j| j.url.as_str())
            .collect();
        for job in with_status(Status::Waiting) {
            if running.len() >= self.settings.at_once {
                break;
            }
            // Two downloads of one link would fight over the same temporary files.
            if !running.contains(&job.url.as_str()) {
                job.start(ctx, mutagen);
                running.push(&job.url);
            }
        }
    }

    fn add_links(&mut self, audio: bool) {
        match parse_links(&self.links) {
            Ok(links) if links.is_empty() => self.link_problem = t("Paste a link first.").into(),
            Ok(links) => {
                for link in links {
                    self.jobs.push(Job::new(&self.settings, audio, link));
                }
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
        Panel::left("tabs")
            .exact_size(216.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.sidebar).inner_margin(16))
            .show(ui, |ui| self.sidebar(ui));

        if let Tab::Video | Tab::Audio = self.tab {
            Panel::bottom("action")
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(p.card)
                        .inner_margin(Margin::symmetric(28, 14)),
                )
                .show(ui, |ui| self.action_bar(ui));
        }

        CentralPanel::default()
            .frame(Frame::new().fill(p.background))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt(self.tab as u8)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        Frame::new().inner_margin(28).show(ui, |ui| {
                            ui.set_max_width(ui.available_width().min(780.0));
                            self.setup_notice(ui);
                            match self.tab {
                                Tab::Video => self.video_page(ui),
                                Tab::Audio => self.audio_page(ui),
                                Tab::Downloads => self.downloads_page(ui),
                                Tab::Settings => self.settings_page(ui),
                            }
                        });
                    });
            });

        if let Some(question) = self.question {
            self.ask(ui, question);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.label(strong(APP_NAME).size(18.0));
        ui.add_space(14.0);
        let downloads = match self.active_jobs() {
            0 => t("Downloads").to_owned(),
            n => format!("{} ({n})", t("Downloads")),
        };
        for (tab, icon, label) in [
            (Tab::Video, look::VIDEO, t("Video")),
            (Tab::Audio, look::AUDIO, t("Audio")),
            (Tab::Downloads, look::DOWNLOAD, downloads.as_str()),
            (Tab::Settings, look::SETTINGS, t("Settings")),
        ] {
            let button = Button::selectable(self.tab == tab, (look::symbol(icon), label))
                .min_size(vec2(ui.available_width(), 40.0));
            // Left-aligned text; a plain `add` would centre it.
            let clicked = ui
                .with_layout(Layout::top_down_justified(Align::Min), |ui| ui.add(button))
                .inner
                .clicked();
            if clicked {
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
                ui.horizontal(|ui| {
                    if ui.button(t("Try again")).clicked() {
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

    fn links_card(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            let links_id = Id::unique("links");
            let title = ui
                .horizontal(|ui| {
                    let label = ui.label(strong(t("Links")));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("Paste")).clicked() {
                            ui.memory_mut(|m| m.request_focus(links_id));
                            ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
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
            if !self.link_problem.is_empty() {
                ui.colored_label(palette(ui).bad, &self.link_problem);
            }
        });
    }

    fn action_bar(&mut self, ui: &mut Ui) {
        let audio = self.tab == Tab::Audio;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, t("Download")).clicked() {
                    self.add_links(audio);
                }
                if ui.button(t("Change…")).clicked() {
                    self.choose_folder(audio);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(t("Save to")).weak());
                    let folder = self.settings.folder_for(audio).to_string_lossy();
                    ui.add(Label::new(folder).truncate());
                });
            });
        });
    }

    fn choose_folder(&mut self, audio: bool) {
        let dialog = rfd::FileDialog::new()
            .set_title(t("Choose where to save downloads"))
            .set_directory(self.settings.folder_for(audio));
        if let Some(folder) = dialog.pick_folder() {
            if audio && self.settings.separate_audio_folder {
                self.settings.audio_folder = folder;
            } else {
                self.settings.folder = folder;
            }
        }
    }

    fn video_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Download video"),
            t("Paste a link, choose how you want it, and press Download."),
        );
        self.links_card(ui);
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
                setting(ui, t("Subtitle languages"), &chosen, |ui| {
                    if ui.button(t("Change…")).clicked() {
                        self.tab = Tab::Settings;
                        self.section = Section::Languages;
                    }
                });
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
        self.links_card(ui);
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
            if unavailable {
                setting(
                    ui,
                    t("Add cover art"),
                    t(
                        "Your yt-dlp needs a free add-on to do this for anything but MP3. Open Terminal, paste this command and press Enter, then reopen this app. Until then, files are saved without a picture.",
                    ),
                    |ui| copy_button(ui, MUTAGEN_COMMAND),
                );
                ui.code(MUTAGEN_COMMAND);
            } else {
                switch(
                    ui,
                    t("Add cover art"),
                    t("Uses the video's thumbnail as the album picture."),
                    &mut s.cover_art,
                );
            }
        });
    }

    fn downloads_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Downloads"),
            t("Everything you've added since opening the app."),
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
        ui.horizontal(|ui| {
            if ui.button(t("Open folder")).clicked() {
                open(&self.settings.folder);
            }
            if ui.button(t("Clear finished")).clicked() {
                self.jobs
                    .retain(|job| !matches!(job.state().status, Status::Done | Status::Cancelled));
            }
        });
        ui.add_space(4.0);

        let mut remove = None;
        // Newest first.
        for (index, job) in self.jobs.iter_mut().enumerate().rev() {
            let action = ui.push_id((index, &job.url), |ui| card(ui, |ui| job_row(ui, job)));
            match action.inner {
                Some(Action::Cancel) => job.cancel(),
                Some(Action::Retry) => job.retry(),
                Some(Action::Remove) => remove = Some(index),
                None => {}
            }
        }
        if let Some(index) = remove {
            self.jobs.remove(index);
        }
    }

    fn settings_page(&mut self, ui: &mut Ui) {
        page_title(
            ui,
            t("Settings"),
            t("Changes are saved automatically and apply to new downloads."),
        );
        ui.horizontal_wrapped(|ui| {
            for (section, name) in translated(Section::ALL) {
                ui.selectable_value(&mut self.section, section, name);
            }
        });
        ui.add_space(8.0);
        match self.section {
            Section::General => self.general_settings(ui),
            Section::Downloads => self.download_settings(ui),
            Section::Languages => self.language_settings(ui),
            Section::Appearance => self.appearance_settings(ui),
            Section::Advanced => self.advanced_settings(ui),
        }
    }

    fn general_settings(&mut self, ui: &mut Ui) {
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
                let example = download::custom_name(&s.custom_file_name, true) + ".mp4";
                hint(ui, &t("Example: {name}").replace("{name}", &example));
            }
            ui.separator();
            switch(
                ui,
                t("Save details inside the file"),
                t("Adds the title, channel, date and chapters, so players can show them."),
                &mut s.save_details,
            );
        });
        card(ui, |ui| {
            switch(
                ui,
                t("Tell me when everything is done"),
                t("Flashes the app's button on the taskbar when the last download finishes."),
                &mut s.flash_when_done,
            );
        });
    }

    fn folder_setting(&mut self, ui: &mut Ui, title: &str, audio: bool) {
        let folder = self
            .settings
            .folder_for(audio)
            .to_string_lossy()
            .into_owned();
        setting(ui, title, &folder, |ui| {
            if ui.button(t("Change…")).clicked() {
                self.choose_folder(audio);
            }
        });
    }

    fn download_settings(&mut self, ui: &mut Ui) {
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
        let s = &mut self.settings;
        let changed = card(ui, |ui| {
            // Each language is shown in its own words, so anyone can find theirs.
            let mut choices = vec![("", t("Same as Windows"))];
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
        if changed {
            self.apply_look(ui.ctx());
        }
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
        section(ui, t("Tools this app uses"));
        card(ui, |ui| self.tools_card(ui));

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
            setting(
                ui,
                t("Start over"),
                t("Puts every setting back to how it was when you first opened the app."),
                |ui| {
                    if ui.button(t("Reset settings")).clicked() {
                        self.question = Some(Question::Reset);
                    }
                },
            );
        });
        ui.horizontal(|ui| {
            ui.weak(concat!("VidHoard ", env!("CARGO_PKG_VERSION")));
            // Set `repository` in Cargo.toml to show this.
            let page = env!("CARGO_PKG_REPOSITORY");
            if !page.is_empty() && ui.link(t("Get the newest version")).clicked() {
                ui.ctx()
                    .open_url(OpenUrl::new_tab(format!("{page}/releases/latest")));
            }
        });
    }

    fn tools_card(&self, ui: &mut Ui) {
        let tools = self.tools.lock().unwrap().clone();
        let describe = |tool: &Tool, purpose: &str| match tool {
            Tool::Checking => t("Checking…").to_owned(),
            Tool::Missing => format!("{} {purpose}", t("Not installed.")),
            Tool::Found(version) => {
                let version = t("Version {version}.").replace("{version}", version);
                format!("{version} {purpose}")
            }
        };
        let purpose = t("Does the downloading. If a site stops working, update it.");
        setting(ui, "yt-dlp", &describe(&tools.ytdlp, purpose), |ui| {
            if tools.updating {
                ui.spinner();
            } else if matches!(tools.ytdlp, Tool::Found(_)) && ui.button(t("Update")).clicked() {
                self.update_ytdlp(ui.ctx());
            }
        });
        if !tools.update_result.is_empty() {
            hint(ui, &tools.update_result);
        }
        ui.separator();
        let purpose = t("Joins and converts files.");
        setting(ui, "FFmpeg", &describe(&tools.ffmpeg, purpose), |_| {});
        ui.separator();
        let purpose = t("Some sites, such as YouTube, need it.");
        setting(ui, "Deno", &describe(&tools.deno, purpose), |_| {});

        if tools.fetched_size > 0 {
            ui.separator();
            let text = t("Holds the tools the app fetched for itself. It takes up {size}.")
                .replace("{size}", &download::size(tools.fetched_size as f64));
            setting(ui, t("Tools folder"), &text, |ui| {
                if ui.button(t("Open folder")).clicked() {
                    open(&tools::folder());
                }
            });
        }

        if !tools.missing().is_empty() {
            ui.separator();
            ui.label(strong(t("How to install what's missing")));
            ui.label(t(
                "1. Open the Start menu, type “Terminal” and press Enter.",
            ));
            ui.horizontal_wrapped(|ui| {
                ui.label(t("2. Paste this and press Enter:"));
                ui.code(INSTALL_COMMAND);
                copy_button(ui, INSTALL_COMMAND);
            });
            ui.label(t("3. When it finishes, close this app and open it again."));
            if ui.link(t("Other ways to install")).clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(
                    "https://github.com/yt-dlp/yt-dlp/wiki/Installation",
                ));
            }
        }
    }

    fn ask(&mut self, ui: &mut Ui, question: Question) {
        let (title, text, no, yes) = match question {
            Question::Close => (
                t("Downloads are still running"),
                t(
                    "Closing the app stops them. Adding the same link later continues where it left off.",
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
        };
        let mut agreed = false;
        let modal = Modal::new(Id::unique("question"))
            .frame(Frame::popup(ui.style()).inner_margin(20).corner_radius(12))
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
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
        match question {
            Question::Close if agreed => {
                self.close_confirmed = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            Question::Reset if agreed => {
                self.settings = Settings::default();
                self.apply_look(ui.ctx());
            }
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.start_waiting_jobs(ctx);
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
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }

    fn on_exit(&mut self) {
        tools::stop();
        for job in &self.jobs {
            job.cancel();
        }
    }
}

enum Action {
    Cancel,
    Retry,
    Remove,
}

fn job_row(ui: &mut Ui, job: &Job) -> Option<Action> {
    let state = job.state();
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(look::symbol(if job.audio {
            look::AUDIO
        } else {
            look::VIDEO
        }));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            match state.status {
                Status::Waiting | Status::Running => {
                    if ui.button(t("Cancel")).clicked() {
                        action = Some(Action::Cancel);
                    }
                }
                Status::Done => {
                    if ui.button(t("Remove")).clicked() {
                        action = Some(Action::Remove);
                    }
                    if let Some(file) = state.files.last() {
                        if ui.button(t("Show in folder")).clicked() {
                            show_in_folder(file);
                        }
                        if state.files.len() == 1 && ui.button(t("Play")).clicked() {
                            open(file);
                        }
                    }
                }
                Status::Failed | Status::Cancelled => {
                    if ui.button(t("Remove")).clicked() {
                        action = Some(Action::Remove);
                    }
                    if ui.button(t("Try again")).clicked() {
                        action = Some(Action::Retry);
                    }
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = if state.title.is_empty() {
                    &job.url
                } else {
                    &state.title
                };
                ui.add(Label::new(strong(title)).truncate());
            });
        });
    });

    let p = palette(ui);
    let (text, colour) = match state.status {
        Status::Waiting => (t("Waiting for its turn"), p.weak),
        Status::Done => (state.activity.as_str(), p.accent),
        Status::Failed => (state.activity.as_str(), p.bad),
        Status::Running | Status::Cancelled => (state.activity.as_str(), p.weak),
    };
    let text = match state.position.as_str() {
        "" => text.to_owned(),
        position => format!("{position}  ·  {text}"),
    };
    ui.colored_label(colour, text);
    if state.status == Status::Running {
        look::progress(ui, state.fraction);
    }
    if state.status == Status::Failed && !state.errors.is_empty() {
        ui.collapsing(t("Technical details"), |ui| {
            ui.label(RichText::new(state.errors.join("\n")).small().weak());
        });
    }
    action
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

fn copy_button(ui: &mut Ui, command: &str) {
    if ui.button(t("Copy")).clicked() {
        ui.ctx().copy_text(command.into());
    }
}

/// Opens a folder, or a file in its usual app.
fn open(path: &Path) {
    let _ = Command::new("explorer").arg(path).spawn();
}

fn show_in_folder(file: &Path) {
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
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn tabs_open_and_links_are_queued() {
        // With no downloads allowed at once, nothing really starts.
        let settings = Settings {
            at_once: 0,
            language: "en".into(),
            ..Settings::default()
        };
        let mut ui = Harness::builder()
            .with_size([980.0, 760.0])
            .build_eframe(|cc| App::new(&cc.egui_ctx, settings));
        ui.run();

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
        assert!(ui.state().tab == Tab::Downloads && ui.state().jobs[0].audio);
        ui.get_by_label_contains("Downloads (1)");

        ui.get_by_label("Cancel").click();
        ui.run();
        assert_eq!(ui.state().active_jobs(), 0);
        ui.get_by_label("Remove").click();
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
        assert_eq!(ui.state().settings.audio_format, "mp3");
    }
}
