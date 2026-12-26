//! A file that says what the app did and what went wrong, for people to add to a problem report.
//! It's in English, for whoever reads the reports, and never leaves this PC by itself.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

const NAME: &str = "VidHoard.log";
/// Where the notes go when the file gets too big, so there are never more than two.
const OLDER_NAME: &str = "VidHoard older.log";
const BIGGEST: u64 = 1_000_000;
const CLOSED: &str = "Closed";

/// Without a file, nothing is written. Tests have none.
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn file() -> MutexGuard<'static, Option<PathBuf>> {
    // Something else went wrong while writing, which is no reason to stop.
    FILE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn folder() -> PathBuf {
    crate::tools::app_folder().join("logs")
}

/// The file being written, if there is one.
pub fn path() -> Option<PathBuf> {
    file().clone().filter(|file| file.exists())
}

/// Starts writing in `folder`, and also notes when the app crashes.
pub fn start(folder: &Path) {
    if fs::create_dir_all(folder).is_err() {
        return;
    }
    let crashed = open(folder);
    write(&format!("VidHoard {} started", crate::github::VERSION));
    if crashed {
        write("It wasn't closed normally the last time");
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |crash| {
        write(&format!("CRASH: {crash}"));
        usual(crash);
    }));
}

/// Returns whether the last notes in the file end without the app being closed.
fn open(folder: &Path) -> bool {
    let path = folder.join(NAME);
    let earlier = fs::read(&path).unwrap_or_default();
    if earlier.len() as u64 > BIGGEST {
        let _ = fs::rename(&path, folder.join(OLDER_NAME));
    }
    *file() = Some(path);
    let earlier = String::from_utf8_lossy(&earlier);
    let last = earlier.lines().last();
    last.is_some_and(|line| !line.ends_with(CLOSED))
}

pub fn closed() {
    write(CLOSED);
}

/// Adds a line with the time. Never fails, because nothing in the app depends on it.
pub fn write(text: &str) {
    let file = file();
    let Some(path) = &*file else {
        return;
    };
    let home = std::env::home_dir().unwrap_or_default();
    // Lines after the first are moved in, so each time starts something new.
    let text = private(text.trim(), &home.to_string_lossy()).replace('\n', "\n    ");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(format!("{}  {text}\n", now()).as_bytes());
    }
}

#[cfg(windows)]
fn now() -> String {
    // SAFETY: it only fills in the time, and can't fail.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut time);
        time
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    )
}

#[cfg(not(windows))]
fn now() -> String {
    // SAFETY: both only read and fill in values that live here. Zeros are a valid time.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut time);
        time
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        time.tm_year + 1900,
        time.tm_mon + 1,
        time.tm_mday,
        time.tm_hour,
        time.tm_min,
        time.tm_sec
    )
}

/// The site a link leads to. The rest of the link is nobody else's business.
pub fn site(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let site = rest.split(['/', '?', '#']).next().unwrap_or_default();
    site.rsplit('@').next().unwrap_or_default()
}

/// Leaves out what shouldn't be shared: the user's folder, which often contains their real name,
/// and everything in a link except its site.
pub fn private(text: &str, home: &str) -> String {
    let text = match home {
        "" => text.to_owned(),
        home => text
            .replace(home, "%USERPROFILE%")
            .replace(&home.replace('\\', "\\\\"), "%USERPROFILE%"),
    };
    // Links end at a space here, because quotes can be part of them.
    let mut parts = text.split("://");
    let mut shown = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part.find(char::is_whitespace).unwrap_or(part.len());
        let (link, rest) = part.split_at(end);
        shown += "://";
        shown += site(link);
        if link.contains(['/', '?', '#']) {
            shown += "/…";
        }
        shown += rest;
    }
    // yt-dlp also shows the last piece of a link without the rest, which can contain keys.
    let is_end = |c: char| c.is_whitespace() || "\"'<>".contains(c);
    let mut result = String::new();
    let mut rest = shown.as_str();
    while let Some(start) = rest.find(['?', '#']) {
        let (before, after) = rest.split_at(start + 1);
        let end = after.find(is_end).unwrap_or(after.len());
        result += before;
        rest = after;
        if after[..end].contains('=') {
            result += "…";
            rest = &after[end..];
        }
    }
    result + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_private_is_written() {
        let text = "ERROR: 'C:\\Users\\Jo Smith\\x.mp4' from https://jo:secret@site.com/a?key=1&b=2 \
                    and \"http://proxy:8080\": failed";
        assert_eq!(
            private(text, "C:\\Users\\Jo Smith"),
            "ERROR: '%USERPROFILE%\\x.mp4' from https://site.com/… and \"http://proxy:8080\": failed"
        );
        for (text, expected) in [
            ("動画 a://", "動画 a://"),
            (
                "ERROR: Unsupported URL: https://site.com/s/it's-private\nx",
                "ERROR: Unsupported URL: https://site.com/…\nx",
            ),
            (
                "https://a.com/?u=https://b.com/c d",
                "https://a.com/…://b.com/… d",
            ),
            ("[generic] x?sig=1: failed", "[generic] x?… failed"),
            ("a.com/#key=1 b", "a.com/#… b"),
            ("Is it there? a=b #1", "Is it there? a=b #1"),
        ] {
            assert_eq!(private(text, ""), expected);
        }
        for (link, expected) in [
            ("https://www.youtube.com/watch?v=abc", "www.youtube.com"),
            ("http://jo:secret@site.com:80/x", "site.com:80"),
            ("https://site.com?x=a@b", "site.com"),
        ] {
            assert_eq!(site(link), expected);
        }
    }

    /// The only test that writes, because there's only one file for the whole app.
    #[test]
    fn notes_are_kept_and_old_ones_make_room() {
        let folder = std::env::temp_dir().join(format!("vidhoard-log-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert!(!open(&folder), "nothing crashed before the first start");
        write("One\ntwo");
        assert!(open(&folder), "it wasn't closed");
        closed();
        assert!(!open(&folder));
        let text = fs::read_to_string(path().unwrap()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("20") && lines[0].ends_with("  One"));
        assert!(lines[1] == "    two" && lines[2].ends_with("  Closed"));

        fs::write(folder.join(NAME), "x".repeat(BIGGEST as usize + 1)).unwrap();
        open(&folder);
        write("new");
        assert!(fs::metadata(folder.join(NAME)).unwrap().len() < 100);
        assert!(fs::metadata(folder.join(OLDER_NAME)).unwrap().len() > BIGGEST);
        *file() = None;
        fs::remove_dir_all(folder).unwrap();
    }
}
