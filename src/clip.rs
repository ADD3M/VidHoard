//! Looks at a video before it's downloaded, for choosing which part to save: its length,
//! pictures from it, and playing the chosen part. FFmpeg does the decoding. It draws nothing.

use std::{
    io::Read,
    num::NonZero,
    process::{Child, Stdio},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate, Source};
use serde::Deserialize;

use crate::{
    download::{Settings, explain, extra_options, hidden_command, parse_time},
    languages::t,
    log,
};

/// Every picture is made this size, with black edges if the video has another shape.
pub const PICTURE: [usize; 2] = [1280, 720];
/// How many pictures are shown along the bar, and their size.
pub const STRIP: usize = 8;
const STRIP_PICTURE: [usize; 2] = [240, 135];
/// The preview is as smooth as the video, up to this.
const MOST_PICTURES_PER_SECOND: f64 = 60.0;
/// How long the part has to stay the same before it's made ready to play.
const SETTLED: Duration = Duration::from_millis(300);
const CHANNELS: ChannelCount = NonZero::new(2).unwrap();
const SAMPLE_RATE: SampleRate = NonZero::new(44_100).unwrap();

/// What yt-dlp says about a video or one of its formats.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Info {
    duration: Option<f64>,
    is_live: Option<bool>,
    fps: Option<f64>,
    url: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
    http_headers: Option<serde_json::Map<String, serde_json::Value>>,
    requested_formats: Option<Vec<Info>>,
}

#[derive(Clone, PartialEq, Debug)]
struct Stream {
    url: String,
    headers: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Video {
    /// In seconds.
    pub duration: f64,
    pictures_per_second: f64,
    picture: Option<Stream>,
    /// A smaller version, which is quicker to take single pictures from.
    small: Option<Stream>,
    sound: Option<Stream>,
}

#[derive(Clone, Default)]
pub enum Lookup {
    #[default]
    Looking,
    Failed(String),
    Found(Video),
}

#[derive(Default)]
struct Shared {
    lookup: Lookup,
    /// Pictures along the bar that haven't been handed over for drawing yet.
    strip: Vec<(usize, ColorImage)>,
    /// How many of them were taken or couldn't be.
    tried: usize,
    still: Option<ColorImage>,
    /// The moment to show a picture of. Only the newest wish counts.
    wanted: Option<Wish>,
    closed: bool,
}

#[derive(Clone, Copy)]
struct Wish {
    time: f64,
    /// The small version is shown first, and then the good one.
    then_sharp: bool,
}

/// A video that is being looked at.
pub struct Clip {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    pub strip: [Option<TextureHandle>; STRIP],
    pub picture: Option<TextureHandle>,
    /// The first picture was asked for.
    pub begun: bool,
    /// Playing, or ready to.
    player: Option<Player>,
    /// The part the player is for, and since when it's been that one.
    part: (f64, f64),
    part_since: Instant,
    /// The picture is of the start of the part, so the player's first one is a sharper version.
    at_start: bool,
}

impl Clip {
    pub fn open(link: &str, settings: &Settings, ctx: &Context) -> Self {
        let clip = Self::new(Lookup::Looking);
        let (shared, settings) = (clip.shared.clone(), settings.clone());
        let (link, ctx) = (link.to_owned(), ctx.clone());
        thread::spawn(move || {
            let lookup = match look_up(&link, &settings) {
                Ok(video) => Lookup::Found(video),
                Err(problem) => {
                    log::write(&format!("No preview from {}: {problem}", log::site(&link)));
                    Lookup::Failed(problem)
                }
            };
            lock(&shared).lookup = lookup.clone();
            ctx.request_repaint();
            if let Lookup::Found(video) = lookup {
                take_pictures(&video, &shared, &ctx);
            }
        });
        clip
    }

