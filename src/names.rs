//! Turning file names sent by a phone into names that are safe to create on disk.

use std::path::{Path, PathBuf};

/// Windows limits a name to 255 UTF-16 units and Linux to 255 bytes. Staying below that leaves
/// room for the " (2)" and ".part" suffixes.
const MAX_NAME_BYTES: usize = 200;

/// Device names that Windows reserves in every folder, with any extension.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Returns a plain file name: no folders, no characters that Windows forbids, never empty.
pub fn sanitize(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();

    let cleaned: String = last
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() || is_bidi_control(c) => '_',
            c => c,
        })
        .collect();

    // Windows silently drops trailing dots and spaces, so "a.txt." would become another file.
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return "file".to_owned();
    }

    let (stem, _) = split_extension(trimmed);
    let base = stem.split('.').next().unwrap_or(stem).trim_end();
    let name = if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(base)) {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    };

    shorten(&name)
}

/// Characters that reorder text and can make "exe.jpg" out of "gpj.exe".
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Splits "photo.jpg" into ("photo", ".jpg"). A leading dot does not start an extension.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(dot) => name.split_at(dot),
    }
}

fn shorten(name: &str) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name.to_owned();
    }
    let (stem, extension) = split_extension(name);
    let (stem, extension) = if extension.len() > 20 {
        (name, "")
    } else {
        (stem, extension)
    };
    let mut end = MAX_NAME_BYTES - extension.len();
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", stem[..end].trim_end_matches(['.', ' ']))
}

/// The path to try on a given attempt: "photo.jpg", then "photo (2).jpg", "photo (3).jpg"…
pub fn numbered(folder: &Path, name: &str, attempt: u32) -> PathBuf {
    if attempt <= 1 {
        return folder.join(name);
    }
    let (stem, extension) = split_extension(name);
    folder.join(format!("{stem} ({attempt}){extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_ordinary_names() {
        for name in [
            "photo.jpg",
            "Отчёт за май.pdf",
            "archive.tar.gz",
            ".gitignore",
            "日本.txt",
        ] {
            assert_eq!(sanitize(name), name);
        }
    }

    #[test]
    fn drops_folders() {
        assert_eq!(sanitize("../../etc/passwd"), "passwd");
        assert_eq!(sanitize(r"..\..\Windows\win.ini"), "win.ini");
        assert_eq!(sanitize(r"C:\boot.ini"), "boot.ini");
    }

    #[test]
    fn never_returns_special_or_empty_names() {
        for name in ["", ".", "..", "...", "   ", "folder/", r"a\..", "/"] {
            assert_eq!(sanitize(name), "file", "input: {name:?}");
        }
    }

    #[test]
    fn replaces_forbidden_characters() {
        assert_eq!(sanitize("a<b>c:d\"e|f?g*h.txt"), "a_b_c_d_e_f_g_h.txt");
        assert_eq!(sanitize("line\nbreak\0.txt"), "line_break_.txt");
        // A colon would otherwise write to a hidden NTFS stream.
        assert_eq!(sanitize("notes.txt:hidden"), "notes.txt_hidden");
        assert_eq!(sanitize("photo\u{202E}gpj.exe"), "photo_gpj.exe");
    }

    #[test]
    fn trims_what_windows_would_drop() {
        assert_eq!(sanitize("report.pdf. . "), "report.pdf");
    }

    #[test]
    fn avoids_reserved_device_names() {
        assert_eq!(sanitize("CON"), "_CON");
        assert_eq!(sanitize("nul.txt"), "_nul.txt");
        assert_eq!(sanitize("com1.tar.gz"), "_com1.tar.gz");
        assert_eq!(sanitize("console.txt"), "console.txt");
    }

    #[test]
    fn shortens_long_names_and_keeps_the_extension() {
        let name = sanitize(&format!("{}.jpeg", "ы".repeat(400)));
        assert!(name.len() <= MAX_NAME_BYTES);
        assert!(name.ends_with("ы.jpeg"));

        let odd = sanitize(&format!("a.{}", "b".repeat(400)));
        assert!(odd.len() <= MAX_NAME_BYTES);
    }

    #[test]
    fn numbers_repeated_names() {
        let folder = Path::new("in");
        assert_eq!(numbered(folder, "a.jpg", 1), folder.join("a.jpg"));
        assert_eq!(numbered(folder, "a.jpg", 2), folder.join("a (2).jpg"));
        assert_eq!(numbered(folder, ".env", 3), folder.join(".env (3)"));
    }
}
