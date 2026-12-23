use anyhow::{Context, Result};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{self, Config, SERVICE_NAMES};

pub fn picture_root() -> Result<PathBuf> {
    let base = dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Pictures")))
        .context("could not resolve Pictures")?;
    Ok(base.join("Wallpapers"))
}

fn state_path() -> Result<PathBuf> {
    let dir = dirs::state_dir()
        .context("could not resolve $HOME/.local/state")?
        .join("caelestia-wallpapers");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("picture-links.txt"))
}

pub fn refresh_picture_links(cfg: &Config) -> Result<()> {
    let root = picture_root()?;
    fs::create_dir_all(&root)?;

    let mut wanted = Vec::new();
    for name in SERVICE_NAMES {
        wanted.push((root.join(name), config::service_dir(name)?));
    }
    for folder in &cfg.folders {
        let source = PathBuf::from(folder);
        if !source.is_dir() {
            eprintln!("Wallpaper folder is missing: {}", source.display());
            continue;
        }
        let Some(name) = source.file_name() else {
            continue;
        };
        let link_name = if SERVICE_NAMES
            .iter()
            .any(|service| OsStr::new(service) == name)
        {
            format!("folder-{}", name.to_string_lossy())
        } else {
            name.to_string_lossy().into_owned()
        };
        let link = root.join(link_name);
        if link == source {
            continue;
        }
        wanted.push((link, source));
    }

    for (link, target) in &wanted {
        ensure_symlink(link, target)?;
    }

    let state = state_path()?;
    let previous = read_lines(&state);
    let current: Vec<String> = wanted
        .iter()
        .map(|(link, _)| link.display().to_string())
        .collect();
    for old in previous {
        if current.iter().any(|path| path == &old) {
            continue;
        }
        let path = PathBuf::from(&old);
        if path
            .symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink())
        {
            let _ = fs::remove_file(path);
        }
    }
    fs::write(&state, current.join("\n"))?;
    Ok(())
}

fn ensure_symlink(link: &Path, target: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(link) {
        if meta.file_type().is_symlink() {
            if fs::read_link(link).is_ok_and(|current| current == target) {
                return Ok(());
            }
            fs::remove_file(link)?;
        } else {
            eprintln!("Not replacing {}: it is not a symlink", link.display());
            return Ok(());
        }
    }
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

fn read_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}
