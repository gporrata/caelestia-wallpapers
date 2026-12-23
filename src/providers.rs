use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::config::{self, Config};
use crate::db;
use crate::frame;
use crate::metadata::WallpaperMetadata;

pub async fn download_all(client: &Client, cfg: &Config) -> Result<Vec<PathBuf>> {
    let mut saved = Vec::new();

    macro_rules! run {
        ($fut:expr) => {
            match $fut.await {
                Ok(mut paths) => saved.append(&mut paths),
                Err(error) => eprintln!("Download error: {error}"),
            }
        };
    }

    if config::configured_key(&cfg.unsplash_api_key).is_some() {
        run!(unsplash(client, cfg));
    }
    if config::configured_key(&cfg.pexels_api_key).is_some() {
        run!(pexels(client, cfg));
    }
    if config::configured_key(&cfg.pixabay_api_key).is_some() {
        run!(pixabay(client, cfg));
    }
    run!(wallhaven(client, cfg));
    Ok(saved)
}

fn random_index(len: usize) -> usize {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos() as usize)
        % len
}

async fn save_image(client: &Client, url: &str, dest: &Path) -> Result<()> {
    let bytes = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dest, &bytes)?;
    Ok(())
}

struct Exclusions {
    ids: HashSet<String>,
    photographers: HashSet<String>,
}

impl Exclusions {
    fn load(provider: &str) -> Result<Self> {
        Ok(Self {
            ids: db::skip_ids(provider)?,
            photographers: db::blocked_photographer_keys()?,
        })
    }

    fn allows(&self, id: &str, photographer: Option<&str>) -> bool {
        !self.ids.contains(id)
            && !photographer
                .is_some_and(|name| self.photographers.contains(&db::photographer_key(name)))
    }
}

fn metadata_meets_frame(cfg: &Config, width: Option<u32>, height: Option<u32>) -> bool {
    match (width, height) {
        (Some(width), Some(height)) => {
            frame::meets_frame(width, height, cfg.min_width, cfg.min_height, cfg.min_aspect)
        }
        _ => true,
    }
}

async fn download(
    client: &Client,
    dir: &Path,
    ext: &str,
    label: &str,
    metadata: &WallpaperMetadata,
    cfg: &Config,
) -> Result<Option<PathBuf>> {
    let dest = dir.join(format!("{}.{ext}", metadata.provider_id));
    if !dest.exists() {
        save_image(client, &metadata.image_url, &dest).await?;
        println!(
            "{label}: downloaded {}",
            dest.file_name().unwrap().to_string_lossy()
        );
    }
    let (width, height) = match image::image_dimensions(&dest) {
        Ok(size) => size,
        Err(error) => {
            let _ = std::fs::remove_file(&dest);
            return Err(error).context(format!("{}: {} is not an image", label, dest.display()));
        }
    };
    if !frame::meets_frame(width, height, cfg.min_width, cfg.min_height, cfg.min_aspect) {
        let _ = std::fs::remove_file(&dest);
        db::record_undersized(metadata)?;
        eprintln!(
            "{label}: skipped {} ({width}x{height}), below the landscape frame",
            metadata.provider_id
        );
        return Ok(None);
    }
    db::record_download(metadata, &dest)?;
    Ok(Some(dest))
}

fn split_tags(tags: &str) -> Vec<String> {
    tags.split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn sized_unsplash_url(url: &str, width: Option<u32>) -> String {
    let edge = if width.unwrap_or(3840) >= 3840 {
        3840
    } else {
        1920
    };
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}w={edge}&fit=max&q=85")
}

#[derive(Deserialize)]
struct UnsplashResponse {
    results: Vec<UnsplashPhoto>,
}

#[derive(Deserialize)]
struct UnsplashPhoto {
    id: String,
    width: Option<u32>,
    height: Option<u32>,
    color: Option<String>,
    description: Option<String>,
    alt_description: Option<String>,
    likes: Option<u64>,
    urls: UnsplashUrls,
    links: Option<UnsplashLinks>,
    user: Option<UnsplashUser>,
}

#[derive(Deserialize)]
struct UnsplashUrls {
    raw: Option<String>,
    full: Option<String>,
}

#[derive(Deserialize)]
struct UnsplashLinks {
    html: Option<String>,
}

#[derive(Deserialize)]
struct UnsplashUser {
    name: Option<String>,
    links: Option<UnsplashUserLinks>,
}

#[derive(Deserialize)]
struct UnsplashUserLinks {
    html: Option<String>,
}

