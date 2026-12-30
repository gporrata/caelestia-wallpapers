mod config;
mod daemon;
mod db;
mod frame;
mod help;
mod hyprpaper;
mod links;
mod manual;
mod menu;
mod metadata;
mod overlay;
mod paths;
mod providers;
mod service;
mod terms;
mod tray;
mod wallpaper;

use anyhow::{Result, bail};
use std::path::PathBuf;

use crate::config::Config;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || is_help(&args[0]) {
        help::print_main();
        return Ok(());
    }
    let command = args.remove(0);
    if args.iter().any(|arg| is_help(arg)) {
        if !help::print_command(&command) {
            unknown_command(&command);
        }
        return Ok(());
    }
    match command.as_str() {
        "start" => {
            reject_extra(&command, &args);
            service::start()?;
        }
        "stop" => {
            reject_extra(&command, &args);
            service::stop()?;
        }
        "restart" => {
            reject_extra(&command, &args);
            service::restart()?;
        }
        "status" => {
            reject_extra(&command, &args);
            service::status()?;
        }
        "uninstall" => {
            reject_extra(&command, &args);
            service::uninstall()?;
        }
        "daemon" => {
            reject_extra(&command, &args);
            daemon::run().await?;
        }
        "run" => {
            reject_extra(&command, &args);
            run_menu().await?;
        }
        "init" => {
            reject_extra(&command, &args);
            run_init().await?;
        }
        "next" => {
            reject_extra(&command, &args);
            run_next().await?;
        }
        "path" => {
            reject_extra(&command, &args);
            print_paths()?;
        }
        "blocked" => {
            reject_extra(&command, &args);
            print_blocked()?;
        }
        "terms" => {
            if args.is_empty() {
                terms::interactive_terms()?;
            } else {
                add_terms(&args)?;
            }
        }
        "key" => match args.len() {
            0 => print_keys()?,
            1 => set_key(&args[0], None)?,
            2 => set_key(&args[0], Some(args[1].clone()))?,
            _ => usage(&command),
        },
        "folder" => match args.len() {
            0 => print_folders()?,
            1 => add_folder(&args[0])?,
            _ => usage(&command),
        },
        "unfolder" => {
            let path = one_arg(&command, &args);
            remove_folder(&path)?;
        }
        "update" => {
            let frequency = one_arg(&command, &args);
            set_frequency(&frequency)?;
        }
        "block" => {
            let name = one_arg(&command, &args);
            let cfg = config::load()?;
            let roots = cfg.folders.iter().map(PathBuf::from).collect::<Vec<_>>();
            let removed = db::block_photographer(&name, &roots)?;
            println!("Blocked photographer {name}; removed {removed} cached wallpaper(s).");
        }
        "unblock" => {
            let name = one_arg(&command, &args);
            if db::unblock_photographer(&name)? {
                println!("Unblocked photographer {name}.");
            } else {
                println!("{name} was not blocked.");
            }
        }
        _ => unknown_command(&command),
    }
    Ok(())
}

fn is_help(arg: &str) -> bool {
    arg == "-h" || arg == "--help"
}

fn reject_extra(command: &str, args: &[String]) {
    if !args.is_empty() {
        usage(command);
    }
}

fn one_arg(command: &str, args: &[String]) -> String {
    if args.len() != 1 {
        usage(command);
    }
    args[0].clone()
}

fn usage(command: &str) -> ! {
    if !help::print_command(command) {
        help::print_main();
    }
    std::process::exit(1);
}

fn unknown_command(command: &str) -> ! {
    eprintln!("hyprwps: unknown command {command}");
    help::print_main();
    std::process::exit(1);
}

async fn run_init() -> Result<()> {
    let cfg = config::load()?;
    if cfg.terms.is_empty() {
        bail!("No search terms configured. Add one with `hyprwps terms <term>`.");
    }
    links::refresh_picture_links(&cfg)?;
    let client = reqwest::Client::new();
    let saved = providers::download_all(&client, &cfg).await?;
    println!("Downloaded {} wallpaper(s).", saved.len());
    Ok(())
}

async fn run_next() -> Result<()> {
    let cfg = config::load()?;
    if wallpaper::pool_is_empty(&cfg) && !cfg.terms.is_empty() {
        println!("Wallpaper pool empty — downloading from providers…");
        let client = reqwest::Client::new();
        providers::download_all(&client, &cfg).await?;
    }
    let chosen = wallpaper::pick_random(&cfg)?;
    wallpaper::set_wallpaper(&chosen, &cfg)?;
    println!("Wallpaper set: {}", chosen.display());
    Ok(())
}

fn print_paths() -> Result<()> {
    println!("config: {}", config::config_path()?.display());
    for name in config::SERVICE_NAMES {
        println!("{name}: {}", config::service_dir(name)?.display());
    }
    println!("database: {}", db::db_path()?.display());
    if let Some(cache) = dirs::cache_dir() {
        println!("cache: {}", cache.join(paths::APP_DIR).display());
    }
    println!("pictures: {}", links::picture_root()?.display());
    match wallpaper::current_wallpaper()? {
        Some(path) => println!("current: {}", path.display()),
        None => println!("current: (none)"),
    }
    Ok(())
}

fn print_blocked() -> Result<()> {
    let blocked = db::blocked_photographers()?;
    if blocked.is_empty() {
        println!("No blocked photographers.");
    } else {
        println!("Blocked photographers:");
        for name in blocked {
            println!("  {name}");
        }
    }
    let counts = db::status_counts()?;
    if !counts.is_empty() {
        println!("\nWallpaper history:");
        for (status, count) in counts {
            println!("  {status:<12} {count}");
        }
    }
    Ok(())
}

