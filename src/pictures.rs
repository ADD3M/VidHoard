//! The small pictures on the Downloads tab. FFmpeg makes them from the site's own picture, or
//! from the saved file if there is none. They are kept, so they are there the next time too.

use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use eframe::{
    egui::{ColorImage, Context, TextureHandle, TextureOptions},
    icon_data::from_png_bytes,
};

use crate::download::hidden_command;

const SIZE: [usize; 2] = [256, 144];

/// Where a picture can come from.
#[derive(Clone, Default)]
pub struct Source {
    /// Web addresses, best first.
    pub links: Vec<String>,
    pub file: Option<PathBuf>,
    pub audio: bool,
}

impl Source {
    /// The name its picture is kept under.
    fn name(&self) -> Option<String> {
        let mut hasher = DefaultHasher::new();
        match (self.links.first(), &self.file) {
            (Some(link), _) => link.hash(&mut hasher),
            (None, Some(file)) => file.hash(&mut hasher),
            (None, None) => return None,
        }
        Some(format!("{:016x}.png", hasher.finish()))
    }
}

pub enum Picture {
    Ready(TextureHandle),
    /// It's being made.
    Coming,
    None,
}

struct Wish {
    source: Source,
    name: String,
    goal: PathBuf,
    ctx: Context,
}

#[derive(Default)]
pub struct Pictures {
    /// Without a folder, no pictures are made.
    pub folder: Option<PathBuf>,
    shown: HashMap<String, TextureHandle>,
    used: HashSet<String>,
    /// What was asked for, and whether the saved file was there by then.
    asked: HashSet<(String, bool)>,
    queue: Option<Sender<Wish>>,
    /// The names of those being made.
    coming: Arc<Mutex<HashSet<String>>>,
}

impl Pictures {
    /// The picture, if it's ready. Otherwise it's made in the background, if FFmpeg is free.
    pub fn get(&mut self, ctx: &Context, source: Source, ffmpeg: bool) -> Picture {
        let (Some(folder), Some(name)) = (&self.folder, source.name()) else {
            return Picture::None;
        };
        self.used.insert(name.clone());
        if let Some(picture) = self.shown.get(&name) {
            return Picture::Ready(picture.clone());
        }
        let goal = folder.join(&name);
        if let Some(image) = read(&goal) {
            let picture = ctx.load_texture(&name, image, TextureOptions::LINEAR);
            self.shown.insert(name, picture.clone());
            return Picture::Ready(picture);
        }
        if ffmpeg && self.asked.insert((name.clone(), source.file.is_some())) {
            self.coming.lock().unwrap().insert(name.clone());
            let queue = self.queue.get_or_insert_with(|| start(&self.coming));
            let _ = queue.send(Wish {
                source,
                name: name.clone(),
                goal,
                ctx: ctx.clone(),
            });
        }
        if self.coming.lock().unwrap().contains(&name) {
            Picture::Coming
        } else {
            Picture::None
        }
    }

    /// Frees the memory of pictures that weren't on screen since the last time.
    pub fn free_unused(&mut self) {
        let used = std::mem::take(&mut self.used);
        self.shown.retain(|name, _| used.contains(name));
    }

    /// Whether FFmpeg is making pictures right now.
    pub fn is_busy(&self) -> bool {
        !self.coming.lock().unwrap().is_empty()
    }

    /// Deletes the pictures of everything that isn't in the list any more.
    pub fn keep_only(&mut self, sources: impl Iterator<Item = Source>) {
        let Some(folder) = &self.folder else {
            return;
        };
        let names: HashSet<String> = sources.filter_map(|source| source.name()).collect();
        for file in folder.read_dir().into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.ends_with(".png") && !names.contains(&name) {
                let _ = fs::remove_file(file.path());
            }
        }
        // They may come back with a new download.
        self.asked.retain(|(name, _)| names.contains(name));
    }
}

/// Two at a time, so one slow site doesn't hold up everything.
fn start(coming: &Arc<Mutex<HashSet<String>>>) -> Sender<Wish> {
    let (sender, receiver) = channel();
    let receiver: Arc<Mutex<Receiver<Wish>>> = Arc::new(Mutex::new(receiver));
    for _ in 0..2 {
        let (receiver, coming) = (receiver.clone(), coming.clone());
        thread::spawn(move || {
            loop {
                let wish = receiver.lock().unwrap().recv();
                let Ok(wish) = wish else {
                    return;
                };
                make(&wish.source, &wish.goal);
                coming.lock().unwrap().remove(&wish.name);
                wish.ctx.request_repaint();
            }
        });
    }
    sender
}

fn make(source: &Source, goal: &Path) -> bool {
    let from_links = source.links.iter().map(|link| {
        let mut command = hidden_command("ffmpeg");
        // Gives up after 8 seconds of silence. Some sites turn away anything but browsers.
        command.args(["-rw_timeout", "8000000", "-user_agent", "Mozilla/5.0"]);
        command.args(["-i", link]);
        command
    });
    // A few seconds in, because many videos start black. The cover of a song has no time.
    let starts: &[&str] = if source.audio { &["0"] } else { &["5", "0"] };
    let from_file = source.file.iter().flat_map(|file| {
        starts.iter().map(move |start| {
            let mut command = hidden_command("ffmpeg");
            if *start != "0" {
                command.args(["-ss", start]);
            }
            command.arg("-i").arg(file);
            command
        })
    });
    let picture = from_links.chain(from_file).find_map(run);
    let Some(picture) = picture else {
        return false;
    };
    // Renamed at the end, so half a picture is never read.
    let part = goal.with_extension("part");
    let _ = goal.parent().map(fs::create_dir_all);
    fs::write(&part, picture).is_ok() && fs::rename(&part, goal).is_ok()
}

