//! Thumbnails, cached on disk as JPEG and served to the WebView through the
//! asset protocol (scoped to the cache folder only: originals are never
//! exposed to the WebView).
//!
//! Decoders: the `image` crate for common raster formats; on macOS, QuickLook
//! (`qlmanage`) for everything else it can render (HEIC, RAW, PDF, video,
//! Office files). Elsewhere those get a type icon in the UI.

use image::{DynamicImage, ImageDecoder, ImageReader};
use std::io;
use std::path::{Path, PathBuf};

/// Sizes the UI asks for: grid tiles and the preview.
pub const SIZES: &[u32] = &[256, 512, 1600];

const RASTER: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "webp", "gif", "bmp", "tif", "tiff",
];

/// Cache file name: changes whenever the file does (size/mtime) or the size asked for.
pub fn cache_key(path: &Path, size: u64, mtime_ms: i64, max: u32) -> String {
    let mut h = blake3::Hasher::new();
    h.update(path.to_string_lossy().as_bytes());
    h.update(&size.to_le_bytes());
    h.update(&mtime_ms.to_le_bytes());
    h.update(&max.to_le_bytes());
    let hex = h.finalize().to_hex();
    format!("{}.jpg", &hex[..32])
}

/// The thumbnail already in the cache, if any (never renders one).
pub fn cached(cache_dir: &Path, path: &Path, max: u32) -> Option<PathBuf> {
    let max = *SIZES
        .iter()
        .find(|s| **s >= max)
        .unwrap_or(&SIZES[SIZES.len() - 1]);
    let meta = std::fs::metadata(path).ok()?;
    let mtime = crate::core::fsops::mtime_ms(&meta).unwrap_or(0);
    Some(cache_dir.join(cache_key(path, meta.len(), mtime, max))).filter(|p| p.is_file())
}

/// Returns the cached thumbnail for `path`, making it first if needed.
/// `Ok(None)`: no thumbnail possible for this type (the UI shows an icon).
pub fn get_or_make(cache_dir: &Path, path: &Path, max: u32) -> io::Result<Option<PathBuf>> {
    let max = *SIZES
        .iter()
        .find(|s| **s >= max)
        .unwrap_or(&SIZES[SIZES.len() - 1]);
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "not a file"));
    }
    let mtime = crate::core::fsops::mtime_ms(&meta).unwrap_or(0);
    let out = cache_dir.join(cache_key(path, meta.len(), mtime, max));
    if out.is_file() {
        return Ok(Some(out));
    }
    let Some(img) = render(path, max)? else {
        return Ok(None);
    };
    let tmp = out.with_extension(format!("{}.tmp", std::process::id()));
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 82);
        img.to_rgb8()
            .write_with_encoder(enc)
            .map_err(io::Error::other)?;
    }
    std::fs::rename(&tmp, &out)?;
    Ok(Some(out))
}

pub fn render(path: &Path, max: u32) -> io::Result<Option<DynamicImage>> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if RASTER.contains(&ext.as_str())
        && let Ok(img) = decode_oriented(path)
    {
        return Ok(Some(img.thumbnail(max, max)));
    }
    os_thumbnail(path, max)
}

/// Decodes with the EXIF orientation applied (phone photos are often stored sideways).
pub fn decode_oriented(path: &Path) -> io::Result<DynamicImage> {
    let mut dec = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()
        .map_err(io::Error::other)?;
    let orientation = dec.orientation().map_err(io::Error::other)?;
    let mut img = DynamicImage::from_decoder(dec).map_err(io::Error::other)?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// Types QuickLook renders well (others can make `qlmanage` hang).
#[cfg(target_os = "macos")]
const QUICKLOOK: &[&str] = &[
    "heic", "heif", "avif", "jpg", "jpeg", "png", "webp", "gif", "tif", "tiff", "bmp", "cr2",
    "cr3", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "dng", "pef", "srw", "3fr",
    "iiq", "psd", "svg", "pdf", "mp4", "mov", "m4v", "avi", "mkv", "webm", "3gp", "mts", "m2ts",
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pages", "numbers", "key",
];

/// A stuck QuickLook render is killed after this long.
#[cfg(target_os = "macos")]
const QUICKLOOK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

#[cfg(target_os = "macos")]
fn os_thumbnail(path: &Path, max: u32) -> io::Result<Option<DynamicImage>> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !QUICKLOOK.contains(&ext.as_str()) {
        return Ok(None);
    }
    // `qlmanage -t` writes "<file name>.png" into the output folder.
    let tmp = tempdir()?;
    let mut child = std::process::Command::new("/usr/bin/qlmanage")
        .args(["-t", "-s", &max.to_string(), "-o"])
        .arg(&tmp)
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let started = std::time::Instant::now();
    let ok = loop {
        match child.try_wait()? {
            Some(s) => break s.success(),
            None if started.elapsed() > QUICKLOOK_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            None => std::thread::sleep(std::time::Duration::from_millis(25)),
        }
    };
    let produced = path
        .file_name()
        .map(|n| tmp.join(format!("{}.png", n.to_string_lossy())));
    let img = match produced {
        Some(p) if ok && p.is_file() => image::open(&p).ok(),
        _ => None,
    };
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(img.map(|i| i.thumbnail(max, max)))
}

#[cfg(not(target_os = "macos"))]
fn os_thumbnail(_: &Path, _: u32) -> io::Result<Option<DynamicImage>> {
    Ok(None)
}

#[cfg(target_os = "macos")]
fn tempdir() -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("bowerly-ql-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir)?;
    Ok(dir)
}

/// Deletes every cached thumbnail. Returns how many files were removed.
pub fn clear(cache_dir: &Path) -> io::Result<u64> {
    let mut n = 0;
    for e in std::fs::read_dir(cache_dir)? {
        let p = e?.path();
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_and_reuses_a_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("thumbs");
        std::fs::create_dir(&cache).unwrap();
        let src = dir.path().join("big.png");
        image::RgbImage::from_pixel(2000, 1000, image::Rgb([10, 20, 30]))
            .save(&src)
            .unwrap();

        let a = get_or_make(&cache, &src, 200).unwrap().unwrap();
        let (w, h) = image::image_dimensions(&a).unwrap();
        assert_eq!((w, h), (256, 128));
        let b = get_or_make(&cache, &src, 256).unwrap().unwrap();
        assert_eq!(a, b);
        assert_eq!(clear(&cache).unwrap(), 1);
    }

    #[test]
    fn unknown_types_have_no_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("notes.xyz");
        std::fs::write(&src, b"hello").unwrap();
        assert!(get_or_make(dir.path(), &src, 256).unwrap().is_none());
    }
}
