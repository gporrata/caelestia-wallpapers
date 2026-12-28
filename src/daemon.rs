use anyhow::Result;
use reqwest::Client;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::sleep;

use crate::config::{self, Config};
use crate::db;
use crate::providers;
use crate::tray;
use crate::wallpaper;

fn refresh_tray(handle: &tray::TrayHandle, cfg: &Config, current: Option<&Path>) {
    handle.set_state(tray::State {
        photographer: current_photographer(current),
        terms: cfg.terms.clone(),
        blocked: db::blocked_photographers().unwrap_or_default(),
        local_current: current.is_some_and(|path| config::path_is_in_folder(path, cfg)),
    });
}

fn current_photographer(path: Option<&Path>) -> Option<String> {
    path.and_then(|path| db::find_by_path(path).ok().flatten())
        .and_then(|record| record.photographer)
        .filter(|name| !name.trim().is_empty())
}

fn preserve_roots(cfg: &Config) -> Vec<PathBuf> {
    cfg.folders.iter().map(PathBuf::from).collect()
}

pub async fn run() -> Result<()> {
    match crate::shell::enable_tray_popout() {
        Ok(true) => println!("Enabled the Caelestia tray menu popout."),
        Ok(false) => {}
        Err(error) => eprintln!("Failed to enable the Caelestia tray menu: {error}"),
    }
    let client = Client::new();
    let (tx, mut rx) = mpsc::unbounded_channel::<tray::Event>();
    let tray = tray::spawn(tx);
    db::open()?;
    let mut current_wallpaper: Option<PathBuf> = None;

    loop {
        let cfg = config::load()?;
        match db::remove_unwanted_term_pictures(&cfg.terms) {
            Ok(0) => {}
            Ok(removed) => println!(
                "Removed {removed} wallpaper(s) from search terms that are no longer configured."
            ),
            Err(error) => eprintln!("Failed to remove wallpapers for old search terms: {error}"),
        }
        if let Err(error) = crate::links::refresh_picture_links(&cfg) {
            eprintln!("Failed to refresh picture links: {error}");
        }

        if !cfg.terms.is_empty() && wallpaper::pool_is_empty(&cfg) {
            println!("Wallpaper pool empty — downloading from providers…");
            providers::download_all(&client, &cfg).await?;
        }

        match wallpaper::pick_random(&cfg) {
            Err(error) => eprintln!("{error}"),
            Ok(chosen) => {
                if let Err(error) = wallpaper::set_wallpaper(&chosen, &cfg) {
                    eprintln!("Failed to set wallpaper: {error}");
                } else {
                    println!("Wallpaper set: {}", chosen.display());
                    current_wallpaper = Some(chosen);
                }
                if !cfg.terms.is_empty() {
                    let client = client.clone();
                    let cfg = cfg.clone();
                    tokio::spawn(async move {
                        if let Err(error) = providers::download_all(&client, &cfg).await {
                            eprintln!("Background download error: {error}");
                        }
                    });
                }
            }
        }

        loop {
            let cfg = config::load()?;
            refresh_tray(&tray, &cfg, current_wallpaper.as_deref());
            tokio::select! {
                _ = sleep(Duration::from_secs(cfg.frequency_secs.max(1))) => break,
                Some(event) = rx.recv() => {
                    match event {
                        tray::Event::Next => break,
                        tray::Event::DeleteNext => {
                            if let Some(path) = current_wallpaper.take() {
                                if let Err(error) = wallpaper::dismiss_wallpaper(&path, &cfg) {
                                    eprintln!("Failed to dismiss wallpaper: {error}");
                                }
                            }
                            break;
                        }
                        tray::Event::BlockPhotographer => {
                            if let Some(name) = current_photographer(current_wallpaper.as_deref()) {
                                match db::block_photographer(&name, &preserve_roots(&cfg)) {
                                    Ok(removed) => println!("Blocked photographer {name}; removed {removed} cached wallpaper(s)."),
                                    Err(error) => eprintln!("Failed to block photographer {name}: {error}"),
                                }
                                current_wallpaper = None;
                                break;
                            }
                            eprintln!("Current wallpaper has no known photographer.");
                        }
                        tray::Event::UnblockPhotographer(name) => {
                            match db::unblock_photographer(&name) {
                                Ok(_) => println!("Unblocked photographer {name}."),
                                Err(error) => eprintln!("Failed to unblock photographer {name}: {error}"),
                            }
                        }
                        tray::Event::Info => {
                            let Some(path) = current_wallpaper.clone() else {
                                eprintln!("No current wallpaper to show info for.");
                                continue;
                            };
                            let action = tokio::task::block_in_place(|| {
                                wallpaper::show_info_dialog(&path, &cfg)
                            });
                            match action {
                                Ok(wallpaper::InfoAction::None) => {}
                                Ok(wallpaper::InfoAction::Delete) => {
                                    if let Err(error) = wallpaper::dismiss_wallpaper(&path, &cfg) {
                                        eprintln!("Failed to dismiss wallpaper: {error}");
                                    }
                                    current_wallpaper = None;
                                    break;
                                }
                                Ok(wallpaper::InfoAction::BlockPhotographer(name)) => {
                                    match db::block_photographer(&name, &preserve_roots(&cfg)) {
                                        Ok(removed) => println!(
                                            "Blocked photographer {name}; removed {removed} cached wallpaper(s)."
                                        ),
                                        Err(error) => {
                                            eprintln!("Failed to block photographer {name}: {error}")
                                        }
                                    }
                                    current_wallpaper = None;
                                    break;
                                }
                                Err(error) => eprintln!("Failed to show wallpaper info: {error}"),
                            }
                        }
                        tray::Event::ShowTerms => {
                            let terms = cfg.terms.clone();
                            if let Err(error) =
                                tokio::task::block_in_place(|| wallpaper::show_terms(&terms))
                            {
                                eprintln!("Failed to show search terms: {error}");
                            }
                        }
                        tray::Event::Quit => std::process::exit(0),
                    }
                }
            }
        }
    }
}
