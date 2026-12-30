use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_DIR: &str = "hypr-wallpaper";
const LEGACY_DIR: &str = "caelestia-wallpapers";
const DB_FILE: &str = "hypr-wallpaper.db";
const LEGACY_DB_FILE: &str = "caelestia-wallpapers.db";

pub fn app_dir(parent: &Path) -> Result<PathBuf> {
    let next = parent.join(APP_DIR);
    let legacy = parent.join(LEGACY_DIR);
    if !next.exists() && legacy.exists() {
        fs::rename(&legacy, &next).with_context(|| {
            format!(
                "could not rename {} to {}",
                legacy.display(),
                next.display()
            )
        })?;
    }
    fs::create_dir_all(&next)?;
    Ok(next)
}

pub fn database_file(directory: &Path) -> Result<PathBuf> {
    let current = directory.join(DB_FILE);
    let legacy = directory.join(LEGACY_DB_FILE);
    if !current.exists() && legacy.exists() {
        for suffix in ["", "-wal", "-shm"] {
            let from = directory.join(format!("{LEGACY_DB_FILE}{suffix}"));
            let to = directory.join(format!("{DB_FILE}{suffix}"));
            if from.exists() {
                fs::rename(&from, &to).with_context(|| {
                    format!("could not rename {} to {}", from.display(), to.display())
                })?;
            }
        }
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_directory_and_database_are_renamed_once() {
        let root = std::env::temp_dir().join(format!(
            "hypr-wallpaper-paths-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        let parent = root.join("parent");
        let legacy = parent.join(LEGACY_DIR);
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("config.json"), "{}").unwrap();
        fs::write(legacy.join(LEGACY_DB_FILE), "sqlite").unwrap();

        let directory = app_dir(&parent).unwrap();
        assert_eq!(directory, parent.join(APP_DIR));
        assert!(directory.join("config.json").is_file());
        assert!(!legacy.exists());
        assert_eq!(app_dir(&parent).unwrap(), directory);

        let database = database_file(&directory).unwrap();
        assert_eq!(database, directory.join(DB_FILE));
        assert!(database.is_file());
        assert!(!directory.join(LEGACY_DB_FILE).exists());
        assert_eq!(database_file(&directory).unwrap(), database);
        let _ = fs::remove_dir_all(&root);
    }
}
