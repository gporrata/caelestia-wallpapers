use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const MENU_QML: &str = include_str!("../assets/menu.qml");

#[derive(Serialize, Clone)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<MenuItem>,
}

#[derive(Serialize)]
struct MenuRequest {
    title: String,
    items: Vec<MenuItem>,
}

pub fn action_item(id: &str, label: impl Into<String>) -> MenuItem {
    MenuItem {
        id: id.to_owned(),
        label: label.into(),
        enabled: true,
        children: Vec::new(),
    }
}

pub fn note_item(label: impl Into<String>) -> MenuItem {
    MenuItem {
        id: String::new(),
        label: label.into(),
        enabled: false,
        children: Vec::new(),
    }
}

pub fn group_item(label: &str, children: Vec<MenuItem>) -> MenuItem {
    MenuItem {
        id: String::new(),
        label: label.to_owned(),
        enabled: !children.is_empty(),
        children,
    }
}

pub fn show(title: &str, items: Vec<MenuItem>) -> Result<String> {
    let directory = menu_dir()?;
    let qml_path = directory.join("menu.qml");
    let request_path = directory.join("menu-request.json");
    let result_path = directory.join("menu-result.txt");
    let log_path = directory.join("menu.log");
    let request = MenuRequest {
        title: title.to_owned(),
        items,
    };
    fs::write(&qml_path, MENU_QML)?;
    fs::write(&request_path, serde_json::to_string(&request)?)?;
    let _ = fs::remove_file(&result_path);
    let log = File::create(&log_path).context("failed to open the menu log")?;
    let mut child = Command::new("qs")
        .args(["--no-color", "-p"])
        .arg(&qml_path)
        .env("HYPRWPS_MENU_REQUEST", &request_path)
        .env("HYPRWPS_MENU_RESULT", &result_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            log.try_clone().context("failed to share the menu log")?,
        ))
        .stderr(Stdio::from(log))
        .spawn()
        .context("failed to launch the wallpaper menu")?;

    let choice = wait_for_choice(&mut child, &result_path, &log_path);
    let _ = child.kill();
    let _ = child.wait();
    match choice {
        Ok(choice) if !choice.is_empty() => Ok(choice),
        Ok(_) => bail!("{}", failure_text(&log_path)),
        Err(error) => Err(error),
    }
}

fn wait_for_choice(child: &mut Child, result_path: &Path, log_path: &Path) -> Result<String> {
    let started = Instant::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .context("failed to poll the wallpaper menu")?
        {
            if let Some(choice) = read_choice(result_path)? {
                return Ok(choice);
            }
            bail!(
                "wallpaper menu exited with {}: {}",
                status,
                failure_text(log_path)
            );
        }
        if let Some(choice) = read_choice(result_path)? {
            return Ok(choice);
        }
        if started.elapsed() > Duration::from_secs(30 * 60) {
            bail!("wallpaper menu timed out");
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn read_choice(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let choice = text.trim().to_owned();
            if choice.is_empty() {
                Ok(None)
            } else {
                Ok(Some(choice))
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("failed to read the menu result"),
    }
}

fn failure_text(log_path: &Path) -> String {
    fs::read_to_string(log_path).unwrap_or_else(|_| "wallpaper menu failed".to_owned())
}

fn menu_dir() -> Result<PathBuf> {
    let parent = dirs::cache_dir().context("failed to resolve the cache directory")?;
    crate::paths::app_dir(&parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_menu_result_waits_and_a_choice_is_kept() {
        let directory = std::env::temp_dir().join(format!(
            "hyprwps-menu-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        fs::create_dir_all(&directory).expect("temp dir");
        let path = directory.join("result.txt");
        assert!(read_choice(&path).expect("missing file").is_none());
        fs::write(&path, "  \n").expect("write blank");
        assert!(read_choice(&path).expect("blank").is_none());
        fs::write(&path, "next\n").expect("write choice");
        assert_eq!(read_choice(&path).expect("choice").as_deref(), Some("next"));
        let _ = fs::remove_dir_all(&directory);
    }
}
