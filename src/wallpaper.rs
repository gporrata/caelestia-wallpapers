use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use crate::config::{self, Config, SERVICE_NAMES};
use crate::db;
use crate::dialog::{self, DialogButton, DialogRequest};
use crate::frame;
use crate::metadata::WallpaperMetadata;

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

pub fn expand_wallpaper_command(template: &str, path: &Path) -> String {
    let quoted = shell_quote(&path.display().to_string());
    if template.contains("{path}") {
        template.replace("{path}", &quoted)
    } else {
        format!("{template} {quoted}")
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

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
    let script = expand_wallpaper_command(&cfg.wallpaper_command, &shown);
    let status = Command::new("sh")
        .arg("-c")
        .arg(&script)
        .status()
        .with_context(|| format!("failed to run wallpaper command: {script}"))?;
    if !status.success() {
        bail!("wallpaper command failed: {script}");
    }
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
        bail!("No wallpapers available. Add a folder or search terms, then run `cwps init`.");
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
    let base_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dismiss_label = if local_file {
        "Hide wallpaper"
    } else {
        "Delete wallpaper"
    };
    let mut actions = if local_file {
        format!("{base_name}\n\nHide wallpaper: leave the file on disk and skip it in rotation.")
    } else {
        format!("{base_name}\n\nDelete wallpaper: remove it and never download it again.")
    };
    let mut buttons = vec![DialogButton {
        id: "delete".to_owned(),
        label: dismiss_label.to_owned(),
        role: "destructive".to_owned(),
    }];
    if let Some(name) = &photographer {
        actions.push_str(&format!(
            "\nBlock photographer: hide all work by {name}. Undo it from the tray menu or with `cwps unblock`."
        ));
        buttons.push(DialogButton {
            id: "block".to_owned(),
            label: "Block photographer".to_owned(),
            role: "normal".to_owned(),
        });
    }
    let request = DialogRequest {
        title: "Wallpaper Info".to_owned(),
        body: message.clone(),
        close_label: "Close".to_owned(),
        more_label: "More actions…".to_owned(),
        actions_title: "Wallpaper Actions".to_owned(),
        actions_body: actions,
        cancel_label: "Cancel".to_owned(),
        buttons,
    };
    let choice = match dialog::show(&request) {
        Ok(choice) => choice,
        Err(error) => {
            eprintln!("Wallpaper dialog failed: {error}");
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
    let request = DialogRequest {
        title: "Search Terms & Blocked Photographers".to_owned(),
        body: message.clone(),
        close_label: "Close".to_owned(),
        more_label: String::new(),
        actions_title: String::new(),
        actions_body: String::new(),
        cancel_label: String::new(),
        buttons: Vec::new(),
    };
    if let Err(error) = dialog::show(&request) {
        eprintln!("Wallpaper dialog failed: {error}");
        announce("Search Terms & Blocked Photographers", &message)?;
    }
    Ok(())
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
    lines.push("Unblock from the tray menu or with `cwps unblock <name>`.".to_owned());
    lines.join("\n")
}

fn announce(title: &str, message: &str) -> Result<()> {
    match Command::new("notify-send")
        .args(["--app-name=cwps", title, message])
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_template_quotes_the_path() {
        let path = Path::new("/tmp/a b.jpg");
        assert_eq!(
            expand_wallpaper_command("caelestia wallpaper --file {path}", path),
            "caelestia wallpaper --file '/tmp/a b.jpg'"
        );
        assert_eq!(
            expand_wallpaper_command("caelestia wallpaper --file", path),
            "caelestia wallpaper --file '/tmp/a b.jpg'"
        );
        let quoted = Path::new("/tmp/a'b.jpg");
        assert_eq!(
            expand_wallpaper_command("tool {path}", quoted),
            "tool '/tmp/a'\\''b.jpg'"
        );
    }
}
