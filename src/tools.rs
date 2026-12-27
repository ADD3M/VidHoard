//! Fetches the programs this app runs, for people who don't have them. It draws nothing.
//! Programs that come with Windows do the downloading, checking and unpacking. Not every Linux has
//! curl or something for zip files, so there the app does those two itself.

#[cfg(not(windows))]
use std::time::Instant;
use std::{
    env::{self, consts::EXE_SUFFIX},
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
};

use crate::{download::hidden_command, languages::t};

/// (program, its official download, the checksums published with it, what to unpack)
#[cfg(windows)]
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

#[cfg(not(windows))]
const SOURCES: &[(&str, &str, &str, &[&str])] = &[
    (
        "yt-dlp",
        // The one in a single file unpacks itself into the temporary folder on every start. That's
        // slow, and what it unpacked stays there each time a download is paused.
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux.zip",
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS",
        &[],
    ),
    (
        "ffmpeg",
        "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz",
        "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/checksums.sha256",
        &[
            "--strip-components=2",
            "--no-same-owner",
            "--wildcards",
            "--exclude=*ffplay*",
            "*/bin/*",
        ],
    ),
    (
        "deno",
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip",
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip.sha256sum",
        &[],
    ),
];

/// The system's program doing the work right now.
static RUNNING: Mutex<Option<Child>> = Mutex::new(None);
/// Held while fetching or asking for something, because `RUNNING` has room for one program.
static BUSY: Mutex<()> = Mutex::new(());

/// Where the app keeps what it fetches. On Linux, the settings are there too.
#[cfg(not(windows))]
pub fn app_folder() -> PathBuf {
    eframe::storage_dir(crate::APP_NAME).unwrap_or_else(|| env::temp_dir().join(crate::APP_NAME))
}

/// Where the app keeps what it fetches.
#[cfg(windows)]
pub fn app_folder() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(crate::APP_NAME)
}

pub fn folder() -> PathBuf {
    app_folder().join("tools")
}

/// Whether the app fetched this program itself, so it can also replace it.
pub fn is_ours(program: &str) -> bool {
    folder()
        .join(program)
        .join(format!("{program}{EXE_SUFFIX}"))
        .is_file()
}

/// Lets the app and yt-dlp find the fetched programs. They come before the user's own copies,
/// because they are only fetched if those are missing or broken.
pub fn add_to_path() {
    let mut path = std::ffi::OsString::new();
    for (program, ..) in SOURCES {
        path.push(folder().join(program));
        path.push(if cfg!(windows) { ";" } else { ":" });
    }
    path.push(env::var_os("PATH").unwrap_or_default());
    // SAFETY: called at the start of `main`, before there are other threads.
    unsafe { env::set_var("PATH", path) };
}

/// The space the fetched programs take up, in bytes.
pub fn size(folder: &Path) -> u64 {
    fn size_of(folder: PathBuf) -> u64 {
        let files = fs::read_dir(folder).into_iter().flatten().flatten();
        files
            .filter_map(|file| Some((file.path(), file.metadata().ok()?)))
            .map(|(path, about)| {
                if about.is_dir() {
                    size_of(path)
                } else {
                    about.len()
                }
            })
            .sum()
    }
    let programs = SOURCES.iter();
    programs
        .map(|(program, ..)| size_of(folder.join(program)))
        .sum()
}