    fn new(lookup: Lookup) -> Self {
        let shared = Shared {
            lookup,
            ..Shared::default()
        };
        Self {
            shared: Arc::new((Mutex::new(shared), Condvar::new())),
            strip: Default::default(),
            picture: None,
            begun: false,
            player: None,
            part: (0.0, 0.0),
            part_since: Instant::now(),
            at_start: false,
        }
    }

    /// A video that was found, without asking any site.
    #[cfg(test)]
    pub fn example(duration: f64) -> Self {
        Self::new(Lookup::Found(Video {
            duration,
            pictures_per_second: MOST_PICTURES_PER_SECOND,
            picture: None,
            small: None,
            sound: None,
        }))
    }

    #[cfg(test)]
    pub fn failed(problem: &str) -> Self {
        Self::new(Lookup::Failed(problem.into()))
    }

    pub fn lookup(&self) -> Lookup {
        lock(&self.shared).lookup.clone()
    }

    /// The video's length, once it's known.
    pub fn duration(&self) -> Option<f64> {
        match &lock(&self.shared).lookup {
            Lookup::Found(video) => Some(video.duration),
            _ => None,
        }
    }

    pub fn has_pictures(&self) -> bool {
        matches!(&lock(&self.shared).lookup, Lookup::Found(video) if video.picture.is_some())
    }

    /// How many pictures along the bar have arrived or never will. The others are on their way.
    pub fn tried(&self) -> usize {
        let shared = lock(&self.shared);
        match &shared.lookup {
            Lookup::Found(video) if video.picture.is_some() => shared.tried,
            _ => STRIP,
        }
    }

    /// Asks for a picture of the start or the end of the part. It appears a little later.
    pub fn show(&mut self, time: f64, is_end: bool) {
        self.at_start = !is_end;
        lock(&self.shared).wanted = Some(Wish {
            time,
            then_sharp: is_end,
        });
        self.shared.1.notify_all();
    }

    /// Loads the beginning of the part, so it plays at once when asked. Called on every frame.
    pub fn prepare(&mut self, from: f64, to: f64, ctx: &Context) {
        if self.playing().is_some() {
            return;
        }
        if self.part != (from, to) {
            self.player = None;
            self.part = (from, to);
            self.part_since = Instant::now();
        }
        if self.player.is_none() {
            // Someone may still be dragging.
            match SETTLED.checked_sub(self.part_since.elapsed()) {
                Some(rest) if !rest.is_zero() => ctx.request_repaint_after(rest),
                _ => self.load(ctx),
            }
        }
    }

    fn load(&mut self, ctx: &Context) {
        if let Lookup::Found(video) = self.lookup() {
            self.player = Some(Player::load(&video, self.part.0, self.part.1, ctx));
        }
    }

    pub fn play(&mut self, from: f64, to: f64, ctx: &Context) {
        if self.part != (from, to) || self.playing().is_some() {
            // The older one has to stop first, or both would be heard.
            self.player = None;
            self.part = (from, to);
        }
        if self.player.is_none() {
            self.load(ctx);
        }
        if let Some(player) = &mut self.player {
            player.play();
        }
        self.at_start = false;
    }

    /// Stops playing, and what was made ready to play.
    pub fn stop(&mut self) {
        self.player = None;
    }

    /// The moment being played, if any.
    pub fn playing(&self) -> Option<f64> {
        let player = self.player.as_ref().filter(|player| player.started)?;
        Some(player.from + player.clock())
    }

    /// Whether it should be playing, but is waiting for the site.
    pub fn is_loading(&self) -> bool {
        let player = self.player.as_ref().filter(|player| player.started);
        // Shorter waits are normal, and would only make the sign for it flicker.
        player.is_some_and(|player| player.moved.1.elapsed() > Duration::from_millis(250))
    }

