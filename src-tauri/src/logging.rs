//! Log hygiene. File names and paths are personal data, so they are kept out
//! of the log files unless the user turns on "Log file paths" (Settings →
//! Privacy) to troubleshoot. Extracted file text and model output never go to
//! the log at all: log an error's kind, not its payload.

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static LOG_PATHS: AtomicBool = AtomicBool::new(false);

pub fn set_log_paths(on: bool) {
    LOG_PATHS.store(on, Ordering::Relaxed);
}

pub fn log_paths() -> bool {
    LOG_PATHS.load(Ordering::Relaxed)
}

/// A path or file name for a log line: shown only when path logging is on,
/// otherwise just its extension ("[hidden .pdf]") so logs stay useful.
pub struct Shown<'a>(&'a str);

pub fn path<P: AsRef<Path> + ?Sized>(p: &P) -> Shown<'_> {
    Shown(p.as_ref().to_str().unwrap_or("[non-UTF-8 path]"))
}

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if log_paths() {
            return f.write_str(self.0);
        }
        let name = self.0.rsplit(['/', '\\']).next().unwrap_or("");
        match crate::classify::kind::extension(name) {
            Some(ext) if ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric()) => {
                write!(f, "[hidden .{ext}]")
            }
            _ => f.write_str("[hidden]"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_unless_enabled() {
        set_log_paths(false);
        assert_eq!(
            path("/Users/me/Secret Plans.pdf").to_string(),
            "[hidden .pdf]"
        );
        assert_eq!(path("C:\\x\\notes").to_string(), "[hidden]");
        set_log_paths(true);
        assert_eq!(path("/Users/me/a.pdf").to_string(), "/Users/me/a.pdf");
        set_log_paths(false);
    }
}
