use anyhow::Result;
use console::{Key, Term};

use crate::config::{self, Config};
use crate::db;

pub fn interactive_terms() -> Result<()> {
    let mut cfg = config::load()?;

    if cfg.terms.is_empty() {
        println!("No search terms configured. Use `hyprwps terms <term>` to add one.");
        return Ok(());
    }

    let original = cfg.terms.clone();
    let term = Term::stdout();
    let mut cursor = 0usize;

    loop {
        term.clear_screen()?;
        println!(
            "Search terms  \x1b[2m(up and down navigate, Del removes the term and its pictures, Esc saves)\x1b[0m\n"
        );

        for (index, name) in cfg.terms.iter().enumerate() {
            if index == cursor {
                println!("  \x1b[1;36m> {name}\x1b[0m");
            } else {
                println!("    {name}");
            }
        }

        match term.read_key()? {
            Key::ArrowUp => {
                if cursor > 0 {
                    cursor -= 1;
                }
            }
            Key::ArrowDown => {
                if cursor + 1 < cfg.terms.len() {
                    cursor += 1;
                }
            }
            Key::Del => {
                let removed = cfg.terms.remove(cursor);
                println!("\nRemoved: {removed}");
                if cfg.terms.is_empty() {
                    save_terms(&cfg, &original)?;
                    return Ok(());
                }
                if cursor >= cfg.terms.len() {
                    cursor = cfg.terms.len() - 1;
                }
            }
            Key::Escape => {
                term.clear_screen()?;
                save_terms(&cfg, &original)?;
                return Ok(());
            }
            _ => {}
        }
    }
}

fn save_terms(cfg: &Config, original: &[String]) -> Result<()> {
    for term in original {
        if cfg.terms.iter().any(|kept| kept == term) {
            continue;
        }
        let removed = db::remove_term_pictures(term)?;
        println!("Removed {term}. Deleted {removed} wallpaper(s).");
    }
    config::save(cfg)
}