    /// Takes over new pictures. Called before drawing.
    pub fn update(&mut self, ctx: &Context) {
        let (strip, still) = {
            let mut shared = lock(&self.shared);
            (std::mem::take(&mut shared.strip), shared.still.take())
        };
        for (index, image) in strip {
            let name = format!("strip {index}");
            self.strip[index] = Some(ctx.load_texture(name, image, TextureOptions::LINEAR));
        }
        let mut newest = still;
        if let Some(player) = self.player.as_mut().filter(|player| !player.started) {
            if self.at_start {
                let had_one = player.held.is_some();
                player.hold_next();
                if had_one {
                    // Whatever else arrives now is no better.
                    newest = None;
                } else if let Some(picture) = &player.held {
                    newest = Some(picture.clone());
                }
            }
        } else if let Some(player) = &mut self.player {
            // A single picture that arrives late would only flash up.
            let waiting = newest.filter(|_| player.shown == 0);
            newest = player.next_picture().or(waiting);
            if player.is_over() {
                self.player = None;
            }
            ctx.request_repaint();
        }
        if let Some(image) = newest {
            match &mut self.picture {
                Some(picture) => picture.set(image, TextureOptions::LINEAR),
                None => {
                    self.picture = Some(ctx.load_texture("picture", image, TextureOptions::LINEAR));
                }
            }
        }
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        lock(&self.shared).closed = true;
        self.shared.1.notify_all();
    }
}

fn lock(shared: &(Mutex<Shared>, Condvar)) -> MutexGuard<'_, Shared> {
    shared.0.lock().unwrap()
}

fn look_up(link: &str, settings: &Settings) -> Result<Video, String> {
    let mut arguments: Vec<String> = [
        "--ignore-config",
        "--encoding",
        "utf-8",
        "--color",
        "never",
        "--no-warnings",
        "--no-playlist",
        "--playlist-items",
        "1",
        // Good enough to look at, without waiting for more. H.264 is the easiest to decode.
        // After the comma is the smaller version, which is printed on a second line.
        "-f",
        "(bv*+ba/b),(bv*[height<=360]/bv*/b)",
        "-S",
        "res:720,fps,+hdr,vcodec:h264",
        "--print",
        "%(.{duration,is_live,fps,url,vcodec,acodec,http_headers,requested_formats})j",
    ]
    .map(String::from)
    .to_vec();
    if !settings.browser.is_empty() {
        arguments.extend(["--cookies-from-browser".into(), settings.browser.clone()]);
    }
    arguments.extend(extra_options(&settings.extra_options));
    arguments.extend(["--".into(), link.into()]);
    let output = hidden_command("yt-dlp")
        .args(arguments)
        .output()
        .map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines().filter(|line| line.starts_with('{'));
    let Some(line) = lines.next() else {
        let errors = String::from_utf8_lossy(&output.stderr);
        let error = errors.lines().rfind(|line| line.starts_with("ERROR:"));
        return Err(match error {
            Some(error) => explain(error),
            None => t("Nothing was found to download at this link.").into(),
        });
    };
    let mut video = read_info(line)?;
    let small = lines.next().and_then(|line| read_info(line).ok()?.picture);
    // Some sites have only one version.
    video.small = small.filter(|small| Some(small) != video.picture.as_ref());
    if video.duration <= 0.0 {
        // Links straight to a file don't come with a length.
        let stream = video.picture.as_ref().or(video.sound.as_ref());
        video.duration = stream.and_then(measure).ok_or_else(String::new)?;
    }
    Ok(video)
}