/// Puts a program in `folder`, replacing an older one if it's there. `on_progress` is told how
/// much is done, from 0 to 1.
pub fn fetch(folder: &Path, program: &str, on_progress: impl Fn(f32)) -> Result<(), String> {
    let (_, url, checksums, unpack) = SOURCES
        .iter()
        .find(|(name, ..)| *name == program)
        .expect("a program in SOURCES");
    let text = |error: io::Error| error.to_string();

    // Everything happens in a separate folder, so a half-finished program is never used.
    let part = folder.join(format!("{program}.part"));
    download(&part, url, checksums, on_progress)?;
    let exe = part.join(format!("{program}{EXE_SUFFIX}"));
    if url.ends_with(".exe") {
        fs::rename(part.join("download"), exe).map_err(text)?;
    } else {
        #[cfg(windows)]
        {
            let arguments: Vec<&str> = ["-xf", "download"].iter().chain(*unpack).copied().collect();
            let _busy = BUSY.lock().unwrap();
            run(&part, "tar", &arguments, &|| ())?;
        }
        #[cfg(not(windows))]
        if url.ends_with(".zip") {
            unzip(&part, &exe)?;
        } else {
            untar(&part, unpack)?;
        }
        fs::remove_file(part.join("download")).map_err(text)?;
    }

    // The older one is only moved aside, so it can come back if something goes wrong.
    let finished = folder.join(program);
    let old = folder.join(format!("{program}.old"));
    remove(&old).map_err(text)?;
    let had_older = finished.exists();
    if had_older {
        patiently(|| fs::rename(&finished, &old)).map_err(text)?;
    }
    if let Err(error) = patiently(|| fs::rename(&part, &finished)) {
        if had_older {
            let _ = fs::rename(&old, &finished);
        }
        return Err(text(error));
    }
    let _ = remove(&old);
    Ok(())
}

/// Updates a yt-dlp that the app didn't fetch, and returns what to tell the user.
///
/// It's asked to update itself first. Copies from pip and some other installers refuse to, and then
/// the app fetches its own, which `add_to_path` puts before theirs.
pub fn update_users_ytdlp(folder: &Path, on_progress: impl Fn(f32)) -> Result<String, String> {
    if let Ok(output) = hidden_command("yt-dlp").arg("-U").output()
        && output.status.success()
    {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    fetch(folder, "yt-dlp", on_progress)?;
    Ok(t(
        "Your copy of yt-dlp couldn't update itself, so the app now uses its own. Yours is still on this PC.",
    )
    .into())
}

/// Downloads a file into the new folder `part`, where it's called "download", and checks that
/// it's the one that was published.
pub fn download(
    part: &Path,
    url: &str,
    checksums: &str,
    on_progress: impl Fn(f32),
) -> Result<(), String> {
    let _busy = BUSY.lock().unwrap();
    let text = |error: io::Error| error.to_string();
    remove(part).map_err(text)?;
    fs::create_dir_all(part).map_err(text)?;

    get(part, checksums, "checksums", &|_| ())?;
    get(part, url, "download", &on_progress)?;

    let (program, arguments): (_, &[&str]) = if cfg!(windows) {
        ("certutil", &["-hashfile", "download", "SHA256"])
    } else {
        ("sha256sum", &["download"])
    };
    let checksum = run(part, program, arguments, &|| ())?;
    let published = fs::read_to_string(part.join("checksums")).map_err(text)?;
    if !is_genuine(&published, &checksum) {
        return Err(t("The download was damaged. Please try again.").into());
    }
    fs::remove_file(part.join("checksums")).map_err(text)
}

/// Saves a page or file from the internet as `file` in the folder `part`.
#[cfg(windows)]
fn get(part: &Path, url: &str, file: &str, on_progress: &dyn Fn(f32)) -> Result<(), String> {
    let options = "-sSfL --proto =https --proto-redir =https --retry 2 --connect-timeout 20 \
                   --speed-limit 1000 --speed-time 30 -D headers -o";
    let arguments: Vec<&str> = options.split_whitespace().chain([file, url]).collect();
    run(part, "curl", &arguments, &|| {
        let headers = fs::read_to_string(part.join("headers")).unwrap_or_default();
        let done = fs::metadata(part.join(file)).map_or(0, |file| file.len());
        if let Some(total) = content_length(&headers) {
            on_progress((done as f32 / total).min(1.0));
        }
    })?;
    fs::remove_file(part.join("headers")).map_err(|error| error.to_string())
}

/// Saves a page or file from the internet as `file` in the folder `part`.
#[cfg(not(windows))]
fn get(part: &Path, url: &str, file: &str, on_progress: &dyn Fn(f32)) -> Result<(), String> {
    use std::io::{Read, Write};
    let try_it = || -> io::Result<()> {
        let mut body = agent(10)
            .get(url)
            .call()
            .map_err(io::Error::other)?
            .into_body();
        let total = body.content_length();
        let mut from = body.as_reader();
        let mut to = fs::File::create(part.join(file))?;
        let (mut piece, mut done, mut told) = (vec![0; 1 << 16], 0, Instant::now());
        loop {
            let length = from.read(&mut piece)?;
            if length == 0 {
                return Ok(());
            }
            to.write_all(&piece[..length])?;
            done += length;
            if let Some(total) = total
                && told.elapsed() > Duration::from_millis(100)
            {
                told = Instant::now();
                on_progress((done as f32 / total as f32).min(1.0));
            }
        }
    };
    let result = try_it().or_else(|_| {
        thread::sleep(Duration::from_secs(1));
        try_it()
    });
    result.map_err(|error| error.to_string())
}

#[cfg(not(windows))]
#[expect(
    deprecated,
    reason = "ring is smaller, and these downloads are no secret"
)]
fn agent(redirects: u32) -> ureq::Agent {
    use ureq::tls::TlsConfig;
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder().unversioned_rustls_crypto_provider(provider);
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(redirects)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(40)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .tls_config(tls.build())
        .build()
        .into()
}

