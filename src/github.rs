//! The app's own page on GitHub: replacing the app with a newer version, and reporting problems.
//! It draws nothing.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    thread,
};

use crate::{log, tools};

pub const PAGE: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether to open the app again after it closes, to use the version that was just installed.
pub static REOPEN: AtomicBool = AtomicBool::new(false);

/// What the app is called on the Releases page. Copies people have look for exactly these names.
const DOWNLOAD: &str = if cfg!(windows) {
    "VidHoard.exe"
} else {
    "VidHoard.AppImage"
};

/// The file people open. An AppImage shows its contents as a folder while it's running, and the
/// program itself is in there.
pub fn exe() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let part_of = |folder| exe.starts_with(folder);
    // Without this check, it could be another AppImage that started this one.
    match std::env::var_os("APPIMAGE") {
        Some(file) if std::env::var_os("APPDIR").is_some_and(part_of) => file.into(),
        _ => exe,
    }
}

/// Downloads the newest version of the app and puts it in place of this one.
pub fn update_app(exe: &Path, on_progress: impl Fn(f32)) -> Result<(), String> {
    let url = format!("{PAGE}/releases/latest/download/{DOWNLOAD}");
    install(exe, &url, &format!("{url}.sha256"), on_progress)
}

fn install(
    exe: &Path,
    url: &str,
    checksums: &str,
    on_progress: impl Fn(f32),
) -> Result<(), String> {
    let part = tools::app_folder().join("update.part");
    tools::download(&part, url, checksums, on_progress)?;
    let result = replace(exe, &part.join("download"));
    let _ = tools::remove(&part);
    result.map_err(|error| error.to_string())
}

/// Windows lets a running program be renamed but not overwritten, so the old one steps aside.
fn replace(exe: &Path, new: &Path) -> io::Result<()> {
    let (old, beside) = (with_ending(exe, ".old"), with_ending(exe, ".new"));
    // First into the same folder, because a file can't be renamed onto another drive.
    let done = fs::copy(new, &beside).and_then(|_| {
        // It has to be allowed to run, like the one before it.
        #[cfg(not(windows))]
        fs::set_permissions(&beside, fs::metadata(exe)?.permissions())?;
        remove_file(&old)?;
        fs::rename(exe, &old)?;
        tools::patiently(|| fs::rename(&beside, exe)).inspect_err(|_| {
            let _ = fs::rename(&old, exe);
        })
    });
    if done.is_err() {
        let _ = fs::remove_file(&beside);
    }
    done
}

/// Deletes the version that was replaced. It may take a moment to close.
pub fn clean_up(exe: PathBuf) {
    let old = with_ending(&exe, ".old");
    if old.exists() {
        thread::spawn(move || tools::patiently(|| remove_file(&old)));
    }
}