/// Reads what yt-dlp printed. An empty error means there is nothing more to explain.
fn read_info(line: &str) -> Result<Video, String> {
    let info: Info = serde_json::from_str(line).map_err(|error| error.to_string())?;
    if info.is_live == Some(true) {
        return Err(String::new());
    }
    let duration = info.duration.unwrap_or(0.0);
    let formats = match info.requested_formats {
        Some(formats) if !formats.is_empty() => formats,
        _ => vec![info],
    };
    let speeds = formats.iter().filter_map(|format| format.fps);
    let pictures_per_second = speeds.fold(0.0, f64::max).min(MOST_PICTURES_PER_SECOND);
    let stream = |codec: fn(&Info) -> &Option<String>| {
        formats
            .iter()
            .filter(|format| codec(format).as_deref() != Some("none"))
            .find_map(to_stream)
    };
    let (picture, sound) = (stream(|f| &f.vcodec), stream(|f| &f.acodec));
    if picture.is_none() && sound.is_none() {
        return Err(String::new());
    }
    Ok(Video {
        duration,
        // Some sites don't say.
        pictures_per_second: if pictures_per_second >= 1.0 {
            pictures_per_second
        } else {
            MOST_PICTURES_PER_SECOND
        },
        picture,
        small: None,
        sound,
    })
}

fn to_stream(format: &Info) -> Option<Stream> {
    let url = format.url.clone()?;
    // FFmpeg can open files on this PC too, which no website should be able to ask for.
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let headers = format.http_headers.iter().flatten();
    let headers = headers
        .filter_map(|(name, value)| Some(format!("{name}: {}\r\n", value.as_str()?)))
        .collect();
    Some(Stream { url, headers })
}

/// FFmpeg, ready to read `length` seconds of a stream from `from`.
fn ffmpeg(stream: &Stream, from: f64, length: Option<f64>) -> std::process::Command {
    let mut command = hidden_command("ffmpeg");
    command.args(["-hide_banner", "-nostdin", "-loglevel", "error"]);
    if stream.url.starts_with("http") {
        // Gives up after 15 seconds of silence. Written in millionths of a second.
        command.args(["-rw_timeout", "15000000"]);
        // A part that's ready to play may wait so long that the site hangs up.
        command.args(["-reconnect", "1", "-reconnect_delay_max", "5"]);
        if !stream.headers.is_empty() {
            command.args(["-headers", &stream.headers]);
        }
    }
    command.args(["-ss", &format!("{from:.3}")]);
    if let Some(length) = length {
        command.args(["-t", &format!("{length:.3}")]);
    }
    command.args(["-i", &stream.url]).stderr(Stdio::null());
    command
}

/// The filter that makes every picture the same size, whatever the shape of the video.
fn fit([w, h]: [usize; 2]) -> String {
    format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"
    )
}

fn to_image(pixels: &[u8]) -> ColorImage {
    ColorImage::from_rgb(PICTURE, pixels)
}

/// The length FFmpeg reports, such as `Duration: 00:00:40.00, start: …`.
fn measure(stream: &Stream) -> Option<f64> {
    let output = hidden_command("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-rw_timeout", "15000000"])
        .args(["-headers", &stream.headers, "-i", &stream.url])
        .output()
        .ok()?;
    read_length(&String::from_utf8_lossy(&output.stderr))
}

fn read_length(text: &str) -> Option<f64> {
    let (_, rest) = text.split_once("Duration: ")?;
    parse_time(rest.split(',').next()?).filter(|length| *length > 0.0)
}

fn picture_at(stream: &Stream, time: f64, size: [usize; 2]) -> Option<ColorImage> {
    let output = ffmpeg(stream, time, None)
        .args(["-an", "-frames:v", "1", "-vf", &fit(size)])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .ok()?;
    (output.stdout.len() == size[0] * size[1] * 3)
        .then(|| ColorImage::from_rgb(size, &output.stdout))
}

