//! Moves files to the Recycle Bin.

use std::{path::PathBuf, thread, time::Duration};

/// Whether all of them are gone from their folders. Some drives have no Recycle Bin, and then
/// Windows asks before it deletes anything for good. On Linux, those files stay where they are.
pub fn recycle(files: &[PathBuf]) -> bool {
    // A program that was just stopped may keep a file open for a moment.
    for wait in [0, 300, 700] {
        thread::sleep(Duration::from_millis(wait));
        let refused = move_to_bin(files);
        if refused || !files.iter().any(|file| file.exists()) {
            break;
        }
    }
    !files.iter().any(|file| file.exists())
}

/// Returns whether there's no point in trying again.
#[cfg(not(windows))]
fn move_to_bin(files: &[PathBuf]) -> bool {
    // The desktop's own tool. It never deletes anything for good.
    let output = crate::download::hidden_command("gio")
        .args(["trash", "--"])
        .args(files.iter().filter(|file| file.exists()))
        .output();
    let problem = match &output {
        Ok(output) => String::from_utf8_lossy(&output.stderr),
        Err(error) => error.to_string().into(),
    };
    if !problem.is_empty() {
        crate::log::write(&format!("Moving to the bin: {problem}"));
    }
    true
}

/// Returns whether someone said no.
#[cfg(windows)]
fn move_to_bin(files: &[PathBuf]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_FILESONLY, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW,
    };

    // Each name ends with a zero, and so does the list.
    let mut names: Vec<u16> = Vec::new();
    for file in files.iter().filter(|file| file.exists()) {
        names.extend(file.as_os_str().encode_wide());
        names.push(0);
    }
    if names.is_empty() {
        return false;
    }
    names.push(0);
    let flags = FOF_ALLOWUNDO
        | FOF_WANTNUKEWARNING
        | FOF_NOCONFIRMATION
        | FOF_NOERRORUI
        | FOF_SILENT
        | FOF_FILESONLY;
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: names.as_ptr(),
        fFlags: flags as u16,
        // SAFETY: zeros mean "none" for every other field.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: the names stay alive until it returns, and end the way it asks for.
    unsafe { SHFileOperationW(&mut operation) };
    operation.fAnyOperationsAborted != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(not(windows))]
    fn in_the_bin() -> i64 {
        let bin = dirs::data_dir().unwrap().join("Trash/files");
        fs::read_dir(bin).map_or(0, |files| files.count() as i64)
    }

    #[cfg(windows)]
    fn in_the_bin() -> i64 {
        use windows_sys::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
        let mut info = SHQUERYRBINFO {
            cbSize: size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        // SAFETY: no name means every drive, and `info` says how big it is.
        unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
        info.i64NumItems
    }

    #[test]
    #[ignore = "puts two small files in the Recycle Bin"]
    fn files_go_to_the_recycle_bin() {
        // Linux has no bin for temporary files.
        let place = if cfg!(windows) {
            std::env::temp_dir()
        } else {
            dirs::home_dir().unwrap()
        };
        let folder = place.join(format!("vidhoard-bin-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let files = ["Cats & Dogs é 日本 [x].mp4", "Cats.en.srt"].map(|name| folder.join(name));
        for file in &files {
            fs::write(file, "x").unwrap();
        }
        let other = folder.join("Cats.mp4");
        fs::write(&other, "x").unwrap();
        let before = in_the_bin();
        assert!(recycle(&files));
        assert!(!files[0].exists() && !files[1].exists() && other.exists());
        println!("in the bin: {before}, then {}", in_the_bin());
        assert_eq!(in_the_bin(), before + 2);
        assert!(recycle(&files), "gone already");

        // One that is open can't go, and stays where it is.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let open = fs::OpenOptions::new().read(true).share_mode(1).open(&other);
            assert!(!recycle(std::slice::from_ref(&other)) && other.exists());
            drop(open);
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