fn remove_file(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn with_ending(file: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(file);
    name.push(ending);
    name.into()
}

/// Such as "Ubuntu 26.04 LTS (GNOME, wayland)".
#[cfg(not(windows))]
pub fn system_version() -> String {
    let about = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = about
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .unwrap_or("Linux");
    let [desktop, screen] = ["XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE"]
        .map(|name| std::env::var(name).unwrap_or_default());
    format!("{} ({desktop}, {screen})", name.trim_matches('"'))
}

/// Such as "Microsoft Windows [Version 10.0.26100.1]".
#[cfg(windows)]
pub fn system_version() -> String {
    let output = crate::download::hidden_command("cmd")
        .args(["/c", "ver"])
        .output();
    output.map_or(String::new(), |output| {
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    })
}

/// The address of a new problem report with the details filled in. It's in English, for whoever
/// reads the reports. Nothing is sent until the user presses the button on that page.
pub fn report(tools: &str, errors: &[String]) -> String {
    let system = system_version();
    let home = std::env::home_dir().unwrap_or_default();
    report_address(&system, tools, &errors.join("\n"), &home.to_string_lossy())
}

fn report_address(system: &str, tools: &str, errors: &str, home: &str) -> String {
    let errors = log::private(errors, home);
    let mut body = format!(
        "**What happened?**\n\n(Please describe it here. Any language is fine.)\n\n\
         **Link, if you don't mind sharing it:**\n\n\n\
         **Log, if you can:**\n\n(In VidHoard, open Settings → Advanced and press “Show the log”. \
         Then drag VidHoard.log here.)\n\n\
         **Details**\n\nVidHoard {VERSION}\n{system}\n{tools}\n"
    );
    if !errors.is_empty() {
        body += "\n```\n";
        // The last errors matter most, and browsers don't open very long addresses.
        let start = errors.len().saturating_sub(1500);
        let start = (start..).find(|i| errors.is_char_boundary(*i)).unwrap_or(0);
        body += &errors[start..];
        body += "\n```\n";
    }
    format!("{PAGE}/issues/new?body={}", encoded(&body))
}

/// Text as it has to be written in an address.
pub fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::hidden_command;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("vidhoard-{name}-{}", std::process::id()));
        tools::remove(&folder).unwrap();
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn the_app_is_replaced_or_left_alone() {
        let folder = scratch("replace");
        let (exe, new) = (folder.join("My app.exe"), folder.join("download"));
        fs::write(&exe, "old").unwrap();
        fs::write(&new, "new").unwrap();
        fs::write(with_ending(&exe, ".old"), "from the update before").unwrap();
        replace(&exe, &new).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(
            fs::read_to_string(with_ending(&exe, ".old")).unwrap(),
            "old"
        );
        assert!(!with_ending(&exe, ".new").exists());

        assert!(replace(&exe, &folder.join("missing")).is_err());
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn reports_are_private_and_short() {
        let error = "ERROR: C:\\Users\\Jo Smith\\Videos & 'C:\\\\Users\\\\Jo Smith\\\\x'\n";
        let address = report_address("Windows 11", "yt-dlp 1", error, "C:\\Users\\Jo Smith");
        assert!(address.starts_with("https://github.com/ADD3M/VidHoard/issues/new?body=%2A%2A"));
        assert!(!address.contains("Smith") && address.contains("%25USERPROFILE%25%5CVideos%20%26"));

        // Every character of this takes nine in an address.
        let long = report_address("", "", &"動".repeat(10_000), "");
        assert!(long.len() < 7000, "{}", long.len());
    }

    /// Replaces a program while it's running, the way the app replaces itself.
    #[test]
    #[ignore = "needs the internet"]
    fn a_running_program_is_replaced() {
        let folder = scratch("update");
        let exe = folder.join("VidHoard ünï.exe");
        let (program, arguments, new): (_, &[&str], _) = if cfg!(windows) {
            let windows = std::env::var("SystemRoot").unwrap();
            let ping = format!("{windows}\\System32\\PING.EXE");
            (ping, &["-n", "60", "127.0.0.1"], "yt-dlp.exe")
        } else {
            ("/bin/sleep".into(), &["60"], "yt-dlp_linux")
        };
        fs::copy(program, &exe).unwrap();
        let mut running = hidden_command(exe.to_str().unwrap())
            .args(arguments)
            .spawn()
            .unwrap();

        let releases = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
        let list = format!("{releases}/SHA2-256SUMS");
        // The wrong checksums: the app must stay as it was.
        let before = fs::metadata(&exe).unwrap().len();
        let wrong = format!("{releases}/SHA2-512SUMS");
        assert!(install(&exe, &format!("{releases}/{new}"), &wrong, |_| ()).is_err());
        assert_eq!(fs::metadata(&exe).unwrap().len(), before);

        install(&exe, &format!("{releases}/{new}"), &list, |_| ()).unwrap();
        assert!(running.try_wait().unwrap().is_none(), "it's still running");
        let version = hidden_command(exe.to_str().unwrap())
            .arg("--version")
            .output()
            .unwrap();
        let newest = tools::newest("https://github.com/yt-dlp/yt-dlp").unwrap();
        assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), newest);

        clean_up(exe.clone());
        assert!(with_ending(&exe, ".old").exists());
        running.kill().unwrap();
        running.wait().unwrap();
        thread::sleep(std::time::Duration::from_secs(2));
        assert!(!with_ending(&exe, ".old").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
