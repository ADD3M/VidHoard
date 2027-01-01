//! What changed in each version, shown once after an update. It's part of the app, so it's there
//! without the internet and in the app's own language.

use crate::{github::VERSION, tools::is_newer};

/// (title, explanation)
type Change = (&'static str, &'static str);

/// Newest version first. `the_newest_version_has_news` makes sure none is forgotten.
pub const NEWS: &[(&str, &[Change])] = &[
    (
        "1.4.0",
        &[
            (
                "A fresh look for the sidebar",
                "The tabs on the left are calmer and easier to read. A small number shows how many downloads are running or waiting.",
            ),
            (
                "Make the sidebar smaller",
                "The button with two arrows at the top leaves only the symbols, so your downloads get more room. Press it again to bring the names back.",
            ),
        ],
    ),
    (
        "1.3.1",
        &[(
            "It works better on Linux",
            "The window keeps working while you choose a folder, and the first start now works on more Linux systems. On Windows, nothing changes.",
        )],
    ),
    (
        "1.3.0",
        &[(
            "VidHoard for Linux",
            "The app now runs on Linux too. You can download it for a Linux PC from the same page as this one.",
        )],
    ),
    (
        "1.2.5",
        &[(
            "Your settings are safer",
            "The app now keeps a copy of your settings and downloads list, in case your drive fills up or the power goes out while it's saving.",
        )],
    ),
    (
        "1.2.4",
        &[
            (
                "The Paste button works",
                "It now adds the links you copied, wherever your cursor is.",
            ),
            (
                "A new icon",
                "A pile of videos, because that's what the app is for.",
            ),
        ],
    ),
    (
        "1.2.3",
        &[(
            "Easier on your PC",
            "The moving progress bar no longer keeps your graphics card and processor busy.",
        )],
    ),
    (
        "1.2.2",
        &[
            (
                "Safer downloads",
                "A website can no longer trick the app into opening or deleting other files on your PC.",
            ),
            (
                "The same video twice",
                "Two links to the same YouTube video now wait for each other, instead of writing to one file.",
            ),
            (
                "Clearer about times",
                "If the part you chose starts after the end of the video, the app now says so.",
            ),
        ],
    ),
    (
        "1.2.1",
        &[
            (
                "Fits every window",
                "Two or more columns on a big screen, and a window that can be much smaller than before.",
            ),
            (
                "Updates have their own place",
                "They're at the bottom left on every tab, and show up as soon as the app opens.",
            ),
            (
                "yt-dlp can always be updated",
                "If your copy can't update itself, the app gets its own.",
            ),
            (
                "Calmer loading",
                "Pictures and details keep their place while they load, so pages don't jump.",
            ),
            (
                "A log for problems",
                "It helps to find out what went wrong. You can add it when you report a problem.",
            ),
        ],
    ),
];

/// Everything new for someone who used `before` until now. Version 1.2.0 didn't write down which
/// one it was, so for that one it's empty.
pub fn since(before: &str) -> impl Iterator<Item = &'static (&'static str, &'static [Change])> {
    let before = if before.is_empty() { "1.2.0" } else { before }.to_owned();
    NEWS.iter()
        .filter(move |(version, _)| is_newer(version, &before) && !is_newer(version, VERSION))
}

/// Shows only the news of this version.
pub fn before_this() -> String {
    NEWS.get(1).map_or("0.0.0", |(version, _)| version).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_version_has_news() {
        assert_eq!(NEWS[0].0, VERSION, "add what's new to NEWS");
        assert_eq!(since(VERSION).count(), 0);
        assert_eq!(since("99.0.0").count(), 0, "nothing after going back");
        assert!(since("").count() >= 1);
        assert_eq!(since("1.1.0").count(), NEWS.len());
    }
}
