//! Getting files out of Bowerly into other apps: "Copy file" (the system
//! clipboard) and the drag image for drag-out. Both share the original file;
//! neither moves nor changes it.

use std::io;
use std::path::{Path, PathBuf};

/// Fallback drag picture when a file has no thumbnail yet.
const APP_ICON: &[u8] = include_bytes!("../../icons/64x64.png");
/// Edge of the drag picture, px.
const DRAG_PX: u32 = 96;

/// Puts the files themselves on the clipboard, so pasting in Finder/Explorer,
/// a chat or an email attaches them.
pub fn copy_files(files: &[PathBuf]) -> io::Result<()> {
    use clipboard_rs::{Clipboard, ClipboardContext};
    let ctx = ClipboardContext::new().map_err(|e| io::Error::other(e.to_string()))?;
    let list = files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    ctx.set_files(list)
        .map_err(|e| io::Error::other(e.to_string()))
}

/// A small PNG for the drag: the file's cached thumbnail if there is one,
/// otherwise the app icon. Never decodes the original (a drag must start now).
pub fn drag_picture(cached_thumb: Option<&Path>) -> Vec<u8> {
    let small = cached_thumb.and_then(|p| image::open(p).ok()).map(|img| {
        let mut out = io::Cursor::new(Vec::new());
        img.thumbnail(DRAG_PX, DRAG_PX)
            .write_to(&mut out, image::ImageFormat::Png)
            .map(|_| out.into_inner())
    });
    match small {
        Some(Ok(png)) => png,
        _ => APP_ICON.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_picture_falls_back_to_the_icon() {
        assert_eq!(drag_picture(None), APP_ICON);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.jpg");
        image::RgbImage::from_pixel(300, 200, image::Rgb([200, 10, 10]))
            .save(&p)
            .unwrap();
        let png = drag_picture(Some(&p));
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!(img.width(), DRAG_PX);
    }
}
