use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use crate::config::{self, Config, SERVICE_NAMES};
use crate::db;
use crate::frame;
use crate::menu;
use crate::metadata::WallpaperMetadata;

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

pub fn set_wallpaper(path: &Path, cfg: &Config) -> Result<()> {
    let term = db::search_term_for_path(path)?;
    if term
        .as_deref()
        .is_some_and(|term| !db::term_is_wanted(term, &cfg.terms))
    {
        bail!(
            "skipped wallpaper from a search term that is no longer configured: {}",
            path.display()
        );
    }
    let shown = crate::overlay::render_labelled(path).unwrap_or_else(|error| {
        eprintln!("Failed to label wallpaper: {error}");
        path.to_path_buf()
    });
    crate::hyprpaper::apply_wallpaper(&shown)?;
    remember_current(path)?;
    Ok(())
}

pub fn dismiss_wallpaper(path: &Path, cfg: &Config) -> Result<()> {
    if config::path_is_in_folder(path, cfg) {
        db::hide_local_wallpaper(path)?;
        println!("Hid wallpaper: {}", path.display());
    } else {
        db::delete_cached_wallpaper(path)?;
        println!("Deleted wallpaper: {}", path.display());
    }
    Ok(())
}

pub fn pick_random(cfg: &Config) -> Result<PathBuf> {
    let images = available_images(cfg);
    if images.is_empty() {
        bail!("No wallpapers available. Add a folder or search terms, then run `hyprwps init`.");
    }
    let index = (SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .context("system time error")?
        .subsec_nanos() as usize)
        % images.len();
    Ok(images[index].clone())
}

pub fn pool_is_empty(cfg: &Config) -> bool {
    available_images(cfg).is_empty()
}

fn available_images(cfg: &Config) -> Vec<PathBuf> {
    let hidden = db::hidden_paths().unwrap_or_else(|error| {
        eprintln!("Failed to read wallpaper database: {error}");
        Default::default()
    });
    let terms = db::search_terms_by_path().unwrap_or_else(|error| {
        eprintln!("Failed to read wallpaper search terms: {error}");
        Default::default()
    });
    let mut images = Vec::new();
    for name in SERVICE_NAMES {
        let Ok(dir) = config::service_dir(name) else {
            continue;
        };
        collect_images(&dir, false, true, &hidden, &terms, cfg, &mut images);
    }
    for folder in &cfg.folders {
        collect_images(
            Path::new(folder),
            true,
            false,
            &hidden,
            &terms,
            cfg,
            &mut images,
        );
    }
    images
}

fn collect_images(
    dir: &Path,
    recursive: bool,
    remove_hidden: bool,
    hidden: &std::collections::HashSet<PathBuf>,
    terms: &std::collections::HashMap<PathBuf, String>,
    cfg: &Config,
    images: &mut Vec<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if recursive
                && !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            {
                collect_images(&path, true, remove_hidden, hidden, terms, cfg, images);
            }
            continue;
        }
        if !is_image(&path) {
            continue;
        }
        if hidden.contains(&path) {
            if remove_hidden {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        if terms
            .get(&path)
            .is_some_and(|term| !db::term_is_wanted(term, &cfg.terms))
        {
            continue;
        }
        if file_meets_frame(&path, cfg) {
            images.push(path);
        }
    }
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(ext))
        })
}

fn file_meets_frame(path: &Path, cfg: &Config) -> bool {
    match image::image_dimensions(path) {
        Ok((width, height)) => {
            frame::meets_frame(width, height, cfg.min_width, cfg.min_height, cfg.min_aspect)
        }
        Err(error) => {
            eprintln!("Failed to read {}: {error}", path.display());
            false
        }
    }
}

pub enum InfoAction {
    None,
    Delete,
    BlockPhotographer(String),
}

