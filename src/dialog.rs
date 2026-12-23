use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DIALOG_QML: &str = include_str!("../assets/dialog.qml");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogRequest {
    pub title: String,
    pub body: String,
    pub close_label: String,
    pub more_label: String,
    pub actions_title: String,
    pub actions_body: String,
    pub cancel_label: String,
    pub buttons: Vec<DialogButton>,
}

#[derive(Serialize)]
pub struct DialogButton {
    pub id: String,
    pub label: String,
    pub role: String,
}

pub fn show(request: &DialogRequest) -> Result<String> {
    let dir = dialog_dir()?;
    let qml_path = dir.join("dialog.qml");
    let request_path = dir.join("dialog-request.json");
    let result_path = dir.join("dialog-result.txt");
    let log_path = dir.join("dialog.log");
    fs::write(&qml_path, DIALOG_QML)?;
    fs::write(&request_path, serde_json::to_string(request)?)?;
    let _ = fs::remove_file(&result_path);
    let log = File::create(&log_path).context("failed to open the dialog log")?;
    let mut child = Command::new("qs")
        .args(["--no-color", "-p"])
        .arg(&qml_path)
        .env("CWPS_DIALOG_REQUEST", &request_path)
        .env("CWPS_DIALOG_RESULT", &result_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            log.try_clone().context("failed to share the dialog log")?,
        ))
        .stderr(Stdio::from(log))
        .spawn()
        .context("failed to launch the wallpaper dialog")?;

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
            .context("failed to poll the wallpaper dialog")?
        {
            if let Some(choice) = read_choice(result_path)? {
                return Ok(choice);
            }
            bail!(
                "wallpaper dialog exited with {}: {}",
                status,
                failure_text(log_path)
            );
        }
        if let Some(choice) = read_choice(result_path)? {
            return Ok(choice);
        }
        if started.elapsed() > Duration::from_secs(30 * 60) {
            bail!("wallpaper dialog timed out");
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
        Err(error) => Err(error).context("failed to read the dialog result"),
    }
}

fn failure_text(log_path: &Path) -> String {
    fs::read_to_string(log_path).unwrap_or_else(|_| "wallpaper dialog failed".to_owned())
}

fn dialog_dir() -> Result<PathBuf> {
    let dir = dirs::cache_dir()
        .context("failed to resolve the cache directory")?
        .join("caelestia-wallpapers");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_dialog_result_waits_and_a_choice_is_kept() {
        let dir = std::env::temp_dir().join(format!(
            "cwps-dialog-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("result.txt");
        assert!(read_choice(&path).expect("missing file").is_none());
        fs::write(&path, "  \n").expect("write blank");
        assert!(read_choice(&path).expect("blank").is_none());
        fs::write(&path, "delete\n").expect("write choice");
        assert_eq!(
            read_choice(&path).expect("choice").as_deref(),
            Some("delete")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
