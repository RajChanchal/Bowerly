//! Screenshot signals. These are only HINTS for the vision model (it makes
//! the call): a photo of a receipt is still a photo, and a cropped
//! screenshot may match none of these.

use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signals {
    /// macOS `kMDItemIsScreenCapture` (set by the system screenshot tool).
    pub os_flag: bool,
    pub name_match: bool,
    /// Dimensions match a phone/tablet/computer screen.
    pub screen_size: bool,
    /// Camera make/model from EXIF, e.g. "Apple iPhone 15".
    pub camera: Option<String>,
}

impl Signals {
    pub fn likely_screenshot(&self) -> bool {
        self.camera.is_none() && (self.os_flag || self.name_match || self.screen_size)
    }

    /// English hints for the prompt (prompts are always English).
    pub fn hints(&self) -> Vec<String> {
        let mut h = Vec::new();
        if self.os_flag {
            h.push("The operating system marked this file as a screenshot.".to_string());
        }
        if self.name_match {
            h.push("The file name looks like a screenshot's.".to_string());
        }
        if self.screen_size {
            h.push("Its size matches a phone or computer screen.".to_string());
        }
        if let Some(cam) = &self.camera {
            h.push(format!(
                "It has camera information ({cam}), so it is probably a photo."
            ));
        }
        h
    }
}

/// Names screenshot tools give files, lowercased. Covers the common OS
/// defaults in several languages plus popular tools.
const NAME_PATTERNS: &[&str] = &[
    "screenshot",
    "screen shot",
    "screen_shot",
    "screen-shot",
    "screencapture",
    "screen capture",
    "bildschirmfoto",
    "capture d’écran",
    "capture d'écran",
    "captura de pantalla",
    "captura de ecrã",
    "captura de tela",
    "schermata",
    "schermafbeelding",
    "skärmavbild",
    "zrzut ekranu",
    "снимок экрана",
    "スクリーンショット",
    "截屏",
    "屏幕截图",
    "螢幕截圖",
    "스크린샷",
    "ekran görüntüsü",
    "لقطة شاشة",
    "اسڪرين شاٽ",
    "اسکرین شاٹ",
    "cleanshot",
    "snip",
    "simulator screen",
    "zrzut",
];

pub fn name_looks_like_screenshot(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    NAME_PATTERNS.iter().any(|p| lower.contains(p))
}

/// Common native screen resolutions (portrait short×long). Camera sensors
/// don't produce these exact sizes.
const SCREENS: &[(u32, u32)] = &[
    // iPhone
    (640, 1136),
    (750, 1334),
    (828, 1792),
    (1080, 1920),
    (1125, 2436),
    (1170, 2532),
    (1179, 2556),
    (1206, 2622),
    (1242, 2208),
    (1242, 2688),
    (1284, 2778),
    (1290, 2796),
    (1320, 2868),
    // Android (common)
    (720, 1280),
    (720, 1600),
    (1080, 2160),
    (1080, 2220),
    (1080, 2280),
    (1080, 2340),
    (1080, 2400),
    (1080, 2412),
    (1440, 2560),
    (1440, 2960),
    (1440, 3040),
    (1440, 3088),
    (1440, 3120),
    (1440, 3200),
    // iPad
    (1536, 2048),
    (1620, 2160),
    (1640, 2360),
    (1668, 2224),
    (1668, 2388),
    (1488, 2266),
    (2048, 2732),
    (2064, 2752),
    // Desktop/laptop
    (768, 1366),
    (800, 1280),
    (864, 1536),
    (900, 1440),
    (900, 1600),
    (1050, 1680),
    (1080, 1920),
    (1200, 1920),
    (1440, 2560),
    (1600, 2560),
    (1664, 2496),
    (1800, 2880),
    (1824, 2736),
    (1912, 2940),
    (1964, 3024),
    (2160, 3840),
    (2234, 3456),
    (1504, 2256),
    (1080, 2560),
    (1440, 3440),
];