async fn unsplash(client: &Client, cfg: &Config) -> Result<Vec<PathBuf>> {
    let key = config::configured_key(&cfg.unsplash_api_key).context("missing Unsplash key")?;
    const PROVIDER: &str = "unsplash";
    let dir = config::service_dir(PROVIDER)?;
    let mut saved = Vec::new();

    for term in &cfg.terms {
        let resp: UnsplashResponse = client
            .get("https://api.unsplash.com/search/photos")
            .header("Authorization", format!("Client-ID {key}"))
            .query(&[
                ("query", term.as_str()),
                ("per_page", "30"),
                ("orientation", "landscape"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("failed to parse Unsplash response")?;

        let excluded = Exclusions::load(PROVIDER)?;
        let candidates: Vec<_> = resp
            .results
            .iter()
            .filter(|photo| {
                excluded.allows(
                    &photo.id,
                    photo.user.as_ref().and_then(|user| user.name.as_deref()),
                ) && metadata_meets_frame(cfg, photo.width, photo.height)
                    && photo
                        .urls
                        .raw
                        .as_ref()
                        .or(photo.urls.full.as_ref())
                        .is_some()
            })
            .collect();
        if candidates.is_empty() {
            eprintln!("Unsplash: no new results for '{term}'");
            continue;
        }
        let photo = candidates[random_index(candidates.len())];
        let source = photo.urls.raw.clone().or(photo.urls.full.clone()).unwrap();
        let metadata = WallpaperMetadata {
            provider: PROVIDER.to_owned(),
            provider_id: photo.id.clone(),
            search_term: term.clone(),
            image_url: sized_unsplash_url(&source, photo.width),
            source_url: photo.links.as_ref().and_then(|links| links.html.clone()),
            title: photo.description.clone().or(photo.alt_description.clone()),
            photographer: photo.user.as_ref().and_then(|user| user.name.clone()),
            photographer_url: photo
                .user
                .as_ref()
                .and_then(|user| user.links.as_ref())
                .and_then(|links| links.html.clone()),
            width: photo.width,
            height: photo.height,
            color: photo.color.clone(),
            tags: Vec::new(),
            likes: photo.likes,
            views: None,
            downloads: None,
            favorites: None,
            category: None,
            purity: None,
            file_size: None,
        };
        if let Some(path) = download(client, &dir, "jpg", "Unsplash", &metadata, cfg).await? {
            saved.push(path);
        }
    }
    Ok(saved)
}

#[derive(Deserialize)]
struct PexelsResponse {
    photos: Vec<PexelsPhoto>,
}

#[derive(Deserialize)]
struct PexelsPhoto {
    id: u64,
    width: Option<u32>,
    height: Option<u32>,
    url: Option<String>,
    photographer: Option<String>,
    photographer_url: Option<String>,
    avg_color: Option<String>,
    alt: Option<String>,
    src: PexelsSrc,
}

#[derive(Deserialize)]
struct PexelsSrc {
    original: Option<String>,
    large2x: Option<String>,
}

fn pexels_file_url(photo: &PexelsPhoto, cfg: &Config) -> Option<String> {
    let original_fits = metadata_meets_frame(cfg, photo.width, photo.height);
    if original_fits {
        if let Some(url) = &photo.src.original {
            return Some(url.clone());
        }
    }
    photo.src.large2x.clone()
}

async fn pexels(client: &Client, cfg: &Config) -> Result<Vec<PathBuf>> {
    let key = config::configured_key(&cfg.pexels_api_key).context("missing Pexels key")?;
    const PROVIDER: &str = "pexels";
    let dir = config::service_dir(PROVIDER)?;
    let mut saved = Vec::new();

    for term in &cfg.terms {
        let resp: PexelsResponse = client
            .get("https://api.pexels.com/v1/search")
            .header("Authorization", key)
            .query(&[
                ("query", term.as_str()),
                ("per_page", "30"),
                ("orientation", "landscape"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("failed to parse Pexels response")?;

        let excluded = Exclusions::load(PROVIDER)?;
        let candidates: Vec<_> = resp
            .photos
            .iter()
            .filter(|photo| {
                excluded.allows(&photo.id.to_string(), photo.photographer.as_deref())
                    && pexels_file_url(photo, cfg).is_some()
                    && metadata_meets_frame(cfg, photo.width, photo.height)
            })
            .collect();
        if candidates.is_empty() {
            eprintln!("Pexels: no new results for '{term}'");
            continue;
        }
        let photo = candidates[random_index(candidates.len())];
        let metadata = WallpaperMetadata {
            provider: PROVIDER.to_owned(),
            provider_id: photo.id.to_string(),
            search_term: term.clone(),
            image_url: pexels_file_url(photo, cfg).unwrap(),
            source_url: photo.url.clone(),
            title: photo.alt.clone(),
            photographer: photo.photographer.clone(),
            photographer_url: photo.photographer_url.clone(),
            width: photo.width,
            height: photo.height,
            color: photo.avg_color.clone(),
            tags: Vec::new(),
            likes: None,
            views: None,
            downloads: None,
            favorites: None,
            category: None,
            purity: None,
            file_size: None,
        };
        if let Some(path) = download(client, &dir, "jpg", "Pexels", &metadata, cfg).await? {
            saved.push(path);
        }
    }
    Ok(saved)
}

#[derive(Deserialize)]
struct PixabayResponse {
    hits: Vec<PixabayHit>,
}

#[derive(Deserialize)]
struct PixabayHit {
    id: u64,
    #[serde(rename = "pageURL")]
    page_url: Option<String>,
    tags: Option<String>,
    user: Option<String>,
    #[serde(rename = "imageWidth")]
    image_width: Option<u32>,
    #[serde(rename = "imageHeight")]
    image_height: Option<u32>,
    likes: Option<u64>,
    views: Option<u64>,
    downloads: Option<u64>,
    #[serde(rename = "fullHDURL")]
    full_hd_url: Option<String>,
    #[serde(rename = "imageURL")]
    image_url: Option<String>,
}

fn pixabay_file_url(hit: &PixabayHit) -> Option<String> {
    hit.full_hd_url
        .clone()
        .filter(|url| !url.is_empty())
        .or_else(|| hit.image_url.clone().filter(|url| !url.is_empty()))
}

async fn pixabay(client: &Client, cfg: &Config) -> Result<Vec<PathBuf>> {
    let key = config::configured_key(&cfg.pixabay_api_key).context("missing Pixabay key")?;
    const PROVIDER: &str = "pixabay";
    let dir = config::service_dir(PROVIDER)?;
    let mut saved = Vec::new();
    let min_width = cfg.min_width.to_string();
    let min_height = cfg.min_height.to_string();

    for term in &cfg.terms {
        let resp: PixabayResponse = client
            .get("https://pixabay.com/api/")
            .query(&[
                ("key", key),
                ("q", term.as_str()),
                ("per_page", "100"),
                ("image_type", "photo"),
                ("orientation", "horizontal"),
                ("safesearch", "true"),
                ("min_width", min_width.as_str()),
                ("min_height", min_height.as_str()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("failed to parse Pixabay response")?;

        let excluded = Exclusions::load(PROVIDER)?;
        let candidates: Vec<_> = resp
            .hits
            .iter()
            .filter(|hit| {
                excluded.allows(&hit.id.to_string(), hit.user.as_deref())
                    && pixabay_file_url(hit).is_some()
                    && metadata_meets_frame(cfg, hit.image_width, hit.image_height)
            })
            .collect();
        if candidates.is_empty() {
            eprintln!("Pixabay: no new full-size results for '{term}'");
            continue;
        }
        let hit = candidates[random_index(candidates.len())];
        let metadata = WallpaperMetadata {
            provider: PROVIDER.to_owned(),
            provider_id: hit.id.to_string(),
            search_term: term.clone(),
            image_url: pixabay_file_url(hit).unwrap(),
            source_url: hit.page_url.clone(),
            title: None,
            photographer: hit.user.clone(),
            photographer_url: None,
            width: hit.image_width,
            height: hit.image_height,
            color: None,
            tags: hit.tags.as_deref().map(split_tags).unwrap_or_default(),
            likes: hit.likes,
            views: hit.views,
            downloads: hit.downloads,
            favorites: None,
            category: None,
            purity: None,
            file_size: None,
        };
        if let Some(path) = download(client, &dir, "jpg", "Pixabay", &metadata, cfg).await? {
            saved.push(path);
        }
    }
    Ok(saved)
}

#[derive(Deserialize)]
struct WallhavenResponse {
    data: Vec<WallhavenWallpaper>,
}

#[derive(Deserialize)]
struct WallhavenWallpaper {
    id: String,
    path: String,
    url: Option<String>,
    short_url: Option<String>,
    views: Option<u64>,
    favorites: Option<u64>,
    source: Option<String>,
    purity: Option<String>,
    category: Option<String>,
    dimension_x: Option<u32>,
    dimension_y: Option<u32>,
    file_size: Option<u64>,
    colors: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct WallhavenDetailResponse {
    data: WallhavenDetail,
}

#[derive(Deserialize)]
struct WallhavenDetail {
    uploader: Option<WallhavenUploader>,
    #[serde(default)]
    tags: Vec<WallhavenTag>,
}

#[derive(Deserialize)]
struct WallhavenUploader {
    username: Option<String>,
}

#[derive(Deserialize)]
struct WallhavenTag {
    name: String,
}

async fn wallhaven_detail(client: &Client, id: &str, key: Option<&str>) -> Option<WallhavenDetail> {
    let mut req = client.get(format!("https://wallhaven.cc/api/v1/w/{id}"));
    if let Some(key) = key {
        req = req.query(&[("apikey", key)]);
    }
    let resp = req.send().await.ok()?.error_for_status().ok()?;
    resp.json::<WallhavenDetailResponse>()
        .await
        .ok()
        .map(|detail| detail.data)
}

async fn wallhaven(client: &Client, cfg: &Config) -> Result<Vec<PathBuf>> {
    const PROVIDER: &str = "wallhaven";
    let dir = config::service_dir(PROVIDER)?;
    let mut saved = Vec::new();
    let ratios = cfg.wallhaven_ratios.join(",");
    let atleast = format!("{}x{}", cfg.min_width, cfg.min_height);

    for term in &cfg.terms {
        let mut query = vec![
            ("q", term.as_str()),
            ("atleast", atleast.as_str()),
            ("sorting", "relevance"),
            ("categories", "110"),
            ("purity", "100"),
        ];
        if !ratios.is_empty() {
            query.push(("ratios", ratios.as_str()));
        }
        let key_owned;
        if let Some(key) = config::configured_key(&cfg.wallhaven_api_key) {
            key_owned = key.to_owned();
            query.push(("apikey", key_owned.as_str()));
        }

        let resp: WallhavenResponse = client
            .get("https://wallhaven.cc/api/v1/search")
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("failed to parse Wallhaven response")?;

        let excluded = Exclusions::load(PROVIDER)?;
        let candidates: Vec<_> = resp
            .data
            .iter()
            .filter(|wallpaper| {
                excluded.allows(&wallpaper.id, None)
                    && metadata_meets_frame(cfg, wallpaper.dimension_x, wallpaper.dimension_y)
            })
            .collect();
        if candidates.is_empty() {
            eprintln!("Wallhaven: no new results for '{term}'");
            continue;
        }

        let start = random_index(candidates.len());
        let mut chosen = None;
        for offset in 0..candidates.len().min(5) {
            let wallpaper = candidates[(start + offset) % candidates.len()];
            let detail = wallhaven_detail(
                client,
                &wallpaper.id,
                config::configured_key(&cfg.wallhaven_api_key),
            )
            .await;
            let uploader = detail
                .as_ref()
                .and_then(|detail| detail.uploader.as_ref())
                .and_then(|uploader| uploader.username.clone());
            if excluded.allows(&wallpaper.id, uploader.as_deref()) {
                chosen = Some((wallpaper, uploader, detail));
                break;
            }
        }
        let Some((wallpaper, uploader, detail)) = chosen else {
            eprintln!("Wallhaven: no new results for '{term}'");
            continue;
        };
        let ext = wallpaper
            .path
            .rsplit('.')
            .next()
            .unwrap_or("jpg")
            .to_ascii_lowercase();
        let ext = if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
            ext
        } else {
            "jpg".to_owned()
        };
        let metadata = WallpaperMetadata {
            provider: PROVIDER.to_owned(),
            provider_id: wallpaper.id.clone(),
            search_term: term.clone(),
            image_url: wallpaper.path.clone(),
            source_url: wallpaper
                .short_url
                .clone()
                .or(wallpaper.url.clone())
                .or(wallpaper.source.clone().filter(|source| !source.is_empty())),
            title: None,
            photographer_url: uploader
                .as_ref()
                .map(|name| format!("https://wallhaven.cc/user/{name}")),
            photographer: uploader,
            width: wallpaper.dimension_x,
            height: wallpaper.dimension_y,
            color: wallpaper
                .colors
                .as_ref()
                .and_then(|colors| colors.first().cloned()),
            tags: detail
                .map(|detail| detail.tags.into_iter().map(|tag| tag.name).collect())
                .unwrap_or_default(),
            likes: None,
            views: wallpaper.views,
            downloads: None,
            favorites: wallpaper.favorites,
            category: wallpaper.category.clone(),
            purity: wallpaper.purity.clone(),
            file_size: wallpaper.file_size,
        };
        if let Some(path) = download(client, &dir, &ext, "Wallhaven", &metadata, cfg).await? {
            saved.push(path);
        }
    }
    Ok(saved)
}
