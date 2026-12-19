use std::path::PathBuf;

/// Well-known locations inside the OS app-data directory.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
    /// Showcase thumbnail cache (the only folder the asset protocol serves).
    pub thumbs_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: PathBuf) -> std::io::Result<Self> {
        let models_dir = data_dir.join("models");
        std::fs::create_dir_all(&models_dir)?;
        let thumbs_dir = data_dir.join("thumbs");
        std::fs::create_dir_all(&thumbs_dir)?;
        Ok(Self {
            data_dir,
            models_dir,
            thumbs_dir,
        })
    }
}
