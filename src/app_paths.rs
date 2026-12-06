use anyhow::{Context, Result};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn portable_directory() -> Option<&'static Path> {
    static DIRECTORY: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIRECTORY
        .get_or_init(|| {
            let executable = std::env::current_exe().ok()?;
            let directory = executable.parent()?;
            directory
                .join("portable.ini")
                .is_file()
                .then(|| directory.to_path_buf())
        })
        .as_deref()
}

pub fn data_directory() -> Result<PathBuf> {
    let directory = if let Some(directory) = portable_directory() {
        directory.join("data")
    } else {
        dirs::config_dir()
            .context("Failed to find the user configuration directory")?
            .join(crate::APP_ID)
    };
    fs::create_dir_all(&directory).context("Failed to create the application data directory")?;
    Ok(directory)
}

pub fn instance_name() -> String {
    let Some(directory) = portable_directory() else {
        return crate::APP_ID.to_owned();
    };
    let mut hasher = DefaultHasher::new();
    directory.hash(&mut hasher);
    format!("{}-portable-{:016x}", crate::APP_ID, hasher.finish())
}