pub fn dims_look_like_screen(w: u32, h: u32) -> bool {
    let (s, l) = (w.min(h), w.max(h));
    if s == 0 {
        return false;
    }
    if SCREENS.contains(&(s, l)) {
        return true;
    }
    // Tall phone aspect (≈19.5:9 or longer) at screen resolution: cameras never shoot this.
    let ratio = s as f32 / l as f32;
    l >= 1500 && ratio < 0.5
}

/// Parses the `com.apple.metadata:kMDItemIsScreenCapture` xattr (a binary plist bool).
pub fn parse_os_flag(raw: &[u8]) -> bool {
    // bplist00 header, then the single object: 0x09 = true, 0x08 = false.
    raw.len() > 8 && raw.starts_with(b"bplist00") && raw[8] == 0x09
}

#[cfg(target_os = "macos")]
pub fn read_os_flag(path: &std::path::Path) -> bool {
    xattr::get(path, "com.apple.metadata:kMDItemIsScreenCapture")
        .ok()
        .flatten()
        .is_some_and(|v| parse_os_flag(&v))
}

#[cfg(not(target_os = "macos"))]
pub fn read_os_flag(_path: &std::path::Path) -> bool {
    false
}

/// Camera make/model from EXIF, if any. Reads only the file header.
pub fn read_camera(path: &std::path::Path) -> Option<String> {
    let f = std::fs::File::open(path).ok()?;
    let exif = exif::Reader::new()
        .read_from_container(&mut std::io::BufReader::new(f))
        .ok()?;
    let field = |tag| {
        exif.get_field(tag, exif::In::PRIMARY)
            .map(|f| {
                f.display_value()
                    .to_string()
                    .trim_matches('"')
                    .trim()
                    .to_string()
            })
            .filter(|s| !s.is_empty())
    };
    let make = field(exif::Tag::Make);
    let model = field(exif::Tag::Model);
    match (make, model) {
        (Some(make), Some(model)) if model.starts_with(&make) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(name_looks_like_screenshot(
            "Screenshot 2026-12-01 at 10.22.31.png"
        ));
        assert!(name_looks_like_screenshot("Screen Shot 2019-01-01.png"));
        assert!(name_looks_like_screenshot(
            "Screenshot_20261201-102233_WhatsApp.jpg"
        ));
        assert!(name_looks_like_screenshot("Bildschirmfoto 2026-01-01.png"));
        assert!(name_looks_like_screenshot("اسڪرين شاٽ 1.png"));
        assert!(!name_looks_like_screenshot("IMG_1234.HEIC"));
        assert!(!name_looks_like_screenshot("beach.jpg"));
    }

    #[test]
    fn dims() {
        assert!(dims_look_like_screen(1179, 2556)); // iPhone 15
        assert!(dims_look_like_screen(2556, 1179)); // landscape
        assert!(dims_look_like_screen(3456, 2234)); // MBP 16"
        assert!(dims_look_like_screen(1000, 2200)); // tall, cropped status bar
        assert!(!dims_look_like_screen(4032, 3024)); // iPhone camera 4:3
        assert!(!dims_look_like_screen(6000, 4000)); // DSLR 3:2
        assert!(!dims_look_like_screen(0, 100));
    }

    #[test]
    fn os_flag_plist() {
        let t = b"bplist00\x09\x08\x00\x00\x00\x00\x00\x00\x01\x01";
        let f = b"bplist00\x08\x08\x00\x00\x00\x00\x00\x00\x01\x01";
        assert!(parse_os_flag(t));
        assert!(!parse_os_flag(f));
        assert!(!parse_os_flag(b"junk"));
    }

    #[test]
    fn camera_overrides_likelihood_and_hints_are_english() {
        let s = Signals {
            screen_size: true,
            camera: Some("Apple iPhone 15".into()),
            ..Default::default()
        };
        assert!(!s.likely_screenshot());
        assert!(s.hints().iter().any(|h| h.contains("probably a photo")));
        let s = Signals {
            os_flag: true,
            ..Default::default()
        };
        assert!(s.likely_screenshot());
    }
}