/// Fills the bar with pictures, one at a time. Moments the user asks for go first.
fn take_pictures(video: &Video, shared: &(Mutex<Shared>, Condvar), ctx: &Context) {
    let Some(good) = &video.picture else {
        return;
    };
    let take = |time: f64, size, sharp: bool| {
        // There's nothing to see at the very end.
        let time = time.min(video.duration - 0.5).max(0.0);
        let small = video.small.as_ref().filter(|_| !sharp);
        small
            .and_then(|stream| picture_at(stream, time, size))
            .or_else(|| picture_at(good, time, size))
    };
    let (mut next, mut failed, mut worked) = (0, 0, false);
    // The picture to take again from the good version, if nothing else is asked for.
    let mut again = None;
    loop {
        let wanted = {
            let mut state = lock(shared);
            while !state.closed && state.wanted.is_none() && again.is_none() && next == STRIP {
                state = shared.1.wait(state).unwrap();
            }
            if state.closed {
                return;
            }
            state.wanted.take()
        };
        let sharp = wanted.is_none() && again.is_some();
        let asked = match (wanted, again.take()) {
            (Some(wish), _) => {
                again = (wish.then_sharp && video.small.is_some()).then_some(wish.time);
                Some(wish.time)
            }
            (None, time) => time,
        };
        let image = match asked {
            Some(time) => take(time, PICTURE, sharp),
            None => {
                let time = video.duration * (next as f64 + 0.5) / STRIP as f64;
                take(time, STRIP_PICTURE, false)
            }
        };
        if image.is_none() {
            failed += 1;
        }
        let mut state = lock(shared);
        if let Some(image) = image {
            worked = true;
            match asked {
                // Someone may have moved on while the sharp one was taken.
                Some(_) if sharp && state.wanted.is_some() => {}
                Some(_) => state.still = Some(image),
                None => state.strip.push((next, image)),
            }
        } else if !worked && failed == 3 {
            // The site won't let FFmpeg look. The bar works without pictures too.
            if let Lookup::Found(video) = &mut state.lookup {
                video.picture = None;
            }
            ctx.request_repaint();
            return;
        }
        if asked.is_none() {
            next += 1;
            state.tried = next;
        }
        drop(state);
        ctx.request_repaint();
    }
}

/// Plays a part of a video. The sound sets the pace and the pictures follow it.
struct Player {
    from: f64,
    length: f64,
    programs: Vec<Child>,
    pictures: Option<Receiver<ColorImage>>,
    /// The next picture, waiting for its moment.
    held: Option<ColorImage>,
    shown: u32,
    pictures_per_second: f64,
    /// Until this is true, it only loads.
    started: bool,
    /// The moment reached, and when that was.
    moved: (f64, Instant),
    /// The sound that has been loaded, until it starts playing.
    loaded_sound: Option<Receiver<Vec<f32>>>,
    sound: Option<Sound>,
    /// When there's no sound, or no more of it: the moment reached then, and when that was.
    silent_since: Option<(f64, Instant)>,
    /// Lets the sound begin, once there's a picture to go with it.
    ready: Arc<AtomicBool>,
}

struct Sound {
    _device: MixerDeviceSink,
    /// How many samples have been heard.
    played: Arc<AtomicU64>,
    ended: Arc<AtomicBool>,
}

impl Player {
    fn load(video: &Video, from: f64, to: f64, ctx: &Context) -> Self {
        let length = to - from;
        let mut programs = Vec::new();

        let pictures = video.picture.as_ref().and_then(|stream| {
            let mut child = ffmpeg(stream, from, Some(length))
                .args([
                    "-an",
                    "-vf",
                    &format!("fps={},{}", video.pictures_per_second, fit(PICTURE)),
                ])
                .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .stdout(Stdio::piped())
                .spawn()
                .ok()?;
            let output = child.stdout.take()?;
            programs.push(child);
            // Each takes almost 4 MB, so FFmpeg waits instead of filling the memory.
            let (sender, receiver) = sync_channel(24);
            let ctx = ctx.clone();
            thread::spawn(move || {
                in_pieces(
                    output,
                    PICTURE[0] * PICTURE[1] * 3,
                    &sender,
                    to_image,
                    || {
                        ctx.request_repaint();
                    },
                );
            });
            Some(receiver)
        });

        let loaded_sound = video.sound.as_ref().and_then(|stream| {
            let mut child = ffmpeg(stream, from, Some(length))
                .args(["-vn", "-f", "f32le", "-ac", "2", "-ar", "44100", "-"])
                .stdout(Stdio::piped())
                .spawn()
                .ok()?;
            let output = child.stdout.take()?;
            programs.push(child);
            let (sender, receiver) = sync_channel(64);
            thread::spawn(move || in_pieces(output, 8192, &sender, to_samples, || {}));
            Some(receiver)
        });

        Self {
            from,
            length,
            programs,
            pictures,
            held: None,
            shown: 0,
            pictures_per_second: video.pictures_per_second,
            started: false,
            moved: (0.0, Instant::now()),
            loaded_sound,
            sound: None,
            silent_since: None,
            ready: Arc::default(),
        }
    }