pub fn show_info_dialog(path: &Path, cfg: &Config) -> Result<InfoAction> {
    let record = db::find_by_path(path).ok().flatten();
    let photographer = record
        .as_ref()
        .and_then(|record| record.photographer.clone())
        .filter(|name| !name.trim().is_empty());
    let local_file = config::path_is_in_folder(path, cfg);
    let message = info_text(path, record.as_ref(), local_file)?;
    let dismiss_label = if local_file {
        "Hide wallpaper"
    } else {
        "Delete wallpaper"
    };
    let mut items = message
        .lines()
        .filter(|line| !line.is_empty())
        .map(menu::note_item)
        .collect::<Vec<_>>();
    items.push(menu::action_item("delete", dismiss_label));
    if let Some(name) = &photographer {
        items.push(menu::note_item(format!(
            "Block photographer hides all work by {name}. Undo it from the menu or with `hyprwps unblock`."
        )));
        items.push(menu::action_item("block", "Block photographer"));
    }
    items.push(menu::action_item("close", "Close"));
    let choice = match menu::show("Wallpaper Info", items) {
        Ok(choice) => choice,
        Err(error) => {
            eprintln!("Wallpaper menu failed: {error}");
            announce("Wallpaper", &message)?;
            return Ok(InfoAction::None);
        }
    };
    Ok(match choice.as_str() {
        "delete" => InfoAction::Delete,
        "block" => photographer
            .map(InfoAction::BlockPhotographer)
            .unwrap_or(InfoAction::None),
        _ => InfoAction::None,
    })
}

pub fn show_terms(terms: &[String]) -> Result<()> {
    let message = terms_text(terms);
    let mut items = message
        .lines()
        .filter(|line| !line.is_empty())
        .map(menu::note_item)
        .collect::<Vec<_>>();
    items.push(menu::action_item("close", "Close"));
    if let Err(error) = menu::show("Search Terms & Blocked Photographers", items) {
        eprintln!("Wallpaper menu failed: {error}");
        announce("Search Terms & Blocked Photographers", &message)?;
    }
    Ok(())
}

pub fn control_menu_items() -> Result<Vec<menu::MenuItem>> {
    let cfg = config::load()?;
    let current = current_wallpaper()?;
    let mut items = vec![menu::action_item("next", "Next wallpaper")];
    if let Some(path) = &current {
        let dismiss_label = if config::path_is_in_folder(path, &cfg) {
            "Hide + Next"
        } else {
            "Delete + Next"
        };
        items.push(menu::action_item("dismiss", dismiss_label));
        if let Some(name) = photographer_name(path) {
            items.push(menu::action_item(
                "block",
                format!("Block photographer “{name}” + Next"),
            ));
        }
        match info_text(
            path,
            db::find_by_path(path).ok().flatten().as_ref(),
            config::path_is_in_folder(path, &cfg),
        ) {
            Ok(message) => {
                let lines = message
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(menu::note_item)
                    .collect();
                items.push(menu::group_item("Info", lines));
            }
            Err(error) => items.push(menu::note_item(format!("Info unavailable: {error}"))),
        }
    } else {
        items.push(menu::note_item("No current wallpaper"));
    }
    let term_items = if cfg.terms.is_empty() {
        vec![menu::note_item("(none)")]
    } else {
        cfg.terms.iter().cloned().map(menu::note_item).collect()
    };
    items.push(menu::group_item("Search terms", term_items));
    let blocked = db::blocked_photographers().unwrap_or_default();
    let blocked_items = if blocked.is_empty() {
        vec![menu::note_item("(none)")]
    } else {
        blocked
            .into_iter()
            .map(|name| menu::action_item(&format!("unblock:{name}"), format!("Unblock “{name}”")))
            .collect()
    };
    items.push(menu::group_item("Blocked photographers", blocked_items));
    items.push(menu::action_item("close", "Close"));
    Ok(items)
}

pub fn photographer_name(path: &Path) -> Option<String> {
    db::find_by_path(path)
        .ok()
        .flatten()
        .and_then(|record| record.photographer)
        .filter(|name| !name.trim().is_empty())
}

