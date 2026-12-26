//! Keeps the app from being open twice. Two of them would continue the same downloads into the
//! same files, and the one closed last would overwrite the other's list and settings.

use std::{
    fs::{self, File, TryLockError},
    path::Path,
    thread,
    time::Duration,
};

/// Holds the app's place for as long as it's kept. `None` means the app is open already.
pub struct Claim(
    #[expect(dead_code, reason = "the file is locked until it's closed")] Option<File>,
);

/// Claims the app's place, or brings the window that has it to the front.
pub fn claim(folder: &Path) -> Option<Claim> {
    // The other one may be closing, or may be stuck without a window. Neither should keep
    // someone from opening the app, so this gives up waiting after three seconds.
    for _ in 0..12 {
        match try_claim(folder) {
            Some(claim) => return Some(claim),
            None if show_window(folder) => return None,
            None => thread::sleep(Duration::from_millis(250)),
        }
    }
    Some(Claim(None))
}

fn try_claim(folder: &Path) -> Option<Claim> {
    let _ = fs::create_dir_all(folder);
    // If there can't be a file, opening the app matters more.
    let Ok(file) = File::create(folder.join("open")) else {
        return Some(Claim(None));
    };
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        _ => Some(Claim(Some(file))),
    }
}

/// Where a second start knocks, because on Linux it can't touch the first one's window.
#[cfg(not(windows))]
const DOOR: &str = "open.socket";

/// Brings this window to the front whenever the app is opened again.
#[cfg(not(windows))]
pub fn answer(folder: &Path, ctx: eframe::egui::Context) {
    use eframe::egui::{UserAttentionType, ViewportCommand};
    let door = folder.join(DOOR);
    // Left over from the last time. Nobody else can be using it, because this one has the claim.
    let _ = fs::remove_file(&door);
    let Ok(knocks) = std::os::unix::net::UnixListener::bind(door) else {
        return;
    };
    thread::spawn(move || {
        for _ in knocks.incoming().flatten() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            // Some desktops only let a window ask for attention.
            let attention = UserAttentionType::Informational;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(attention));
            ctx.request_repaint();
        }
    });
}

#[cfg(not(windows))]
fn show_window(folder: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(folder.join(DOOR)).is_ok()
}

#[cfg(windows)]
fn show_window(_folder: &Path) -> bool {
    use windows_sys::{
        Win32::UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
        core::w,
    };

    // The first name is what winit calls its windows, so a folder called VidHoard doesn't match.
    // SAFETY: both names are constants that end with a zero, and the window is only passed on.
    unsafe {
        let window = FindWindowW(w!("Window Class"), w!("VidHoard"));
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_can_claim() {
        let folder = std::env::temp_dir().join(format!("vidhoard-claim-{}", std::process::id()));
        let first = try_claim(&folder);
        assert!(first.is_some());
        assert!(try_claim(&folder).is_none());
        #[cfg(not(windows))]
        {
            assert!(!show_window(&folder), "nobody answers yet");
            answer(&folder, eframe::egui::Context::default());
            assert!(claim(&folder).is_none(), "the first one was told");
        }
        drop(first);
        assert!(try_claim(&folder).is_some());
        fs::remove_dir_all(folder).unwrap();
    }
}
