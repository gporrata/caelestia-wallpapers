use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Deserialize)]
struct MonitorName {
    name: String,
}

pub fn apply_wallpaper(path: &Path) -> Result<()> {
    let absolute = path
        .canonicalize()
        .with_context(|| format!("failed to resolve {}", path.display()))?;
    let displayed = absolute.display().to_string();
    if displayed.contains(',') {
        bail!("hyprpaper cannot take a wallpaper path that contains a comma: {displayed}");
    }
    ensure_hyprpaper_running()?;
    for monitor in monitor_names()? {
        let argument = wallpaper_argument(&monitor, &absolute);
        let output = hyprctl_output(&["hyprpaper", "wallpaper", &argument])?;
        if !output.status.success() || output_failed(&output) {
            bail!(
                "hyprpaper rejected {argument}: {}",
                output_text(&output).trim()
            );
        }
    }
    Ok(())
}

pub fn wallpaper_argument(monitor: &str, path: &Path) -> String {
    format!("{monitor},{},cover", path.display())
}

fn ensure_hyprpaper_running() -> Result<()> {
    if hyprpaper_socket().is_some() {
        return Ok(());
    }
    publish_session_environment();
    let _ = Command::new("systemctl")
        .args(["--user", "start", "hyprpaper"])
        .status();
    if wait_for_socket(Duration::from_secs(5)) {
        return Ok(());
    }
    let mut command = Command::new("hyprpaper");
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(signature) = hyprland_signature() {
        command.env("HYPRLAND_INSTANCE_SIGNATURE", signature);
    }
    command.spawn().context("failed to start hyprpaper")?;
    if wait_for_socket(Duration::from_secs(5)) {
        return Ok(());
    }
    bail!("hyprpaper did not open its socket");
}

fn publish_session_environment() {
    let mut assignments = Vec::new();
    if let Ok(display) = std::env::var("WAYLAND_DISPLAY") {
        if !display.is_empty() {
            assignments.push(format!("WAYLAND_DISPLAY={display}"));
        }
    }
    if let Some(signature) = hyprland_signature() {
        assignments.push(format!("HYPRLAND_INSTANCE_SIGNATURE={signature}"));
    }
    if assignments.is_empty() {
        return;
    }
    let mut command = Command::new("systemctl");
    command.args(["--user", "set-environment"]);
    command.args(&assignments);
    let _ = command.status();
}

fn wait_for_socket(limit: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if hyprpaper_socket().is_some() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    hyprpaper_socket().is_some()
}

fn hyprpaper_socket() -> Option<PathBuf> {
    let signature = hyprland_signature()?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let socket = PathBuf::from(runtime)
        .join("hypr")
        .join(signature)
        .join(".hyprpaper.sock");
    socket.exists().then_some(socket)
}

fn hyprland_signature() -> Option<String> {
    if let Ok(signature) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        if !signature.is_empty() {
            return Some(signature);
        }
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let root = PathBuf::from(runtime).join("hypr");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if !path.join(".socket.sock").exists() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        found.push((modified, name.to_owned()));
    }
    found.sort_by(|left, right| right.0.cmp(&left.0));
    found.into_iter().next().map(|(_, name)| name)
}

fn monitor_names() -> Result<Vec<String>> {
    let output = hyprctl_output(&["monitors", "-j"])?;
    let text = output_text(&output);
    if !output.status.success() {
        bail!("hyprctl monitors failed: {}", text.trim());
    }
    let monitors: Vec<MonitorName> = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse hyprctl monitors: {}", text.trim()))?;
    let names: Vec<String> = monitors
        .into_iter()
        .map(|monitor| monitor.name)
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() {
        bail!("hyprctl reported no monitors");
    }
    Ok(names)
}

fn hyprctl_output(args: &[&str]) -> Result<std::process::Output> {
    let mut command = Command::new("hyprctl");
    if let Some(signature) = hyprland_signature() {
        command.env("HYPRLAND_INSTANCE_SIGNATURE", signature);
    }
    command
        .args(args)
        .output()
        .with_context(|| format!("failed to run hyprctl {}", args.join(" ")))
}

fn output_text(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn output_failed(output: &std::process::Output) -> bool {
    let text = output_text(output).to_ascii_lowercase();
    text.contains("invalid") || text.contains("failed") || text.contains("error")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpaper_argument_uses_cover_on_that_monitor() {
        assert_eq!(
            wallpaper_argument("HDMI-A-2", Path::new("/tmp/a b.jpg")),
            "HDMI-A-2,/tmp/a b.jpg,cover"
        );
    }
}