    fn play(&mut self) {
        self.started = true;
        self.moved.1 = Instant::now();
        // Only now, so other programs and headphones aren't disturbed by a part nobody plays.
        self.sound = self.loaded_sound.take().and_then(|receiver| {
            let mut device = DeviceSinkBuilder::open_default_sink().ok()?;
            device.log_on_drop(false);
            let samples = Samples::new(receiver, self.ready.clone());
            let sound = Sound {
                played: samples.played.clone(),
                ended: samples.ended.clone(),
                _device: device,
            };
            sound._device.mixer().add(samples);
            Some(sound)
        });
    }

    /// How many seconds have been played.
    fn clock(&self) -> f64 {
        let clock = match (&self.silent_since, &self.sound) {
            (Some((reached, since)), _) => reached + since.elapsed().as_secs_f64(),
            (None, Some(sound)) => sound.seconds(),
            (None, None) => 0.0,
        };
        clock.min(self.length)
    }

    /// The picture to show now, if it's a new one.
    fn next_picture(&mut self) -> Option<ColorImage> {
        self.hold_next();
        if self.held.is_some() || self.pictures.is_none() {
            self.ready.store(true, Ordering::Relaxed);
            let silent = match &self.sound {
                Some(sound) => sound.ended.load(Ordering::Relaxed),
                None => true,
            };
            if silent && self.silent_since.is_none() {
                let reached = self.sound.as_ref().map_or(0.0, Sound::seconds);
                self.silent_since = Some((reached, Instant::now()));
            }
        }
        let clock = self.clock();
        if clock != self.moved.0 {
            self.moved = (clock, Instant::now());
        }
        let mut newest = None;
        while self.held.is_some() && self.next_moment() <= clock {
            newest = self.held.take();
            self.shown += 1;
            self.hold_next();
        }
        // On a slow connection everything waits, so the sound doesn't run ahead of the pictures.
        if self.held.is_none() && self.pictures.is_some() && clock > self.next_moment() + 0.2 {
            self.ready.store(false, Ordering::Relaxed);
            if self.silent_since.is_some() {
                self.silent_since = Some((self.next_moment() + 0.2, Instant::now()));
            }
        }
        newest
    }

    /// When the next picture is due, in seconds.
    fn next_moment(&self) -> f64 {
        f64::from(self.shown) / self.pictures_per_second
    }

    fn hold_next(&mut self) {
        if self.held.is_none()
            && let Some(pictures) = &self.pictures
        {
            match pictures.try_recv() {
                Ok(picture) => self.held = Some(picture),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.pictures = None,
            }
        }
    }

    fn is_over(&self) -> bool {
        let sound_over = match &self.sound {
            Some(sound) => sound.ended.load(Ordering::Relaxed),
            None => true,
        };
        let pictures_over = self.pictures.is_none() && self.held.is_none();
        self.clock() >= self.length || (pictures_over && sound_over)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        for program in &mut self.programs {
            let _ = program.kill();
            let _ = program.wait();
        }
    }
}

impl Sound {
    fn seconds(&self) -> f64 {
        let samples = self.played.load(Ordering::Relaxed) as f64;
        samples / f64::from(CHANNELS.get()) / f64::from(SAMPLE_RATE.get())
    }
}