fn print_keys() -> Result<()> {
    let cfg = config::load()?;
    for (name, key) in provider_slots(&cfg) {
        println!("{name:<10} {}", key_status(key));
    }
    Ok(())
}

fn provider_slots(cfg: &Config) -> [(&str, &Option<String>); 4] {
    [
        ("unsplash", &cfg.unsplash_api_key),
        ("pexels", &cfg.pexels_api_key),
        ("pixabay", &cfg.pixabay_api_key),
        ("wallhaven", &cfg.wallhaven_api_key),
    ]
}

fn key_status(key: &Option<String>) -> &'static str {
    if config::configured_key(key).is_some() {
        "set"
    } else {
        "not set"
    }
}

fn set_key(provider: &str, key: Option<String>) -> Result<()> {
    let mut cfg = config::load()?;
    if !config::set_provider_key(&mut cfg, provider, key.clone()) {
        usage("key");
    }
    config::save(&cfg)?;
    match key {
        Some(_) => println!("Saved the {provider} API key."),
        None => println!("Cleared the {provider} API key."),
    }
    Ok(())
}

async fn run_menu() -> Result<()> {
    let items = wallpaper::control_menu_items()?;
    let choice = menu::show("Wallpapers", items)?;
    apply_menu_choice(&choice).await
}

async fn apply_menu_choice(choice: &str) -> Result<()> {
    match choice {
        "" | "close" | "cancel" | "back" => Ok(()),
        "next" => run_next().await,
        "dismiss" => {
            dismiss_current()?;
            run_next().await
        }
        "block" => {
            block_current()?;
            run_next().await
        }
        other => {
            if let Some(name) = other.strip_prefix("unblock:") {
                if db::unblock_photographer(name)? {
                    println!("Unblocked photographer {name}.");
                } else {
                    println!("{name} was not blocked.");
                }
            }
            Ok(())
        }
    }
}

fn dismiss_current() -> Result<()> {
    let cfg = config::load()?;
    let Some(path) = wallpaper::current_wallpaper()? else {
        println!("No current wallpaper.");
        return Ok(());
    };
    wallpaper::dismiss_wallpaper(&path, &cfg)
}

fn block_current() -> Result<()> {
    let cfg = config::load()?;
    let Some(path) = wallpaper::current_wallpaper()? else {
        println!("No current wallpaper.");
        return Ok(());
    };
    let Some(name) = wallpaper::photographer_name(&path) else {
        println!("Current wallpaper has no known photographer.");
        return Ok(());
    };
    let roots = cfg.folders.iter().map(PathBuf::from).collect::<Vec<_>>();
    let removed = db::block_photographer(&name, &roots)?;
    println!("Blocked photographer {name}; removed {removed} cached wallpaper(s).");
    Ok(())
}

fn add_terms(terms: &[String]) -> Result<()> {
    let mut cfg = config::load()?;
    for term in terms {
        let term = term.trim();
        if term.is_empty() {
            continue;
        }
        if cfg.terms.iter().any(|existing| existing == term) {
            println!("Term already exists: {term}");
            continue;
        }
        cfg.terms.push(term.to_owned());
        println!("Added term: {term}");
    }
    config::save(&cfg)?;
    Ok(())
}

fn print_folders() -> Result<()> {
    let cfg = config::load()?;
    if cfg.folders.is_empty() {
        println!("No image folders configured.");
        return Ok(());
    }
    println!("Image folders:");
    for folder in &cfg.folders {
        println!("  {folder}");
    }
    Ok(())
}

fn add_folder(path: &str) -> Result<()> {
    let expanded = config::expand_home(path);
    if !expanded.is_dir() {
        bail!("{} is not a directory", expanded.display());
    }
    let canonical = expanded.canonicalize()?;
    let stored = canonical.to_string_lossy().into_owned();
    let mut cfg = config::load()?;
    if cfg.folders.iter().any(|folder| folder == &stored) {
        println!("Folder already exists: {stored}");
        return Ok(());
    }
    cfg.folders.push(stored.clone());
    config::save(&cfg)?;
    links::refresh_picture_links(&cfg)?;
    println!("Added folder: {stored}");
    Ok(())
}

fn remove_folder(path: &str) -> Result<()> {
    let expanded = config::expand_home(path);
    let stored = expanded
        .canonicalize()
        .unwrap_or(expanded)
        .to_string_lossy()
        .into_owned();
    let mut cfg = config::load()?;
    let before = cfg.folders.len();
    cfg.folders
        .retain(|folder| folder != &stored && folder != path);
    if cfg.folders.len() == before {
        println!("{stored} was not configured.");
        return Ok(());
    }
    config::save(&cfg)?;
    links::refresh_picture_links(&cfg)?;
    println!("Removed folder: {stored}");
    Ok(())
}

fn set_frequency(frequency: &str) -> Result<()> {
    let duration = humantime::parse_duration(frequency)
        .map_err(|error| anyhow::anyhow!("invalid frequency '{frequency}': {error}"))?;
    let secs = duration.as_secs().max(1);
    let mut cfg = config::load()?;
    cfg.frequency_secs = secs;
    config::save(&cfg)?;
    println!("Rotation interval set to {secs}s.");
    Ok(())
}