/// Fills the whole shape and cuts off what sticks out.
fn run(mut command: Command) -> Option<Vec<u8>> {
    let [w, h] = SIZE;
    let shape = format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1");
    let output = command
        .args(["-an", "-frames:v", "1", "-vf", &shape])
        .args(["-f", "image2pipe", "-c:v", "png", "-pix_fmt", "rgb24", "-"])
        .output()
        .ok()?;
    from_png_bytes(&output.stdout)
        .is_ok()
        .then_some(output.stdout)
}

fn read(file: &Path) -> Option<ColorImage> {
    let picture = from_png_bytes(&fs::read(file).ok()?).ok()?;
    let size = [picture.width as usize, picture.height as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &picture.rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("vidhoard-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn is_ready(picture: Picture) -> bool {
        matches!(picture, Picture::Ready(_))
    }

    fn link(link: &str) -> Source {
        Source {
            links: vec![link.into()],
            ..Source::default()
        }
    }

    #[test]
    fn only_pictures_in_use_are_kept() {
        let folder = folder("kept");
        let mut pictures = Pictures {
            folder: Some(folder.clone()),
            ..Pictures::default()
        };
        let (one, two) = (link("https://a/1.jpg"), link("https://a/2.jpg"));
        let icon = include_bytes!("../assets/icon.png");
        for source in [&one, &two] {
            fs::write(folder.join(source.name().unwrap()), icon).unwrap();
        }
        fs::write(folder.join("other.txt"), "x").unwrap();
        let ctx = Context::default();
        assert!(is_ready(pictures.get(&ctx, one.clone(), false)));
        assert!(matches!(
            pictures.get(&ctx, link("https://a/3.jpg"), false),
            Picture::None
        ));
        assert!(matches!(
            pictures.get(&ctx, Source::default(), false),
            Picture::None
        ));

        pictures.free_unused();
        assert_eq!(pictures.shown.len(), 1);
        pictures.free_unused();
        assert!(pictures.shown.is_empty());

        pictures.keep_only([one.clone()].into_iter());
        assert!(is_ready(pictures.get(&ctx, one, false)));
        assert!(matches!(pictures.get(&ctx, two, false), Picture::None));
        assert!(folder.join("other.txt").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    /// Needs FFmpeg, but not the internet: it makes its own video and song.
    #[test]
    #[ignore = "needs FFmpeg"]
    fn pictures_are_made_from_files() {
        let folder = folder("made");
        let cover = "color=red:s=300x300:d=1";
        let make = |arguments: &[&str], name: &str| {
            let file = folder.join(name);
            let made = hidden_command("ffmpeg")
                .args(["-y", "-loglevel", "error"])
                .args(arguments)
                .arg(&file)
                .status()
                .unwrap();
            assert!(made.success(), "{name}");
            file
        };
        let blue = ["-f", "lavfi", "-i", "color=blue:s=320x240:d=2"];
        let video = make(
            &[&blue[..], &["-pix_fmt", "yuv420p"]].concat(),
            "é 日本.mp4",
        );
        let red = make(&["-f", "lavfi", "-i", cover, "-frames:v", "1"], "c.png");
        let song = [
            "-f",
            "lavfi",
            "-i",
            "sine=440:d=6",
            "-i",
            red.to_str().unwrap(),
        ];
        let with_cover = ["-map", "0", "-map", "1", "-c:v", "png"];
        let song = make(&[&song[..], &with_cover].concat(), "song.mp3");
        let plain = make(&["-f", "lavfi", "-i", "sine=440:d=1"], "plain.wav");

        let mut pictures = Pictures {
            folder: Some(folder.join("pictures")),
            ..Pictures::default()
        };
        let ctx = Context::default();
        let source = |file: &PathBuf, audio| Source {
            // It carries on when the site's own picture is gone.
            links: vec![format!("http://127.0.0.1:9/{audio}.jpg")],
            file: Some(file.clone()),
            audio,
        };
        for (source, colour) in [
            (source(&video, false), Some([0, 0, 254])),
            (source(&song, true), Some([254, 0, 0])),
            (
                Source {
                    file: Some(plain),
                    audio: true,
                    ..Source::default()
                },
                None,
            ),
        ] {
            assert!(matches!(
                pictures.get(&ctx, source.clone(), true),
                Picture::Coming
            ));
            let begin = Instant::now();
            while pictures.is_busy() && begin.elapsed() < Duration::from_secs(30) {
                thread::sleep(Duration::from_millis(20));
            }
            assert!(!pictures.is_busy());
            let made = is_ready(pictures.get(&ctx, source.clone(), true));
            assert_eq!(made, colour.is_some(), "{:?}", source.file);
            let image = read(&folder.join("pictures").join(source.name().unwrap()));
            assert_eq!(image.is_some(), colour.is_some());
            if let (Some(image), Some(colour)) = (image, colour) {
                assert_eq!(image.resolution(), SIZE);
                let middle = image.pixels()[SIZE[0] * SIZE[1] / 2 + SIZE[0] / 2].to_array();
                let near = (0..3).all(|i| middle[i].abs_diff(colour[i]) < 12);
                assert!(near, "{middle:?} is not {colour:?}");
            }
            assert!(!pictures.is_busy(), "it isn't tried again and again");
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