/// Sends on what a program prints in pieces of the same size, until either side stops.
fn in_pieces<T>(
    mut output: impl Read,
    size: usize,
    sender: &SyncSender<T>,
    convert: fn(&[u8]) -> T,
    first_arrived: impl FnOnce(),
) {
    let mut first_arrived = Some(first_arrived);
    let mut piece = vec![0; size];
    while output.read_exact(&mut piece).is_ok() {
        if sender.send(convert(&piece)).is_err() {
            return;
        }
        if let Some(tell) = first_arrived.take() {
            tell();
        }
    }
}

fn to_samples(bytes: &[u8]) -> Vec<f32> {
    let sample = |bytes: &[u8]| f32::from_le_bytes(bytes.try_into().expect("four bytes"));
    bytes.chunks_exact(4).map(sample).collect()
}

/// The sound as it arrives from FFmpeg. If that takes a while, there's silence in between, which
/// doesn't count as played, so the pictures wait too.
struct Samples {
    receiver: Receiver<Vec<f32>>,
    piece: std::vec::IntoIter<f32>,
    /// Silence comes in pairs, or left and right would swap places.
    silence_left: u8,
    ready: Arc<AtomicBool>,
    played: Arc<AtomicU64>,
    ended: Arc<AtomicBool>,
}

impl Samples {
    fn new(receiver: Receiver<Vec<f32>>, ready: Arc<AtomicBool>) -> Self {
        Self {
            receiver,
            piece: Vec::new().into_iter(),
            silence_left: 0,
            ready,
            played: Arc::default(),
            ended: Arc::default(),
        }
    }
}