/// Unpacks "download" in the folder `part`, and gives the program in it its usual name.
#[cfg(not(windows))]
fn unzip(part: &Path, exe: &Path) -> Result<(), String> {
    let file = fs::File::open(part.join("download")).map_err(|error| error.to_string())?;
    let unpacked = zip::ZipArchive::new(file).and_then(|mut zip| zip.extract(part));
    unpacked.map_err(|error| error.to_string())?;
    let _ = fs::rename(part.join("yt-dlp_linux"), exe);
    Ok(())
}

/// Unpacks "download", a `.tar.xz`, in the folder `part`. `tar` alone would need the program `xz`,
/// and not every Linux has that.
#[cfg(not(windows))]
fn untar(part: &Path, arguments: &[&str]) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let file = fs::File::open(part.join("download")).map_err(text)?;
    let mut tar = hidden_command("tar")
        .arg("-x")
        .args(arguments)
        .current_dir(part)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("tar: {error}"))?;
    let mut unpacked = lzma_rust2::XzReader::new(io::BufReader::new(file), true);
    // `tar` may stop reading before the end, and it notices itself when something is missing.
    let _ = io::copy(&mut unpacked, &mut tar.stdin.take().unwrap());
    let output = tar.wait_with_output().map_err(text)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// The version of the newest release on a GitHub project's page, such as "1.2.0".
pub fn newest(page: &str) -> Result<String, String> {
    // GitHub answers with the address of the newest release, which ends with its version.
    let address = format!("{page}/releases/latest");
    version_in(&leads_to(&address)?).ok_or_else(|| format!("no version at {address}"))
}

/// The address a page sends its visitors to, or nothing.
#[cfg(windows)]
fn leads_to(address: &str) -> Result<String, String> {
    let _busy = BUSY.lock().unwrap();
    let folder = app_folder();
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let options = "-sS --proto =https --connect-timeout 20 --max-time 40 -o NUL -w %{redirect_url}";
    let arguments: Vec<&str> = options.split_whitespace().chain([address]).collect();
    run(&folder, "curl", &arguments, &|| ())
}

/// The address a page sends its visitors to, or nothing.
#[cfg(not(windows))]
fn leads_to(address: &str) -> Result<String, String> {
    let reply = agent(0)
        .get(address)
        .call()
        .map_err(|error| error.to_string())?;
    let to = reply
        .headers()
        .get("location")
        .and_then(|to| to.to_str().ok());
    Ok(to.unwrap_or_default().to_owned())
}

