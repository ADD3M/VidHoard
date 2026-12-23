//! Fetches the programs this app runs, for people who don't have them. It draws nothing.
//! Programs that come with Windows do the downloading, checking and unpacking.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
};

use crate::{download::hidden_command, languages::t};

/// (program, its official download, the checksums published with it, what to unpack)
const SOURCES: &[(&str, &str, &str, &[&str])] = &[
    (
        "yt-dlp",
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS",
        &[],
    ),
    (
        "ffmpeg",
        "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip",
        "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/checksums.sha256",
        &["--strip-components=2", "--exclude=*ffplay*", "*/bin/*"],
    ),
    (
        "deno",
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip",
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip.sha256sum",
        &[],
    ),
];

/// The Windows program doing the work right now.
static RUNNING: Mutex<Option<Child>> = Mutex::new(None);

pub fn folder() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(crate::APP_NAME)
        .join("tools")
}

/// Lets the app and yt-dlp find the fetched programs. They come before the user's own copies,
/// because they are only fetched if those are missing or broken.
pub fn add_to_path() {
    let mut path = std::ffi::OsString::new();
    for (program, ..) in SOURCES {
        path.push(folder().join(program));
        path.push(";");
    }
    path.push(env::var_os("PATH").unwrap_or_default());
    // SAFETY: called at the start of `main`, before there are other threads.
    unsafe { env::set_var("PATH", path) };
}

/// The space the fetched programs take up, in bytes.
pub fn size(folder: &Path) -> u64 {
    SOURCES
        .iter()
        .filter_map(|(program, ..)| fs::read_dir(folder.join(program)).ok())
        .flat_map(|files| files.flatten())
        .filter_map(|file| file.metadata().ok())
        .map(|file| file.len())
        .sum()
}