impl Iterator for Samples {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.silence_left > 0 {
            self.silence_left -= 1;
            return Some(0.0);
        }
        if let Some(sample) = self.piece.next() {
            self.played.fetch_add(1, Ordering::Relaxed);
            return Some(sample);
        }
        if self.ready.load(Ordering::Relaxed) {
            match self.receiver.try_recv() {
                Ok(piece) => {
                    self.piece = piece.into_iter();
                    return self.next();
                }
                Err(TryRecvError::Disconnected) => {
                    self.ended.store(true, Ordering::Relaxed);
                    return None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        self.silence_left = 1;
        Some(0.0)
    }
}

impl Source for Samples {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        CHANNELS
    }

    fn sample_rate(&self) -> SampleRate {
        SAMPLE_RATE
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// What the picture shows before there is one.
pub const NO_PICTURE: Color32 = Color32::BLACK;
/// For drawing on top of a picture.
pub const ON_PICTURE: Color32 = Color32::WHITE;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ytdlp_says_is_understood() {
        let two = read_info(
            r#"{"duration": 19, "is_live": false, "requested_formats": [
            {"url": "https://v", "vcodec": "avc1", "acodec": "none", "http_headers": {"A": "b"}},
            {"url": "https://a", "vcodec": "none", "acodec": "opus"}]}"#,
        )
        .unwrap();
        assert_eq!(two.duration, 19.0);
        assert_eq!(two.picture.as_ref().unwrap().headers, "A: b\r\n");
        assert_eq!(two.sound.unwrap().url, "https://a");

        let one = read_info(r#"{"url": "http://x/clip.mp4"}"#).unwrap();
        assert!(one.picture == one.sound && one.duration == 0.0);
        let song = read_info(r#"{"url": "http://x/a", "vcodec": "none"}"#).unwrap();
        assert!(song.picture.is_none() && song.sound.is_some());

        let speed = |fps: &str| {
            let line = format!(r#"{{"url": "https://x", "fps": {fps}}}"#);
            read_info(&line).unwrap().pictures_per_second
        };
        assert_eq!(
            ["24", "60", "120", "null"].map(speed),
            [24.0, 60.0, 60.0, 60.0]
        );

        assert!(read_info(r#"{"url": "https://x", "is_live": true}"#).is_err());
        assert!(read_info(r#"{"url": "file:///C:/x.mp4", "duration": 5}"#).is_err());
        assert_eq!(
            read_length("  Duration: 00:01:40.50, start: 0"),
            Some(100.5)
        );
        assert_eq!(read_length("  Duration: N/A, start: 0"), None);
    }

    #[test]
    fn slow_sound_keeps_left_and_right_in_place() {
        let (sender, receiver) = sync_channel(4);
        let ready = Arc::new(AtomicBool::new(false));
        let mut samples = Samples::new(receiver, ready.clone());
        sender.send(vec![1.0, 2.0]).unwrap();
        // Nothing is heard until the pictures are ready.
        assert_eq!([samples.next(), samples.next()], [Some(0.0); 2]);
        ready.store(true, Ordering::Relaxed);
        assert_eq!([samples.next(), samples.next()], [Some(1.0), Some(2.0)]);
        assert_eq!([samples.next(), samples.next()], [Some(0.0); 2]);
        sender.send(vec![3.0, 4.0]).unwrap();
        assert_eq!([samples.next(), samples.next()], [Some(3.0), Some(4.0)]);
        drop(sender);
        assert_eq!(samples.next(), None);
        assert_eq!(samples.played.load(Ordering::Relaxed), 4);
        assert!(samples.ended.load(Ordering::Relaxed));
    }

    /// Needs FFmpeg, but not the internet: it makes its own video, red and then blue.
    #[test]
    #[ignore = "needs FFmpeg"]
    fn pictures_and_playing_match_the_video() {
        let file = std::env::temp_dir().join(format!("vidhoard-clip-{}.mp4", std::process::id()));
        let made = hidden_command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("color=red:s=320x240:d=3[a];color=blue:s=320x240:d=3[b];[a][b]concat")
            .args(["-f", "lavfi", "-i", "sine=440:d=6", "-pix_fmt", "yuv420p"])
            .arg(&file)
            .status()
            .unwrap();
        assert!(made.success());
        let stream = Some(Stream {
            url: file.to_string_lossy().into_owned(),
            headers: String::new(),
        });
        let video = Video {
            duration: 6.0,
            pictures_per_second: 25.0,
            small: None,
            picture: stream.clone(),
            sound: stream.clone(),
        };
        let middle = |image: &ColorImage| {
            image.pixels()[PICTURE[0] * (PICTURE[1] / 2) + PICTURE[0] / 2].to_array()
        };
        let is_red = |image: &ColorImage| middle(image)[0] > 200 && middle(image)[2] < 60;
        let is_blue = |image: &ColorImage| middle(image)[2] > 200 && middle(image)[0] < 60;

        let look = |time| picture_at(stream.as_ref().unwrap(), time, PICTURE).unwrap();
        assert!(is_red(&look(0.0)) && is_blue(&look(4.0)));

        // It loads without playing, however long that takes.
        let mut player = Player::load(&video, 2.0, 4.0, &Context::default());
        thread::sleep(Duration::from_secs(1));
        assert!(player.sound.is_none() && player.clock() == 0.0);
        player.play();
        let (begin, mut seen) = (Instant::now(), Vec::new());
        while !player.is_over() && begin.elapsed() < Duration::from_secs(20) {
            if let Some(image) = player.next_picture() {
                seen.push((player.clock(), is_blue(&image)));
            }
            thread::sleep(Duration::from_millis(10));
        }
        println!(
            "sound: {}, pictures: {}",
            player.sound.is_some(),
            seen.len()
        );
        assert!(begin.elapsed() < Duration::from_secs(20) && seen.len() > 20);
        for (clock, blue) in seen {
            assert!(
                (clock - 1.0).abs() < 0.3 || blue == (clock > 1.0),
                "{clock}"
            );
        }
        drop(player);
        std::fs::remove_file(file).unwrap();
    }
}