fn version_in(address: &str) -> Option<String> {
    let (_, tag) = address.trim().rsplit_once("/releases/tag/")?;
    let version = tag.trim_start_matches('v');
    numbers(version).map(|_| version.to_owned())
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// Whether version `a` is newer than `b`. Versions that aren't just numbers never are.
pub fn is_newer(a: &str, b: &str) -> bool {
    numbers(a).zip(numbers(b)).is_some_and(|(a, b)| a > b)
}

/// Tries for ten seconds, because virus scanners often hold on to new programs for a moment.
pub fn patiently<T>(action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..40 {
        if let Ok(done) = action() {
            return Ok(done);
        }
        thread::sleep(Duration::from_millis(250));
    }
    action()
}

/// Ends the work, for when the app closes.
pub fn stop() {
    if let Some(mut child) = RUNNING.lock().unwrap().take() {
        let _ = child.kill();
    }
}

pub fn remove(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Runs a program that comes with the system and returns what it printed. It runs inside `folder`
/// and is given bare file names, because some of them can't read paths in every alphabet.
fn run(
    folder: &Path,
    program: &str,
    arguments: &[&str],
    on_wait: &dyn Fn(),
) -> Result<String, String> {
    let path = if cfg!(windows) {
        let windows = env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        format!("{windows}\\System32\\{program}.exe")
    } else {
        program.into()
    };
    let child = hidden_command(&path)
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
#[cfg(any(windows, test))]
fn content_length(headers: &str) -> Option<f32> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .filter_map(|(_, value)| value.trim().parse().ok())
        .next_back()
        .filter(|size| *size > 0.0)
}

/// Whether the published checksums include the one certutil or sha256sum printed. certutil's other
/// lines are in the language of Windows, and old versions put spaces inside the checksum.
/// sha256sum adds the file's name.
fn is_genuine(published: &str, printed: &str) -> bool {
    let published = published.to_lowercase();
    printed
        .lines()
        .map(|line| {
            line.trim_end_matches("download")
                .replace(' ', "")
                .to_lowercase()
        })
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
        assert!(is_genuine(&list, &format!("{sum}  download\n")));
        assert!(!is_genuine(
            &list,
            &format!("{}  download\n", sum.replace('4', "5"))
        ));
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

    #[test]
    fn versions_are_compared() {
        assert!(is_newer("1.10.0", "1.9.3") && is_newer("2026.12.12", "2026.9.30"));
        assert!(!is_newer("1.2.0", "1.2.0") && !is_newer("1.1.9", "1.2.0"));
        assert!(!is_newer("nightly", "1.2.0") && !is_newer("2.0.0", ""));

        let address = "https://github.com/a/b/releases/tag/v1.3.0\r\n";
        assert_eq!(version_in(address).as_deref(), Some("1.3.0"));
        for bad in ["", "https://github.com/a/b/releases", "x/releases/tag/new"] {
            assert_eq!(version_in(bad), None);
        }
    }

    /// GitHub installs an old yt-dlp with pip before this.
    #[test]
    #[ignore = "needs the internet and yt-dlp from pip"]
    fn a_ytdlp_that_cannot_update_itself_is_replaced() {
        let version = |program: &str| {
            let output = hidden_command(program).arg("--version").output().unwrap();
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        let folder = env::temp_dir().join(format!("vidhoard-pip-{}", std::process::id()));
        let before = version("yt-dlp");
        let said = update_users_ytdlp(&folder, |_| ()).unwrap();
        assert!(said.contains("the app now uses its own"), "{said}");
        let ours = version(folder.join("yt-dlp").join("yt-dlp").to_str().unwrap());
        println!("{before} became {ours}");
        assert!(is_newer(&ours, &before));
        assert_eq!(version("yt-dlp"), before, "theirs is left alone");
        fs::remove_dir_all(folder).unwrap();
    }

    /// Downloads about 160 MB. The folder's name has letters from several alphabets on purpose.
    #[test]
    #[ignore = "needs the internet"]
    fn programs_are_fetched_and_run() {
        let folder =
            env::temp_dir().join(format!("vidhoard-tools-{} ünï 日本", std::process::id()));
        for (program, ..) in SOURCES {
            // Something older is already there, so this also covers updating.
            fs::create_dir_all(folder.join(program)).unwrap();
            fs::write(folder.join(program).join("older.txt"), "").unwrap();
            let furthest = Mutex::new(0.0);
            fetch(&folder, program, |done| *furthest.lock().unwrap() = done).unwrap();
            assert!(!folder.join(program).join("older.txt").exists());
            assert!(!folder.join(format!("{program}.old")).exists());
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
            assert!(!folder.join(program).join("download").exists());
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
