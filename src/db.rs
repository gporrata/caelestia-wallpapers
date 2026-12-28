use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::metadata::WallpaperMetadata;

pub const STATUS_DOWNLOADED: &str = "downloaded";
pub const STATUS_DELETED: &str = "deleted";
pub const STATUS_BLOCKED: &str = "blocked";
pub const STATUS_HIDDEN: &str = "hidden";
pub const STATUS_UNDERSIZED: &str = "undersized";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS wallpapers (
    provider         TEXT NOT NULL,
    provider_id      TEXT NOT NULL,
    search_term      TEXT NOT NULL,
    image_url        TEXT NOT NULL,
    photographer     TEXT,
    local_path       TEXT,
    status           TEXT NOT NULL DEFAULT 'downloaded',
    metadata         TEXT NOT NULL,
    first_seen       INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at       INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at       INTEGER,
    PRIMARY KEY (provider, provider_id)
);
CREATE INDEX IF NOT EXISTS wallpapers_local_path ON wallpapers(local_path);
CREATE INDEX IF NOT EXISTS wallpapers_photographer ON wallpapers(photographer COLLATE NOCASE);

CREATE TABLE IF NOT EXISTS blocked_photographers (
    name        TEXT PRIMARY KEY COLLATE NOCASE,
    blocked_at  INTEGER NOT NULL DEFAULT (unixepoch())
);
";

pub struct Record {
    pub status: String,
    pub photographer: Option<String>,
    pub metadata: WallpaperMetadata,
}

pub fn db_path() -> Result<PathBuf> {
    let dir = dirs::data_dir()
        .context("could not resolve $HOME/.local/share")?
        .join("caelestia-wallpapers");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("caelestia-wallpapers.db"))
}

