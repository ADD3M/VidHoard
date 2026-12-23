//! The app's own language. Every phrase and its translations are in `languages.txt`.

use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

/// (code, the language's own name for itself)
pub const ALL: &[(&str, &str)] = &[
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("pt", "Português (Brasil)"),
    ("ru", "Русский"),
    ("ja", "日本語"),
    ("zh", "简体中文"),
];

/// (language code, English phrase) → translation
static PHRASES: LazyLock<HashMap<(&str, &str), &str>> = LazyLock::new(|| {
    let mut phrases = HashMap::new();
    let mut english = "";
    for line in include_str!("languages.txt").lines() {
        match line.split_once(": ") {
            _ if line.is_empty() || line.starts_with('#') => english = "",
            _ if english.is_empty() => english = line,
            Some((code, translation)) => drop(phrases.insert((code, english), translation)),
            None => {}
        }
    }
    phrases
});

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// The language Windows is set to, or English if the app doesn't have it.
pub fn of_windows() -> &'static str {
    let locale = sys_locale::get_locale().unwrap_or_default();
    ALL.iter()
        .find(|(code, _)| locale.split('-').next() == Some(code))
        .map_or("en", |(code, _)| code)
}

/// Sets the language `t` translates into. Empty means the same as Windows.
pub fn choose(code: &str) {
    let code = if code.is_empty() { of_windows() } else { code };
    let index = ALL.iter().position(|(c, _)| *c == code).unwrap_or(0);
    CURRENT.store(index, Ordering::Relaxed);
}

/// Translates a phrase. Anything without a translation is returned as it is.
pub fn t(english: &str) -> &str {
    let (code, _) = ALL[CURRENT.load(Ordering::Relaxed)];
    PHRASES.get(&(code, english)).copied().unwrap_or(english)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `t("…")` in the source code.
    fn phrases_in_code() -> Vec<String> {
        let mut found = Vec::new();
        for source in [
            include_str!("main.rs"),
            include_str!("download.rs"),
            include_str!("tools.rs"),
            include_str!("clip.rs"),
            include_str!("github.rs"),
        ] {
            for (position, _) in source.match_indices("t(") {
                // Skips other calls whose names end in t, such as `print(`.
                if source[..position].ends_with(|c: char| c.is_alphanumeric() || "_.".contains(c)) {
                    continue;
                }
                let Some(text) = source[position + 2..].trim_start().strip_prefix('"') else {
                    continue;
                };
                let text = text.split('"').next().unwrap();
                assert!(!text.contains('\\'), "avoid escapes in t(): {text}");
                found.push(text.to_owned());
            }
        }
        found
    }

    #[test]
    fn everything_is_translated() {
        let known: Vec<&str> = include_str!("languages.txt")
            .split("\n\n")
            .filter_map(|block| block.lines().find(|line| !line.starts_with('#')))
            .collect();
        let missing: Vec<String> = phrases_in_code()
            .into_iter()
            .chain(crate::words_in_tables().map(String::from))
            .filter(|phrase| !known.contains(&phrase.as_str()))
            .collect();
        assert!(missing.is_empty(), "add to languages.txt: {missing:#?}");

        for english in known {
            for (code, _) in &ALL[1..] {
                let translation = PHRASES.get(&(*code, english));
                let translation =
                    translation.unwrap_or_else(|| panic!("no {code} for {english:?}"));
                for placeholder in english.split('{').skip(1) {
                    let placeholder = format!("{{{}}}", placeholder.split('}').next().unwrap());
                    assert!(
                        translation.contains(&placeholder),
                        "{code} is missing {placeholder} in {english:?}"
                    );
                }
            }
        }
    }
}
