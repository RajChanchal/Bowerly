//! Broad file kinds, decided by extension only (fast, no I/O).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileKind {
    Image,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Video,
    Audio,
    Archive,
    Code,
    Font,
    Installer,
    Other,
}

impl FileKind {
    /// Kinds whose content is read by the model (vision or extracted text).
    pub fn uses_ai(self) -> bool {
        matches!(
            self,
            Self::Image | Self::Pdf | Self::Document | Self::Spreadsheet | Self::Presentation
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Document => "document",
            Self::Spreadsheet => "spreadsheet",
            Self::Presentation => "presentation",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Archive => "archive",
            Self::Code => "code",
            Self::Font => "font",
            Self::Installer => "installer",
            Self::Other => "other",
        }
    }
}

/// Lowercased extension after the last dot; `None` for dotfiles and names without one.
pub fn extension(file_name: &str) -> Option<String> {
    let (stem, ext) = file_name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_lowercase())
}

pub fn kind_from_ext(ext: Option<&str>) -> FileKind {
    use FileKind::*;
    let Some(ext) = ext else { return Other };
    match ext {
        "jpg" | "jpeg" | "jpe" | "png" | "webp" | "gif" | "heic" | "heif" | "bmp" | "tif"
        | "tiff" | "avif" => Image,
        "pdf" => Pdf,
        "doc" | "docx" | "odt" | "rtf" | "txt" | "text" | "md" | "markdown" | "pages" | "wpd" => {
            Document
        }
        "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" | "tsv" | "numbers" => Spreadsheet,
        "ppt" | "pptx" | "odp" | "key" => Presentation,
        "mp4" | "mov" | "m4v" | "avi" | "mkv" | "webm" | "wmv" | "flv" | "3gp" | "mpg" | "mpeg"
        | "mts" | "m2ts" => Video,
        "mp3" | "m4a" | "wav" | "flac" | "aac" | "ogg" | "oga" | "opus" | "wma" | "aiff"
        | "aif" | "amr" | "mid" | "midi" => Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz" | "cab" => {
            Archive
        }
        "dmg" | "pkg" | "mpkg" | "exe" | "msi" | "msix" | "appx" | "deb" | "rpm" | "apk"
        | "aab" | "appimage" | "iso" => Installer,
        "ttf" | "otf" | "woff" | "woff2" | "ttc" | "fon" => Font,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "py" | "java" | "kt" | "c" | "h"
        | "cpp" | "cc" | "hpp" | "cs" | "go" | "rb" | "php" | "swift" | "m" | "sh" | "zsh"
        | "ps1" | "bat" | "cmd" | "html" | "htm" | "css" | "scss" | "json" | "yaml" | "yml"
        | "toml" | "xml" | "sql" | "ipynb" | "vue" | "svelte" | "lua" | "r" | "dart" | "ini" => {
            Code
        }
        _ => Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions() {
        assert_eq!(extension("Photo.JPG").as_deref(), Some("jpg"));
        assert_eq!(extension("archive.tar.gz").as_deref(), Some("gz"));
        assert_eq!(extension(".env"), None);
        assert_eq!(extension("README"), None);
        assert_eq!(extension("trailing."), None);
        assert_eq!(extension("رسيد.PDF").as_deref(), Some("pdf"));
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_from_ext(Some("heic")), FileKind::Image);
        assert_eq!(kind_from_ext(Some("csv")), FileKind::Spreadsheet);
        assert_eq!(kind_from_ext(Some("dmg")), FileKind::Installer);
        assert_eq!(kind_from_ext(Some("weird")), FileKind::Other);
        assert_eq!(kind_from_ext(None), FileKind::Other);
        assert!(FileKind::Pdf.uses_ai() && !FileKind::Video.uses_ai());
    }
}