pub fn open() -> Result<Connection> {
    let path = db_path()?;
    let conn = Connection::open(&path)
        .with_context(|| format!("failed to open database {}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

fn path_str(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn photographer_key(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn skip_ids(provider: &str) -> Result<HashSet<String>> {
    let conn = open()?;
    let mut stmt =
        conn.prepare("SELECT provider_id, status, local_path FROM wallpapers WHERE provider = ?1")?;
    let rows = stmt.query_map(params![provider], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;

    let mut ids = HashSet::new();
    for row in rows {
        let (id, status, local_path) = row?;
        let cached = local_path.is_some_and(|stored| Path::new(&stored).exists());
        if status != STATUS_DOWNLOADED || cached {
            ids.insert(id);
        }
    }
    Ok(ids)
}

pub fn blocked_photographer_keys() -> Result<HashSet<String>> {
    Ok(blocked_photographers()?
        .iter()
        .map(|name| photographer_key(name))
        .collect())
}

pub fn record_download(metadata: &WallpaperMetadata, local_path: &Path) -> Result<()> {
    let conn = open()?;
    upsert(&conn, metadata, Some(local_path), STATUS_DOWNLOADED)
}

pub fn record_undersized(metadata: &WallpaperMetadata) -> Result<()> {
    let conn = open()?;
    upsert(&conn, metadata, None, STATUS_UNDERSIZED)
}

fn upsert(
    conn: &Connection,
    metadata: &WallpaperMetadata,
    local_path: Option<&Path>,
    status: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO wallpapers
             (provider, provider_id, search_term, image_url, photographer, local_path, status, metadata, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, CASE WHEN ?7 = 'deleted' THEN unixepoch() END)
         ON CONFLICT (provider, provider_id) DO UPDATE SET
             search_term  = excluded.search_term,
             image_url    = excluded.image_url,
             photographer = excluded.photographer,
             local_path   = COALESCE(excluded.local_path, wallpapers.local_path),
             metadata     = excluded.metadata,
             status       = CASE
                 WHEN wallpapers.status IN ('deleted', 'hidden') THEN wallpapers.status
                 ELSE excluded.status
             END,
             deleted_at   = CASE
                 WHEN wallpapers.status = 'deleted' THEN wallpapers.deleted_at
                 WHEN excluded.status = 'deleted' THEN unixepoch()
                 ELSE wallpapers.deleted_at
             END,
             updated_at   = unixepoch()",
        params![
            metadata.provider,
            metadata.provider_id,
            metadata.search_term,
            metadata.image_url,
            metadata.photographer,
            local_path.map(path_str),
            status,
            serde_json::to_string(metadata)?,
        ],
    )?;
    Ok(())
}

pub fn find_by_path(path: &Path) -> Result<Option<Record>> {
    let conn = open()?;
    let row = conn
        .query_row(
            "SELECT status, photographer, metadata FROM wallpapers WHERE local_path = ?1",
            params![path_str(path)],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;

    row.map(|(status, photographer, metadata)| {
        Ok(Record {
            status,
            photographer,
            metadata: serde_json::from_str(&metadata)?,
        })
    })
    .transpose()
}

pub fn hidden_paths() -> Result<HashSet<PathBuf>> {
    let conn = open()?;
    let mut stmt = conn.prepare(
        "SELECT local_path FROM wallpapers
         WHERE local_path IS NOT NULL
           AND (status != 'downloaded'
                OR photographer IN (SELECT name FROM blocked_photographers))",
    )?;
    let paths = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(paths.into_iter().map(PathBuf::from).collect())
}

pub fn remove_term_pictures(term: &str) -> Result<usize> {
    let term = term.trim();
    if term.is_empty() {
        return Ok(0);
    }
    let conn = open()?;
    let rows = wallpaper_rows(&conn, "WHERE search_term = ?1", params![term])?;
    delete_term_files(&conn, &rows)
}

pub fn remove_unwanted_term_pictures(wanted_terms: &[String]) -> Result<usize> {
    let wanted = wanted_terms
        .iter()
        .map(|term| term.trim())
        .filter(|term| !term.is_empty())
        .collect::<Vec<_>>();
    let conn = open()?;
    let rows = if wanted.is_empty() {
        wallpaper_rows(
            &conn,
            "WHERE search_term != ''",
            rusqlite::params_from_iter(std::iter::empty::<&str>()),
        )?
    } else {
        let placeholders = (1..=wanted.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let filter = format!("WHERE search_term != '' AND search_term NOT IN ({placeholders})");
        wallpaper_rows(&conn, &filter, rusqlite::params_from_iter(wanted))?
    };
    delete_term_files(&conn, &rows)
}

pub fn search_terms_by_path() -> Result<HashMap<PathBuf, String>> {
    let conn = open()?;
    let mut stmt = conn.prepare(
        "SELECT local_path, search_term FROM wallpapers
         WHERE local_path IS NOT NULL",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(path, term)| (PathBuf::from(path), term))
        .collect())
}

pub fn search_term_for_path(path: &Path) -> Result<Option<String>> {
    let conn = open()?;
    conn.query_row(
        "SELECT search_term FROM wallpapers WHERE local_path = ?1",
        params![path_str(path)],
        |row| row.get(0),
    )
    .optional()
    .map_err(Into::into)
}

pub fn term_is_wanted(term: &str, wanted_terms: &[String]) -> bool {
    let term = term.trim();
    term.is_empty() || wanted_terms.iter().any(|wanted| wanted.trim() == term)
}

fn wallpaper_rows(
    conn: &Connection,
    filter: &str,
    values: impl rusqlite::Params,
) -> Result<Vec<(String, String, String, Option<String>, String)>> {
    let sql = format!(
        "SELECT provider, provider_id, search_term, local_path, status
         FROM wallpapers
         {filter}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(values, |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn delete_term_files(
    conn: &Connection,
    rows: &[(String, String, String, Option<String>, String)],
) -> Result<usize> {
    let mut removed = 0;
    for (provider, provider_id, term, local_path, status) in rows {
        if status != STATUS_DOWNLOADED && status != STATUS_UNDERSIZED {
            continue;
        }
        if status == STATUS_DOWNLOADED
            && let Some(stored) = local_path.as_deref()
            && remove_file_if_exists(Path::new(stored))?
        {
            removed += 1;
        }
        conn.execute(
            "DELETE FROM wallpapers
             WHERE provider = ?1 AND provider_id = ?2 AND search_term = ?3 AND status = ?4",
            params![provider, provider_id, term, status],
        )?;
    }
    Ok(removed)
}

pub fn delete_cached_wallpaper(path: &Path) -> Result<bool> {
    let conn = open()?;
    let changed = conn.execute(
        "UPDATE wallpapers
         SET status = 'deleted', deleted_at = unixepoch(), updated_at = unixepoch()
         WHERE local_path = ?1",
        params![path_str(path)],
    )?;
    if changed == 0 {
        let metadata = local_metadata(path);
        upsert(&conn, &metadata, Some(path), STATUS_DELETED)?;
    }
    remove_file_if_exists(path)?;
    Ok(true)
}

pub fn hide_local_wallpaper(path: &Path) -> Result<()> {
    let conn = open()?;
    let changed = conn.execute(
        "UPDATE wallpapers
         SET status = 'hidden', updated_at = unixepoch()
         WHERE local_path = ?1",
        params![path_str(path)],
    )?;
    if changed == 0 {
        let metadata = local_metadata(path);
        upsert(&conn, &metadata, Some(path), STATUS_HIDDEN)?;
    }
    Ok(())
}

fn local_metadata(path: &Path) -> WallpaperMetadata {
    let stored = path_str(path);
    WallpaperMetadata {
        provider: "local".to_owned(),
        provider_id: stored.clone(),
        search_term: String::new(),
        image_url: stored,
        source_url: None,
        title: None,
        photographer: None,
        photographer_url: None,
        width: None,
        height: None,
        color: None,
        tags: Vec::new(),
        likes: None,
        views: None,
        downloads: None,
        favorites: None,
        category: None,
        purity: None,
        file_size: None,
    }
}

pub fn block_photographer(name: &str, preserve_roots: &[PathBuf]) -> Result<usize> {
    let name = name.trim();
    let conn = open()?;
    conn.execute(
        "INSERT OR IGNORE INTO blocked_photographers (name) VALUES (?1)",
        params![name],
    )?;

    let paths = {
        let mut stmt = conn.prepare(
            "SELECT local_path FROM wallpapers
             WHERE photographer = ?1 COLLATE NOCASE AND local_path IS NOT NULL",
        )?;
        stmt.query_map(params![name], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    conn.execute(
        "UPDATE wallpapers SET status = ?2, updated_at = unixepoch()
         WHERE photographer = ?1 COLLATE NOCASE AND status = ?3",
        params![name, STATUS_BLOCKED, STATUS_DOWNLOADED],
    )?;

    let mut removed = 0;
    for stored in paths {
        let path = PathBuf::from(&stored);
        if preserve_roots.iter().any(|root| path.starts_with(root)) {
            continue;
        }
        if remove_file_if_exists(&path)? {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn unblock_photographer(name: &str) -> Result<bool> {
    let name = name.trim();
    let conn = open()?;
    let removed = conn.execute(
        "DELETE FROM blocked_photographers WHERE name = ?1",
        params![name],
    )?;
    conn.execute(
        "UPDATE wallpapers SET status = 'downloaded', updated_at = unixepoch()
         WHERE photographer = ?1 COLLATE NOCASE AND status = 'blocked'",
        params![name],
    )?;
    Ok(removed > 0)
}

pub fn blocked_photographers() -> Result<Vec<String>> {
    let conn = open()?;
    let mut stmt =
        conn.prepare("SELECT name FROM blocked_photographers ORDER BY name COLLATE NOCASE")?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names)
}

pub fn status_counts() -> Result<Vec<(String, i64)>> {
    let conn = open()?;
    let mut stmt =
        conn.prepare("SELECT status, COUNT(*) FROM wallpapers GROUP BY status ORDER BY status")?;
    let counts = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(counts)
}

fn remove_file_if_exists(path: &Path) -> Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).with_context(|| format!("failed to delete {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    fn lock_data_home(name: &str) -> (MutexGuard<'static, ()>, PathBuf) {
        static LOCK: Mutex<()> = Mutex::new(());
        let guard = LOCK.lock().expect("db test lock");
        let root = std::env::temp_dir().join(format!(
            "caelestia-wallpapers-db-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        unsafe {
            std::env::set_var("XDG_DATA_HOME", root.join("data"));
            std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        }
        (guard, root)
    }

    fn sample(id: &str, photographer: Option<&str>) -> WallpaperMetadata {
        WallpaperMetadata {
            provider: "pexels".to_owned(),
            provider_id: id.to_owned(),
            search_term: "mountains".to_owned(),
            image_url: format!("https://example.com/{id}.jpg"),
            source_url: None,
            title: None,
            photographer: photographer.map(ToOwned::to_owned),
            photographer_url: None,
            width: Some(1920),
            height: Some(1080),
            color: None,
            tags: Vec::new(),
            likes: None,
            views: None,
            downloads: None,
            favorites: None,
            category: None,
            purity: None,
            file_size: None,
        }
    }

    #[test]
    fn hide_keeps_a_local_file_and_delete_removes_a_cached_file() {
        let (_guard, root) = lock_data_home("hide");

        let cached = root.join("cache.jpg");
        std::fs::write(&cached, b"img").unwrap();
        record_download(&sample("3", Some("Jane Doe")), &cached).unwrap();
        assert!(delete_cached_wallpaper(&cached).unwrap());
        assert!(!cached.exists());
        assert!(skip_ids("pexels").unwrap().contains("3"));
        record_download(&sample("3", Some("Jane Doe")), &cached).unwrap();
        assert!(skip_ids("pexels").unwrap().contains("3"));

        let local = root.join("local.jpg");
        std::fs::write(&local, b"img").unwrap();
        hide_local_wallpaper(&local).unwrap();
        assert!(local.exists());
        assert!(hidden_paths().unwrap().contains(&local));

        let kept = root.join("trips").join("4.jpg");
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        std::fs::write(&kept, b"img").unwrap();
        record_download(&sample("4", Some("Jane Doe")), &kept).unwrap();
        assert_eq!(
            block_photographer("jane doe", &[root.join("trips")]).unwrap(),
            0
        );
        assert!(kept.exists());
        assert!(blocked_photographer_keys().unwrap().contains("jane doe"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_term_deletes_its_pictures_and_leaves_other_terms() {
        let (_guard, root) = lock_data_home("term");

        let mountains = root.join("mountains.jpg");
        let lakes = root.join("lakes.jpg");
        let deleted = root.join("deleted.jpg");
        std::fs::write(&mountains, b"img").unwrap();
        std::fs::write(&lakes, b"img").unwrap();
        std::fs::write(&deleted, b"img").unwrap();

        record_download(&sample("mountain-photo", None), &mountains).unwrap();
        let mut lakes_metadata = sample("lake-photo", None);
        lakes_metadata.search_term = "lakes".to_owned();
        record_download(&lakes_metadata, &lakes).unwrap();
        record_download(&sample("deleted-photo", None), &deleted).unwrap();
        delete_cached_wallpaper(&deleted).unwrap();
        record_undersized(&sample("tiny-photo", None)).unwrap();

        assert_eq!(remove_term_pictures("mountains").unwrap(), 1);
        assert!(!mountains.exists());
        assert!(lakes.exists());
        assert!(!deleted.exists());
        let skipped = skip_ids("pexels").unwrap();
        assert!(!skipped.contains("mountain-photo"));
        assert!(skipped.contains("lake-photo"));
        assert!(skipped.contains("deleted-photo"));
        assert!(!skipped.contains("tiny-photo"));
        assert_eq!(remove_term_pictures("lakes").unwrap(), 1);
        assert!(!lakes.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unwanted_terms_lose_their_files_and_a_removed_term_stays_banned() {
        let (_guard, root) = lock_data_home("unwanted");

        let linux = root.join("linux.jpg");
        let mountains = root.join("mountains.jpg");
        let removed = root.join("removed.jpg");
        std::fs::write(&linux, b"img").unwrap();
        std::fs::write(&mountains, b"img").unwrap();
        std::fs::write(&removed, b"img").unwrap();

        let mut linux_metadata = sample("linux-photo", None);
        linux_metadata.search_term = "linux".to_owned();
        record_download(&linux_metadata, &linux).unwrap();
        record_download(&sample("mountain-photo", None), &mountains).unwrap();
        let mut removed_metadata = sample("removed-photo", None);
        removed_metadata.search_term = "linux".to_owned();
        record_download(&removed_metadata, &removed).unwrap();
        delete_cached_wallpaper(&removed).unwrap();

        let wanted = vec!["mountains".to_owned()];
        assert!(!term_is_wanted("linux", &wanted));
        assert!(term_is_wanted("mountains", &wanted));
        assert!(term_is_wanted("  ", &wanted));
        assert_eq!(
            search_term_for_path(&linux).unwrap().as_deref(),
            Some("linux")
        );
        assert_eq!(remove_unwanted_term_pictures(&wanted).unwrap(), 1);
        assert!(!linux.exists());
        assert!(mountains.exists());
        assert!(!removed.exists());
        let skipped = skip_ids("pexels").unwrap();
        assert!(!skipped.contains("linux-photo"));
        assert!(skipped.contains("mountain-photo"));
        assert!(skipped.contains("removed-photo"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