/// Puts a program in `folder`. `on_progress` is told how much is done, from 0 to 1.
pub fn fetch(folder: &Path, program: &str, on_progress: impl Fn(f32)) -> Result<(), String> {
    let (_, url, checksums, unpack) = SOURCES
        .iter()
        .find(|(name, ..)| *name == program)
        .expect("a program in SOURCES");
    let text = |error: io::Error| error.to_string();

    // Everything happens in a separate folder, so a half-finished program is never used.
    let part = folder.join(format!("{program}.part"));
    remove(&part).map_err(text)?;
    fs::create_dir_all(&part).map_err(text)?;

    let curl = |url: &str, file: &str, on_wait: &dyn Fn()| {
        let options = "-sSfL --proto =https --proto-redir =https --retry 2 --connect-timeout 20 \
                       --speed-limit 1000 --speed-time 30 -D headers -o";
        let arguments: Vec<&str> = options.split_whitespace().chain([file, url]).collect();
        run(&part, "curl", &arguments, on_wait)
    };
    curl(checksums, "checksums", &|| ())?;
    curl(url, "download", &|| {
        let headers = fs::read_to_string(part.join("headers")).unwrap_or_default();
        let done = fs::metadata(part.join("download")).map_or(0, |file| file.len());
        if let Some(total) = content_length(&headers) {
            on_progress((done as f32 / total).min(1.0));
        }
    })?;

    let checksum = run(
        &part,
        "certutil",
        &["-hashfile", "download", "SHA256"],
        &|| (),
    )?;
    let published = fs::read_to_string(part.join("checksums")).map_err(text)?;
    if !is_genuine(&published, &checksum) {
        return Err(t("The download was damaged. Please try again.").into());
    }

    if url.ends_with(".zip") {
        let arguments: Vec<&str> = ["-xf", "download"].iter().chain(*unpack).copied().collect();
        run(&part, "tar", &arguments, &|| ())?;
        fs::remove_file(part.join("download")).map_err(text)?;
    } else {
        let exe = part.join(format!("{program}.exe"));
        fs::rename(part.join("download"), exe).map_err(text)?;
    }
    fs::remove_file(part.join("checksums")).map_err(text)?;
    fs::remove_file(part.join("headers")).map_err(text)?;

    let finished = folder.join(program);
    remove(&finished).map_err(text)?;
    // Virus scanners often hold on to new programs for a moment.
    for _ in 0..40 {
        if fs::rename(&part, &finished).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    fs::rename(&part, &finished).map_err(text)
}

/// Ends the work, for when the app closes.
pub fn stop() {
    if let Some(mut child) = RUNNING.lock().unwrap().take() {
        let _ = child.kill();
    }
}

fn remove(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Runs a program that comes with Windows and returns what it printed. It runs inside `folder`
/// and is given bare file names, because some of them can't read paths in every alphabet.
fn run(
    folder: &Path,
    program: &str,
    arguments: &[&str],
    on_wait: &dyn Fn(),
) -> Result<String, String> {
    let windows = env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let child = hidden_command(&format!("{windows}\\System32\\{program}.exe"))
        .args(arguments)
        .current_dir(folder)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{program}: {error}"))?;
    *RUNNING.lock().unwrap() = Some(child);
    let child = loop {
        thread::sleep(Duration::from_millis(100));
        on_wait();
        let mut running = RUNNING.lock().unwrap();
        let ended = match running.as_mut() {
            Some(child) => child.try_wait().map_err(|error| error.to_string())?,
            None => return Err("stopped".into()),
        };
        if ended.is_some() {
            break running.take().unwrap();
        }
    };
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// The size of the file in curl's record of the replies. Redirects come first, so the last counts.
fn content_length(headers: &str) -> Option<f32> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .filter_map(|(_, value)| value.trim().parse().ok())
        .next_back()
        .filter(|size| *size > 0.0)
}

/// Whether the published checksums include the one certutil printed. Its other lines are in
/// the language of Windows, and old versions put spaces inside the checksum.
fn is_genuine(published: &str, certutil: &str) -> bool {
    let published = published.to_lowercase();
    certutil
        .lines()
        .map(|line| line.replace(' ', "").to_lowercase())
        .filter(|line| line.len() == 64 && line.chars().all(|c| c.is_ascii_hexdigit()))
        .any(|checksum| published.contains(&checksum))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_genuine_downloads_are_used() {
        let sum = "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6";
        let list = format!("{sum}  yt-dlp.exe\n");
        let certutil = |sum: &str| format!("SHA256 hash of download:\r\n{sum}\r\nCertUtil: OK\r\n");
        assert!(is_genuine(&list, &certutil(sum)));
        assert!(is_genuine(
            &list.to_uppercase(),
            &certutil(&sum.replace("cf", "cf "))
        ));
        assert!(!is_genuine(&list, &certutil(&sum.replace('4', "5"))));
        assert!(!is_genuine(&list, ""));
        assert!(!is_genuine("", &certutil(sum)));

        let headers =
            "HTTP/1.1 302\r\nContent-Length: 0\r\n\r\nHTTP/2 200\r\ncontent-length: 50\r\n";
        assert_eq!(content_length(headers), Some(50.0));
        assert_eq!(
            content_length("HTTP/1.1 302\r\nContent-Length: 0\r\n"),
            None
        );
    }

    /// Downloads about 150 MB. The folder's name has letters from several alphabets on purpose.
    #[test]
    #[ignore = "needs the internet"]
    fn programs_are_fetched_and_run() {
        let folder =
            env::temp_dir().join(format!("vidhoard-tools-{} ünï 日本", std::process::id()));
        for (program, ..) in SOURCES {
            let furthest = Mutex::new(0.0);
            fetch(&folder, program, |done| *furthest.lock().unwrap() = done).unwrap();
            assert!(
                furthest.into_inner().unwrap() > 0.0,
                "{program} shows progress"
            );
            let argument = if *program == "ffmpeg" {
                "-version"
            } else {
                "--version"
            };
            let exe = folder.join(program).join(program);
            let output = hidden_command(exe.to_str().unwrap())
                .arg(argument)
                .output()
                .unwrap();
            assert!(output.status.success(), "{program} runs");
            assert!(!folder.join(format!("{program}.part")).exists());
        }
        println!("{:.0} MB", size(&folder) as f64 / 1e6);
        fs::remove_dir_all(folder).unwrap();
    }
}
