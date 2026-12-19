use anyhow::{Context, Result};
use directories::BaseDirs;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub db_file: PathBuf,
    pub auth_file: PathBuf,
    pub audio_cache_dir: PathBuf,
    pub thumb_cache_dir: PathBuf,
    pub default_offline_dir: PathBuf,
    pub bin_dir: PathBuf,
}

impl AppPaths {
    pub fn init() -> Result<Self> {
        let base = BaseDirs::new().context("Could not determine user LocalAppData directory")?;
        let root = base.data_local_dir().join("RustyYTMusic");
        Self::from_root(root)
    }

    pub fn from_root(root: PathBuf) -> Result<Self> {
        let paths = Self {
            db_file: root.join("library.db"),
            auth_file: root.join("auth.dpapi"),
            audio_cache_dir: root.join("cache").join("audio"),
            thumb_cache_dir: root.join("cache").join("thumbs"),
            default_offline_dir: root.join("offline"),
            bin_dir: root.join("bin"),
            root,
        };
        fs::create_dir_all(&paths.root)?;
        fs::create_dir_all(&paths.audio_cache_dir)?;
        fs::create_dir_all(&paths.thumb_cache_dir)?;
        fs::create_dir_all(&paths.default_offline_dir)?;
        fs::create_dir_all(&paths.bin_dir)?;
        Ok(paths)
    }

    pub fn yt_dlp_path(&self) -> PathBuf {
        self.bin_dir.join("yt-dlp.exe")
    }
}