pub fn current_wallpaper() -> Result<Option<PathBuf>> {
    let file = current_file()?;
    match std::fs::read_to_string(&file) {
        Ok(text) => {
            let stored = text.trim();
            if stored.is_empty() {
                Ok(None)
            } else {
                Ok(Some(PathBuf::from(stored)))
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("failed to read the current wallpaper"),
    }
}

fn remember_current(path: &Path) -> Result<()> {
    let file = current_file()?;
    std::fs::write(&file, format!("{}\n", path.display()))
        .with_context(|| format!("failed to record {}", file.display()))
}

fn current_file() -> Result<PathBuf> {
    let parent = dirs::state_dir().context("could not resolve $HOME/.local/state")?;
    Ok(crate::paths::app_dir(&parent)?.join("current.txt"))
}

fn terms_text(terms: &[String]) -> String {
    let blocked = db::blocked_photographers().unwrap_or_default();
    let mut lines = vec!["Search terms".to_owned()];
    if terms.is_empty() {
        lines.push("  (none)".to_owned());
    }
    lines.extend(terms.iter().map(|term| format!("  {term}")));
    lines.push(String::new());
    lines.push("Blocked photographers".to_owned());
    if blocked.is_empty() {
        lines.push("  (none)".to_owned());
    }
    lines.extend(blocked.iter().map(|name| format!("  {name}")));
    lines.push(String::new());
    lines.push("Unblock from the menu or with `hyprwps unblock <name>`.".to_owned());
    lines.join("\n")
}

fn announce(title: &str, message: &str) -> Result<()> {
    match Command::new("notify-send")
        .args(["--app-name=hyprwps", title, message])
        .status()
    {
        Ok(status) if status.success() => Ok(()),
        Ok(_) | Err(_) => {
            println!("{title}\n{message}");
            Ok(())
        }
    }
}

fn info_text(path: &Path, record: Option<&db::Record>, local_file: bool) -> Result<String> {
    let base_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Unknown");
    let provider = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("Unknown");
    let (width, height) = image::image_dimensions(path)
        .with_context(|| format!("failed to read image dimensions for {}", path.display()))?;
    let mut lines = vec![
        format!("Base name: {base_name}"),
        format!("Image size: {width} x {height}"),
        format!("Source: {provider}"),
        format!("File time: {}", file_time(path)?),
    ];
    if local_file {
        lines.push("Remove: hidden from rotation. The file stays in place.".to_owned());
    }
    if let Some(record) = record {
        lines.push(format!("Status: {}", record.status));
        append_metadata_lines(&mut lines, &record.metadata);
    }
    Ok(lines.join("\n"))
}

fn append_metadata_lines(lines: &mut Vec<String>, metadata: &WallpaperMetadata) {
    lines.push(String::new());
    lines.push("Metadata".to_owned());
    lines.push(format!("Provider ID: {}", metadata.provider_id));
    if !metadata.search_term.is_empty() {
        lines.push(format!("Search term: {}", metadata.search_term));
    }
    push_optional_line(lines, "Title", metadata.title.as_deref());
    push_optional_line(lines, "Photographer", metadata.photographer.as_deref());
    push_optional_line(
        lines,
        "Photographer URL",
        metadata.photographer_url.as_deref(),
    );
    push_optional_line(lines, "Source URL", metadata.source_url.as_deref());
    if !metadata.image_url.is_empty() {
        lines.push(format!("Image URL: {}", metadata.image_url));
    }
    if let (Some(width), Some(height)) = (metadata.width, metadata.height) {
        lines.push(format!("Provider size: {width} x {height}"));
    }
    push_optional_line(lines, "Color", metadata.color.as_deref());
    if !metadata.tags.is_empty() {
        lines.push(format!("Tags: {}", metadata.tags.join(", ")));
    }
    push_optional_u64_line(lines, "Likes", metadata.likes);
    push_optional_u64_line(lines, "Views", metadata.views);
    push_optional_u64_line(lines, "Downloads", metadata.downloads);
    push_optional_u64_line(lines, "Favorites", metadata.favorites);
    push_optional_line(lines, "Category", metadata.category.as_deref());
    push_optional_line(lines, "Purity", metadata.purity.as_deref());
    if let Some(file_size) = metadata.file_size {
        lines.push(format!("File size: {}", format_bytes(file_size)));
    }
}

fn push_optional_line(lines: &mut Vec<String>, label: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        lines.push(format!("{label}: {value}"));
    }
}

fn push_optional_u64_line(lines: &mut Vec<String>, label: &str, value: Option<u64>) {
    if let Some(value) = value {
        lines.push(format!("{label}: {value}"));
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

fn file_time(path: &Path) -> Result<String> {
    let metadata = std::fs::metadata(path)?;
    let time = metadata
        .created()
        .or_else(|_| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    Ok(humantime::format_rfc3339_seconds(time).to_string())
}
