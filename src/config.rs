use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SERVICE_NAMES: &[&str] = &["unsplash", "pexels", "pixabay", "wallhaven"];
pub const DEFAULT_WALLPAPER_COMMAND: &str = "caelestia wallpaper --file {path}";

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(default = "default_frequency")]
    pub frequency_secs: u64,
    #[serde(default)]
    pub terms: Vec<String>,
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default = "default_wallpaper_command")]
    pub wallpaper_command: String,
    #[serde(default = "default_min_aspect")]
    pub min_aspect: f32,
    #[serde(default = "default_min_width")]
    pub min_width: u32,
    #[serde(default = "default_min_height")]
    pub min_height: u32,
    #[serde(default)]
    pub unsplash_api_key: Option<String>,
    #[serde(default)]
    pub pexels_api_key: Option<String>,
    #[serde(default)]
    pub pixabay_api_key: Option<String>,
    #[serde(default)]
    pub wallhaven_api_key: Option<String>,
    #[serde(default = "default_wallhaven_ratios")]
    pub wallhaven_ratios: Vec<String>,
}

fn default_frequency() -> u64 {
    30 * 60
}

fn default_wallpaper_command() -> String {
    DEFAULT_WALLPAPER_COMMAND.to_owned()
}

fn default_min_aspect() -> f32 {
    1.5
}

fn default_min_width() -> u32 {
    1920
}

fn default_min_height() -> u32 {
    1080
}

fn default_wallhaven_ratios() -> Vec<String> {
    vec!["16x9".to_owned()]
}

impl Default for Config {
    fn default() -> Self {
        Self {
            frequency_secs: default_frequency(),
            terms: Vec::new(),
            folders: Vec::new(),
            wallpaper_command: default_wallpaper_command(),
            min_aspect: default_min_aspect(),
            min_width: default_min_width(),
            min_height: default_min_height(),
            unsplash_api_key: None,
            pexels_api_key: None,
            pixabay_api_key: None,
            wallhaven_api_key: None,
            wallhaven_ratios: default_wallhaven_ratios(),
        }
    }
}

fn base_dir() -> Result<PathBuf> {
    let dir = dirs::config_dir()
        .context("could not resolve $HOME/.config")?
        .join("caelestia-wallpapers");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn config_path() -> Result<PathBuf> {
    Ok(base_dir()?.join("config.json"))
}

pub fn service_dir(service: &str) -> Result<PathBuf> {
    let dir = base_dir()?.join(service);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn load() -> Result<Config> {
    let path = config_path()?;
    if !path.exists() {
        let cfg = Config::default();
        save(&cfg)?;
        return Ok(cfg);
    }
    let text = std::fs::read_to_string(&path)?;
    serde_json::from_str(&text).context("failed to parse config.json")
}

pub fn save(cfg: &Config) -> Result<()> {
    let path = config_path()?;
    let text = serde_json::to_string_pretty(cfg)?;
    std::fs::write(path, text)?;
    Ok(())
}

pub fn configured_key(key: &Option<String>) -> Option<&str> {
    key.as_deref().filter(|value| !value.is_empty())
}

pub fn set_provider_key(cfg: &mut Config, provider: &str, key: Option<String>) -> bool {
    let slot = match provider {
        "unsplash" => &mut cfg.unsplash_api_key,
        "pexels" => &mut cfg.pexels_api_key,
        "pixabay" => &mut cfg.pixabay_api_key,
        "wallhaven" => &mut cfg.wallhaven_api_key,
        _ => return false,
    };
    *slot = key.filter(|value| !value.is_empty());
    true
}

pub fn path_is_in_folder(path: &Path, cfg: &Config) -> bool {
    cfg.folders.iter().any(|folder| path.starts_with(folder))
}

pub fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        dirs::home_dir()
            .map(|home| home.join(rest))
            .unwrap_or_else(|| PathBuf::from(path))
    } else if path == "~" {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from(path))
    } else {
        PathBuf::from(path)
    }
}
