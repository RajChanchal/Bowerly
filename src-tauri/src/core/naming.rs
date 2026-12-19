//! File-name rules shared by the planner and undo. Pure functions, no I/O.
//!
//! - `stem`/`ext`: split at the last dot, unless the dot is leading (`.env`)
//!   or trailing (`name.`); `archive.tar.gz` → `archive.tar` + `gz`.
//! - Names are compared by [`key`] (Unicode NFC + lowercase), because APFS and
//!   NTFS are case-insensitive by default and APFS ignores normalization: on
//!   those disks `Photo.JPG` and `photo.jpg`, or NFC and NFD Sindhi, are the
//!   same file.
//! - Every generated name fits both macOS (255 UTF-8 bytes) and Windows
//!   (255 UTF-16 units): the stem is shortened on a grapheme boundary, never
//!   the suffix or extension.

use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

pub const MAX_NAME_BYTES: usize = 255;
pub const MAX_NAME_UTF16: usize = 255;

/// `(stem, extension without the dot)`.
pub fn split(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (&name[..i], Some(&name[i + 1..])),
        _ => (name, None),
    }
}

/// Comparison key: two names with the same key collide on a case- and
/// normalization-insensitive disk.
pub fn key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

pub fn fits(name: &str) -> bool {
    name.len() <= MAX_NAME_BYTES && name.encode_utf16().count() <= MAX_NAME_UTF16
}

/// `stem + suffix + "." + ext`, shortening the stem until the name fits.
pub fn with_suffix(stem: &str, suffix: &str, ext: Option<&str>) -> String {
    let tail = match ext {
        Some(e) => format!("{suffix}.{e}"),
        None => suffix.to_string(),
    };
    let mut stem = stem.to_string();
    loop {
        let name = format!("{stem}{tail}");
        if fits(&name) || stem.is_empty() {
            return name;
        }
        let cut = stem
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        stem.truncate(cut);
    }
}

/// Option B: `photo.jpg` → `photo-01.jpg`; 1–99 are zero-padded, then 100+.
pub fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = split(name);
    with_suffix(stem, &format!("-{n:02}"), ext)
}

/// Option A's folder: `photo.jpg` → `photo-duplicates`.
pub fn duplicates_folder(name: &str) -> String {
    with_suffix(split(name).0, "-duplicates", None)
}

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A localized category name made safe as a folder name on macOS and Windows:
/// no `<>:"/\|?*` or control characters, no leading dot (it would hide the
/// folder), no trailing dots/spaces, and no Windows device names.
pub fn sanitize_folder(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .nfc()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .trim();
    let mut out = if trimmed.is_empty() || trimmed.chars().all(|c| c == '-') {
        fallback.to_string()
    } else {
        trimmed.to_string()
    };
    let device = out
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    if RESERVED.contains(&device.as_str()) {
        out.push('_');
    }
    with_suffix(&out, "", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_the_spec() {
        assert_eq!(split("photo.jpg"), ("photo", Some("jpg")));
        assert_eq!(split("archive.tar.gz"), ("archive.tar", Some("gz")));
        assert_eq!(split("README"), ("README", None));
        assert_eq!(split(".env"), (".env", None));
        assert_eq!(split(".config.json"), (".config", Some("json")));
        assert_eq!(split("name."), ("name.", None));
        assert_eq!(split("ڪتاب.پي.pdf"), ("ڪتاب.پي", Some("pdf")));
    }

    #[test]
    fn numbering_and_duplicates_folder() {
        assert_eq!(numbered("photo.jpg", 1), "photo-01.jpg");
        assert_eq!(numbered("photo.jpg", 99), "photo-99.jpg");
        assert_eq!(numbered("photo.jpg", 100), "photo-100.jpg");
        assert_eq!(numbered("README", 2), "README-02");
        assert_eq!(numbered(".env", 3), ".env-03");
        assert_eq!(numbered("archive.tar.gz", 1), "archive.tar-01.gz");
        assert_eq!(duplicates_folder("photo.jpg"), "photo-duplicates");
        assert_eq!(duplicates_folder("README"), "README-duplicates");
    }

    #[test]
    fn keys_fold_case_and_normalization() {
        assert_eq!(key("Photo.JPG"), key("photo.jpg"));
        // "é" precomposed (NFC) vs e + combining acute (NFD).
        assert_eq!(key("caf\u{e9}.txt"), key("cafe\u{301}.txt"));
        // Sindhi: ۽ vs its decomposed form is not a thing, but Arabic hamza forms are:
        // آ (U+0622) = ا (U+0627) + ◌ٓ (U+0653) under NFC.
        assert_eq!(key("\u{622}ب.txt"), key("\u{627}\u{653}ب.txt"));
        assert_ne!(key("a.txt"), key("b.txt"));
    }

    #[test]
    fn long_names_are_shortened_on_grapheme_boundaries() {
        // 200 Sindhi letters = 400 UTF-8 bytes: over the macOS limit.
        let stem = "ڄ".repeat(200);
        let name = format!("{stem}.jpg");
        let n = numbered(&name, 7);
        assert!(fits(&n), "{} bytes", n.len());
        assert!(n.ends_with("-07.jpg"));
        assert!(n.starts_with("ڄڄ"));
        // Emoji family = one grapheme of several code points: never split.
        let fam = "👨‍👩‍👧";
        let long = format!("{}.png", fam.repeat(40));
        let d = duplicates_folder(&long);
        assert!(fits(&d) && d.ends_with("-duplicates"));
        assert!(
            d.trim_end_matches("-duplicates")
                .len()
                .is_multiple_of(fam.len())
        );
        // UTF-16 limit binds for astral characters: 4 UTF-8 bytes, 2 UTF-16 units.
        let astral = format!("{}.txt", "𝔸".repeat(60));
        assert!(fits(&numbered(&astral, 1)));
    }

    #[test]
    fn folder_names_are_sanitized() {
        assert_eq!(
            sanitize_folder("Invoices & Receipts", "x"),
            "Invoices & Receipts"
        );
        assert_eq!(sanitize_folder("Bank/Tax", "x"), "Bank-Tax");
        assert_eq!(sanitize_folder("What? Now:", "x"), "What- Now-");
        assert_eq!(sanitize_folder("Trailing. . ", "x"), "Trailing");
        assert_eq!(sanitize_folder(".hidden", "x"), "hidden");
        assert_eq!(sanitize_folder("CON", "x"), "CON_");
        assert_eq!(sanitize_folder("nul.txt", "x"), "nul.txt_");
        assert_eq!(sanitize_folder("  ", "fallback"), "fallback");
        assert_eq!(sanitize_folder("///", "fallback"), "fallback");
        assert_eq!(sanitize_folder("بل ۽ رسيدون", "x"), "بل ۽ رسيدون");
        assert!(fits(&sanitize_folder(&"ب".repeat(300), "x")));
    }
}
