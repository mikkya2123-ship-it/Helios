use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, read_response_bytes_limited};
use crate::core::models::ActiveSkin;
use crate::core::paths::{
    atomic_write_bytes, is_windows_reserved_name, sanitize_filename, Paths,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

static SKINS_INDEX_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn lock_skins_index() -> std::sync::MutexGuard<'static, ()> {
    SKINS_INDEX_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

const LOCAL_SKIN_PACK_NAME: &str = "HeliosSkin.zip";
const LOCAL_SKIN_PACK_ENTRY: &str = "file/HeliosSkin.zip";
const DEFAULT_SKIN_NAMES: [&str; 9] = [
    "steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri",
];

const CRAFTY_API: &str = "https://api.crafty.gg/api/v2";
const MINESKIN_API: &str = "https://api.mineskin.org";
const MC_SKINS_UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MAX_SKIN_BYTES: usize = 256 * 1024;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SkinItem {
    pub id: String,
    pub source: String,
    pub name: String,
    pub hash: String,
    pub texture_url: String,
    pub slim: bool,
    pub legacy: bool,
    pub players_count: u64,
    pub views: u64,
    pub upvotes: u64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub saved: bool,
    #[serde(default)]
    pub applied: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SkinSearchResult {
    pub items: Vec<SkinItem>,
    pub page: u32,
    pub per_page: u32,
    pub total: u64,
    pub last_page: u32,
    pub has_more: bool,
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SkinTag {
    pub slug: String,
    pub name: String,
    pub skins_count: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedSkin {
    pub id: String,
    pub name: String,
    pub hash: String,
    pub variant: String,
    pub legacy: bool,
    pub source: String,
    pub saved_at: String,
    pub file_size: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ApplySkinOutcome {
    pub applied_online: bool,
    pub active_skin: ActiveSkin,
    pub message: String,
}

pub fn is_valid_hex_hash(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() >= 32
        && trimmed.len() <= 64
        && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn safe_skin_id(value: &str) -> AppResult<String> {
    let trimmed = value.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 80
        || is_windows_reserved_name(&trimmed)
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(AppError::msg("Некорректный идентификатор скина"));
    }
    Ok(trimmed)
}

pub fn normalize_variant(variant: &str) -> &'static str {
    if variant.trim().eq_ignore_ascii_case("slim") {
        "slim"
    } else {
        "classic"
    }
}

pub fn extract_texture_hash(url: &str) -> Option<String> {
    let lower = url.trim();
    let rest = lower
        .strip_prefix("https://textures.minecraft.net/texture/")
        .or_else(|| lower.strip_prefix("http://textures.minecraft.net/texture/"))?;
    let hash = rest.split(['?', '#', '/']).next()?.trim().to_ascii_lowercase();
    if is_valid_hex_hash(&hash) {
        Some(hash)
    } else {
        None
    }
}

pub fn texture_url_for_hash(hash: &str) -> AppResult<String> {
    let clean = hash.trim().to_ascii_lowercase();
    if !is_valid_hex_hash(&clean) {
        return Err(AppError::msg("Некорректный хеш текстуры скина"));
    }
    Ok(format!("https://textures.minecraft.net/texture/{clean}"))
}

pub fn validate_skin_png(bytes: &[u8]) -> AppResult<(u32, u32)> {
    if bytes.len() < 24 || bytes.len() > MAX_SKIN_BYTES {
        return Err(AppError::msg(
            "Файл скина должен быть PNG не больше 256 КБ",
        ));
    }
    if &bytes[..8] != PNG_SIGNATURE {
        return Err(AppError::msg("Файл не является корректным PNG-изображением"));
    }
    if &bytes[12..16] != b"IHDR" {
        return Err(AppError::msg("Некорректный заголовок PNG-файла"));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width != 64 || (height != 64 && height != 32) {
        return Err(AppError::msg(format!(
            "Размер скина должен быть 64×64 или 64×32 пикселя (получено {width}×{height})"
        )));
    }
    Ok((width, height))
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> AppResult<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || clean.len() % 4 != 0 {
        return Err(AppError::msg("Некорректные данные PNG (base64)"));
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    let last_idx = (clean.len() / 4).saturating_sub(1);
    for (idx, chunk) in clean.chunks_exact(4).enumerate() {
        let a = val(chunk[0]).ok_or_else(|| AppError::msg("Некорректный символ base64"))?;
        let b = val(chunk[1]).ok_or_else(|| AppError::msg("Некорректный символ base64"))?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] == b'=' {
            if idx != last_idx || chunk[3] != b'=' {
                return Err(AppError::msg("Некорректное выравнивание base64"));
            }
        } else {
            let c = val(chunk[2]).ok_or_else(|| AppError::msg("Некорректный символ base64"))?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] == b'=' {
                if idx != last_idx {
                    return Err(AppError::msg("Некорректное выравнивание base64"));
                }
            } else {
                let d = val(chunk[3]).ok_or_else(|| AppError::msg("Некорректный символ base64"))?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn skin_file_path(paths: &Paths, id: &str) -> AppResult<PathBuf> {
    let safe = safe_skin_id(id)?;
    Ok(paths.skins_dir().join(format!("{safe}.png")))
}

fn skin_cache_path(paths: &Paths, hash: &str) -> AppResult<PathBuf> {
    let safe = safe_skin_id(hash)?;
    Ok(paths.cache_dir().join("skins").join(format!("{safe}.png")))
}

pub fn read_saved_skins(paths: &Paths) -> Vec<SavedSkin> {
    let file = paths.skins_index_file();
    let mut list: Vec<SavedSkin> = if file.exists() {
        match std::fs::read_to_string(&file) {
            Ok(t) => match serde_json::from_str(&t) {
                Ok(parsed) => parsed,
                Err(err) => {
                    let backup = file.with_extension(format!(
                        "json.corrupt-{}",
                        Utc::now().timestamp()
                    ));
                    let _ = std::fs::copy(&file, &backup);
                    eprintln!("[helios] corrupt skins.json ({err}), backed up to {}", backup.display());
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        }
    } else {
        Vec::new()
    };
    list.retain(|s| {
        skin_file_path(paths, &s.id)
            .map(|p| p.is_file())
            .unwrap_or(false)
    });
    list
}

fn save_skins_index(paths: &Paths, list: &[SavedSkin]) -> AppResult<()> {
    let file = paths.skins_index_file();
    let bytes = serde_json::to_vec_pretty(list)?;
    atomic_write_bytes(&file, &bytes)
}

fn saved_ids_set(paths: &Paths) -> HashSet<String> {
    read_saved_skins(paths)
        .into_iter()
        .flat_map(|s| [s.id, s.hash])
        .collect()
}

fn connection_error(source: &str, err: &reqwest::Error) -> AppError {
    let detail = if err.is_timeout() {
        "сервер не ответил вовремя"
    } else if err.is_connect() {
        "не удалось установить соединение"
    } else {
        "сетевая ошибка"
    };
    AppError::msg(format!("Не удалось загрузить скины из {source}: {detail}"))
}

async fn get_json_url(url: &str, query: &[(&str, String)], source: &str) -> AppResult<Value> {
    let mut req = client().get(url).timeout(Duration::from_secs(20));
    if !query.is_empty() {
        req = req.query(query);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| connection_error(source, &e))?;
    let status = resp.status();
    if status.as_u16() == 404 {
        return Err(AppError::msg("Не найдено в каталоге скинов"));
    }
    if status.as_u16() == 429 {
        return Err(AppError::msg(
            "Каталог скинов временно ограничил частоту запросов. Подождите пару секунд.",
        ));
    }
    if !status.is_success() {
        return Err(AppError::msg(format!(
            "Каталог {source} вернул HTTP {}",
            status.as_u16()
        )));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| AppError::msg(format!("Некорректный ответ от {source}: {e}")))
}

fn build_crafty_item(
    v: &Value,
    saved: &HashSet<String>,
    active_hash: Option<&str>,
    fallback_author: &str,
) -> Option<SkinItem> {
    if v.get("banned").and_then(|b| b.as_bool()).unwrap_or(false) {
        return None;
    }
    let hash = v.get("hash").and_then(|h| h.as_str())?.trim().to_ascii_lowercase();
    if !is_valid_hex_hash(&hash) {
        return None;
    }
    let texture_url = format!("https://textures.minecraft.net/texture/{hash}");
    let slim = v.get("slim").and_then(|b| b.as_bool()).unwrap_or(false);
    let legacy = v.get("legacy").and_then(|b| b.as_bool()).unwrap_or(false);
    let players_count = v.get("players_count").and_then(|n| n.as_u64()).unwrap_or(0);
    let views = v.get("views_lifetime").and_then(|n| n.as_u64()).unwrap_or(0);
    let upvotes = v.get("upvotes_lifetime").and_then(|n| n.as_u64()).unwrap_or(0);
    let author = v
        .get("first_player")
        .and_then(|p| p.get("username"))
        .and_then(|u| u.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_author)
        .to_string();
    let short = &hash[..8.min(hash.len())];
    let name = if !author.is_empty() {
        format!("Скин {author}")
    } else {
        format!("Скин #{short}")
    };
    Some(SkinItem {
        id: hash.clone(),
        source: "crafty".into(),
        name,
        hash: hash.clone(),
        texture_url,
        slim,
        legacy,
        players_count,
        views,
        upvotes,
        author,
        saved: saved.contains(&hash),
        applied: active_hash == Some(hash.as_str()),
    })
}

async fn search_crafty_trending(
    paths: &Paths,
    days: u32,
    page: u32,
    active_hash: Option<&str>,
) -> AppResult<SkinSearchResult> {
    let page = page.clamp(1, 12);
    let p1 = page * 2 - 1;
    let p2 = page * 2;
    let url = format!("{CRAFTY_API}/skins/trending");
    let q1 = [
        ("days", days.to_string()),
        ("page", p1.to_string()),
        ("limit", "10".into()),
    ];
    let q2 = [
        ("days", days.to_string()),
        ("page", p2.to_string()),
        ("limit", "10".into()),
    ];
    let (r1, r2) = tokio::join!(
        get_json_url(&url, &q1, "Crafty"),
        get_json_url(&url, &q2, "Crafty")
    );
    let first = r1?;
    let second = r2.ok();
    let saved = saved_ids_set(paths);
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for payload in [Some(&first), second.as_ref()].into_iter().flatten() {
        if let Some(arr) = payload.get("data").and_then(|d| d.as_array()) {
            for entry in arr {
                if let Some(item) = build_crafty_item(entry, &saved, active_hash, "") {
                    if seen.insert(item.hash.clone()) {
                        items.push(item);
                    }
                }
            }
        }
    }
    let has_more_second = second
        .as_ref()
        .and_then(|p| p.get("meta"))
        .and_then(|m| m.get("hasMore"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let has_more_first = first
        .get("meta")
        .and_then(|m| m.get("hasMore"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let has_more = if second.is_some() {
        has_more_second && page < 12
    } else {
        has_more_first && page < 12
    };
    let last_page = if has_more { 12 } else { page };
    Ok(SkinSearchResult {
        items,
        page,
        per_page: 20,
        total: 240,
        last_page,
        has_more,
        source: "crafty".into(),
    })
}

async fn search_crafty_tag(
    paths: &Paths,
    tag: &str,
    page: u32,
    active_hash: Option<&str>,
) -> AppResult<SkinSearchResult> {
    let clean_tag = tag.trim().to_ascii_lowercase();
    if clean_tag.is_empty()
        || clean_tag.len() > 48
        || !clean_tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(AppError::msg("Некорректный тег скинов"));
    }
    let page = page.max(1);
    let payload = get_json_url(
        &format!("{CRAFTY_API}/skins"),
        &[
            ("tag", clean_tag),
            ("limit", "20".into()),
            ("page", page.to_string()),
        ],
        "Crafty",
    )
    .await?;
    let saved = saved_ids_set(paths);
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    if let Some(arr) = payload.get("data").and_then(|d| d.as_array()) {
        for entry in arr {
            if let Some(item) = build_crafty_item(entry, &saved, active_hash, "") {
                if seen.insert(item.hash.clone()) {
                    items.push(item);
                }
            }
        }
    }
    let meta = payload.get("meta");
    let total = meta
        .and_then(|m| m.get("total"))
        .and_then(|n| n.as_u64())
        .unwrap_or(items.len() as u64);
    let last_page = meta
        .and_then(|m| m.get("last_page"))
        .and_then(|n| n.as_u64())
        .unwrap_or(page as u64)
        .clamp(1, u32::MAX as u64) as u32;
    let has_more = page < last_page && !items.is_empty();
    Ok(SkinSearchResult {
        items,
        page: page.min(last_page),
        per_page: 20,
        total,
        last_page,
        has_more,
        source: "crafty".into(),
    })
}

async fn search_mineskin(
    paths: &Paths,
    query: &str,
    page: u32,
    limit: u32,
    active_hash: Option<&str>,
) -> AppResult<SkinSearchResult> {
    let page = page.max(1);
    let per_page = limit.clamp(8, 36);
    let trimmed = query.trim();
    let mut params = vec![("size", per_page.to_string())];
    if !trimmed.is_empty() {
        params.push(("filter", trimmed.chars().take(60).collect()));
    }
    let url = format!("{MINESKIN_API}/get/list/{page}");
    let payload = get_json_url(&url, &params, "MineSkin").await?;
    let saved = saved_ids_set(paths);
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    if let Some(arr) = payload.get("skins").and_then(|s| s.as_array()) {
        for entry in arr {
            let raw_url = entry.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let Some(hash) = extract_texture_hash(raw_url) else {
                continue;
            };
            if !seen.insert(hash.clone()) {
                continue;
            }
            let ms_id = entry.get("id").and_then(|n| n.as_u64()).unwrap_or(0);
            let raw_name = entry
                .get("name")
                .and_then(|n| n.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let name = match raw_name {
                Some(n) => n.chars().take(48).collect(),
                None if ms_id > 0 => format!("Скин #{ms_id}"),
                None => format!("Скин #{}", &hash[..8.min(hash.len())]),
            };
            items.push(SkinItem {
                id: hash.clone(),
                source: "mineskin".into(),
                name,
                texture_url: format!("https://textures.minecraft.net/texture/{hash}"),
                slim: false,
                legacy: false,
                players_count: 0,
                views: 0,
                upvotes: 0,
                author: String::new(),
                saved: saved.contains(&hash),
                applied: active_hash == Some(hash.as_str()),
                hash,
            });
        }
    }
    let page_meta = payload.get("page");
    let total = page_meta
        .and_then(|m| m.get("total"))
        .and_then(|n| n.as_u64())
        .unwrap_or(items.len() as u64);
    let last_page = page_meta
        .and_then(|m| m.get("amount"))
        .and_then(|n| n.as_u64())
        .unwrap_or(1)
        .clamp(1, u32::MAX as u64) as u32;
    let has_more = page < last_page && !items.is_empty();
    Ok(SkinSearchResult {
        items,
        page,
        per_page,
        total,
        last_page,
        has_more,
        source: "mineskin".into(),
    })
}

async fn search_player_skins(
    paths: &Paths,
    username: &str,
    active_hash: Option<&str>,
) -> AppResult<SkinSearchResult> {
    let nick = username.trim();
    if nick.is_empty()
        || nick.len() > 16
        || !nick.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(AppError::msg(
            "Введите корректный ник игрока (1–16 латинских букв, цифр или _)",
        ));
    }
    let payload = match get_json_url(&format!("{CRAFTY_API}/players/{nick}"), &[], "Crafty").await {
        Ok(p) => p,
        Err(AppError::Message(m)) if m.contains("Не найдено") => {
            return Ok(SkinSearchResult {
                items: Vec::new(),
                page: 1,
                per_page: 20,
                total: 0,
                last_page: 1,
                has_more: false,
                source: "crafty".into(),
            });
        }
        Err(e) => return Err(e),
    };
    let data = payload.get("data").unwrap_or(&Value::Null);
    let actual_name = data
        .get("username")
        .and_then(|u| u.as_str())
        .unwrap_or(nick);
    let saved = saved_ids_set(paths);
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    if let Some(arr) = data.get("skins").and_then(|s| s.as_array()) {
        for (idx, entry) in arr.iter().enumerate() {
            if let Some(mut item) = build_crafty_item(entry, &saved, active_hash, actual_name) {
                if seen.insert(item.hash.clone()) {
                    item.name = if idx == 0 {
                        actual_name.to_string()
                    } else {
                        format!("{actual_name} (скин {})", idx + 1)
                    };
                    items.push(item);
                }
            }
        }
    }
    let total = items.len() as u64;
    Ok(SkinSearchResult {
        items,
        page: 1,
        per_page: 20,
        total,
        last_page: 1,
        has_more: false,
        source: "crafty".into(),
    })
}

pub async fn search_skins(
    paths: &Paths,
    mode: &str,
    query: &str,
    page: u32,
    limit: u32,
    active_hash: Option<&str>,
) -> AppResult<SkinSearchResult> {
    match mode {
        "trending7" => search_crafty_trending(paths, 7, page, active_hash).await,
        "trending30" => search_crafty_trending(paths, 30, page, active_hash).await,
        "tag" => search_crafty_tag(paths, query, page, active_hash).await,
        "player" => search_player_skins(paths, query, active_hash).await,
        "search" => search_mineskin(paths, query, page, limit, active_hash).await,
        "all" => search_mineskin(paths, "", page, limit, active_hash).await,
        _ => search_crafty_trending(paths, 7, page, active_hash).await,
    }
}

pub async fn fetch_skin_tags() -> AppResult<Vec<SkinTag>> {
    let payload = get_json_url(&format!("{CRAFTY_API}/skins/tags"), &[], "Crafty").await?;
    let mut tags = Vec::new();
    if let Some(arr) = payload.get("data").and_then(|d| d.as_array()) {
        for item in arr {
            let slug = item
                .get("slug")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let name = item
                .get("name")
                .and_then(|s| s.as_str())
                .unwrap_or(&slug)
                .trim()
                .to_string();
            let skins_count = item
                .get("skins_count")
                .and_then(|n| n.as_u64())
                .unwrap_or(0);
            if !slug.is_empty() && skins_count > 0 {
                tags.push(SkinTag {
                    slug,
                    name,
                    skins_count,
                });
            }
        }
    }
    Ok(tags)
}

pub async fn fetch_skin_png_bytes(paths: &Paths, hash: &str) -> AppResult<Vec<u8>> {
    let clean = hash.trim().to_ascii_lowercase();
    if let Ok(saved_path) = skin_file_path(paths, &clean) {
        if saved_path.is_file() {
            if let Ok(meta) = tokio::fs::metadata(&saved_path).await {
                if meta.len() > MAX_SKIN_BYTES as u64 {
                    return Err(AppError::msg("Файл скина превышает 256 КБ"));
                }
            }
            let bytes = tokio::fs::read(&saved_path).await?;
            validate_skin_png(&bytes)?;
            return Ok(bytes);
        }
    }
    let cache_path = skin_cache_path(paths, &clean)?;
    if cache_path.is_file() {
        if let Ok(meta) = tokio::fs::metadata(&cache_path).await {
            if meta.len() <= MAX_SKIN_BYTES as u64 {
                if let Ok(bytes) = tokio::fs::read(&cache_path).await {
                    if validate_skin_png(&bytes).is_ok() {
                        return Ok(bytes);
                    }
                }
            }
        }
    }
    let url = texture_url_for_hash(&clean)?;
    let resp = client()
        .get(&url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| connection_error("textures.minecraft.net", &e))?;
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "Текстура скина недоступна (HTTP {})",
            resp.status().as_u16()
        )));
    }
    let bytes = read_response_bytes_limited(resp, MAX_SKIN_BYTES).await?;
    validate_skin_png(&bytes)?;
    let _ = atomic_write_bytes(&cache_path, &bytes);
    Ok(bytes)
}

pub async fn read_skin_data_url(paths: &Paths, id_or_hash: &str) -> AppResult<String> {
    let bytes = fetch_skin_png_bytes(paths, id_or_hash).await?;
    Ok(format!("data:image/png;base64,{}", base64_encode(&bytes)))
}

pub async fn save_skin_from_hash(
    paths: &Paths,
    hash: &str,
    name: &str,
    variant: &str,
    source: &str,
) -> AppResult<SavedSkin> {
    let clean_hash = safe_skin_id(hash)?;
    let bytes = fetch_skin_png_bytes(paths, &clean_hash).await?;
    let (_, height) = validate_skin_png(&bytes)?;
    let dest = skin_file_path(paths, &clean_hash)?;
    atomic_write_bytes(&dest, &bytes)?;
    let clean_name = name.trim();
    let final_name = if clean_name.is_empty() {
        format!("Скин #{}", &clean_hash[..8.min(clean_hash.len())])
    } else {
        clean_name.chars().take(60).collect()
    };
    let clean_source: String = source.trim().chars().take(32).collect();
    let _guard = lock_skins_index();
    let mut list = read_saved_skins(paths);
    let resolved_source = if clean_source.is_empty() {
        list.iter()
            .find(|s| s.id == clean_hash)
            .map(|s| s.source.clone())
            .unwrap_or_else(|| "crafty".to_string())
    } else {
        clean_source
    };
    let record = SavedSkin {
        id: clean_hash.clone(),
        name: final_name,
        hash: clean_hash.clone(),
        variant: normalize_variant(variant).to_string(),
        legacy: height == 32,
        source: resolved_source,
        saved_at: Utc::now().to_rfc3339(),
        file_size: bytes.len() as u64,
    };
    list.retain(|s| s.id != record.id);
    list.insert(0, record.clone());
    save_skins_index(paths, &list)?;
    Ok(record)
}

pub async fn import_local_skin(
    paths: &Paths,
    name: &str,
    variant: &str,
    png_base64: &str,
) -> AppResult<SavedSkin> {
    let payload = png_base64
        .trim()
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64.trim());
    if payload.len() > 400_000 {
        return Err(AppError::msg("Файл скина превышает допустимый размер (256 КБ)"));
    }
    let bytes = base64_decode(payload)?;
    let (_, height) = validate_skin_png(&bytes)?;
    let hash = sha256_hex(&bytes);
    let dest = skin_file_path(paths, &hash)?;
    atomic_write_bytes(&dest, &bytes)?;
    let clean_name = name.trim();
    let final_name = if clean_name.is_empty() {
        format!("Локальный #{}", &hash[..8])
    } else {
        clean_name.chars().take(60).collect()
    };
    let record = SavedSkin {
        id: hash.clone(),
        name: final_name,
        hash: hash.clone(),
        variant: normalize_variant(variant).to_string(),
        legacy: height == 32,
        source: "local".into(),
        saved_at: Utc::now().to_rfc3339(),
        file_size: bytes.len() as u64,
    };
    let _guard = lock_skins_index();
    let mut list = read_saved_skins(paths);
    list.retain(|s| s.id != record.id);
    list.insert(0, record.clone());
    save_skins_index(paths, &list)?;
    Ok(record)
}

pub fn delete_saved_skin(paths: &Paths, skin_id: &str) -> AppResult<Vec<SavedSkin>> {
    let safe = safe_skin_id(skin_id)?;
    let path = skin_file_path(paths, &safe)?;
    if path.is_file() {
        std::fs::remove_file(&path)?;
    }
    let _guard = lock_skins_index();
    let mut list = read_saved_skins(paths);
    list.retain(|s| s.id != safe);
    save_skins_index(paths, &list)?;
    Ok(list)
}

pub async fn export_skin_to_downloads(paths: &Paths, hash_or_id: &str, name: &str) -> AppResult<String> {
    let bytes = fetch_skin_png_bytes(paths, hash_or_id).await?;
    let downloads = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .ok_or_else(|| AppError::msg("Не удалось найти папку «Загрузки»"))?;
    tokio::fs::create_dir_all(&downloads).await?;
    let stem: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(48)
        .collect();
    let stem = if stem.is_empty() || is_windows_reserved_name(&stem) {
        "helios-skin".to_string()
    } else {
        stem
    };
    let mut idx = 1u32;
    loop {
        let candidate = if idx == 1 {
            format!("{stem}.png")
        } else {
            format!("{stem} ({idx}).png")
        };
        let filename = sanitize_filename(&candidate)?;
        let dest = downloads.join(&filename);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
        {
            Ok(mut file) => {
                file.write_all(&bytes)?;
                return Ok(dest.to_string_lossy().to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && idx < 999 => {
                idx += 1;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

pub fn write_active_skin_copy(paths: &Paths, bytes: &[u8]) -> AppResult<PathBuf> {
    let active_file = paths.skins_dir().join("active.png");
    atomic_write_bytes(&active_file, bytes)?;
    Ok(active_file)
}

pub async fn upload_skin_to_minecraft(
    access_token: &str,
    variant: &str,
    png_bytes: &[u8],
) -> AppResult<()> {
    let variant = normalize_variant(variant);
    let boundary = format!("----HeliosSkin{}", Uuid::new_v4().simple());
    let mut body: Vec<u8> = Vec::with_capacity(png_bytes.len() + 512);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"variant\"\r\n\r\n");
    body.extend_from_slice(variant.as_bytes());
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: image/png\r\n\r\n");
    body.extend_from_slice(png_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let resp = client()
        .post(MC_SKINS_UPLOAD_URL)
        .timeout(Duration::from_secs(30))
        .bearer_auth(access_token)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| connection_error("Minecraft Services", &e))?;

    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    if status.as_u16() == 401 {
        return Err(AppError::msg(
            "Сессия Microsoft истекла. Войдите в аккаунт снова, чтобы сменить скин.",
        ));
    }
    if status.as_u16() == 429 {
        return Err(AppError::msg(
            "Слишком частая смена скина. Подождите минуту и попробуйте снова.",
        ));
    }
    let text = resp.text().await.unwrap_or_default();
    let short: String = text.chars().take(180).collect();
    Err(AppError::msg(format!(
        "Minecraft Services не принял скин (HTTP {}): {short}",
        status.as_u16()
    )))
}

fn parse_snapshot_yw(version_id: &str) -> Option<(u32, u32)> {
    let bytes = version_id.as_bytes();
    if bytes.len() < 6 || bytes[2] != b'w' {
        return None;
    }
    let y = version_id.get(0..2)?.parse::<u32>().ok()?;
    let w = version_id.get(3..5)?.parse::<u32>().ok()?;
    Some((y, w))
}

fn parse_mc_version(version_id: &str) -> (u32, u32, u32) {
    if let Some((y, w)) = parse_snapshot_yw(version_id) {
        if y >= 25 && w >= 31 || y >= 26 {
            return (1, 21, 9);
        }
        if y > 22 || (y == 22 && w >= 45) {
            return (1, 19, 3);
        }
        if y >= 18 {
            return (1, 13, 0);
        }
        return (1, 12, 2);
    }
    if version_id.starts_with("rd-")
        || version_id.starts_with("a1.")
        || version_id.starts_with("b1.")
        || version_id.starts_with("c0.")
    {
        return (1, 8, 9);
    }
    let mut parts = version_id.split('.').map(|seg| {
        let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<u32>().unwrap_or(0)
    });
    let maj = parts.next().unwrap_or(1);
    let min = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    (maj, min, patch)
}

fn uses_modern_player_paths(version_id: &str) -> bool {
    let (maj, min, patch) = parse_mc_version(version_id);
    maj >= 26 || (maj == 1 && (min > 19 || (min == 19 && patch >= 3)))
}

fn uses_file_prefix_in_options(version_id: &str) -> bool {
    let (maj, min, _) = parse_mc_version(version_id);
    maj >= 26 || (maj == 1 && min >= 13)
}

fn build_skin_pack_mcmeta(version_id: &str) -> String {
    let (maj, min, patch) = parse_mc_version(version_id);
    let desc = "Локальный скин Helios";
    if maj >= 26 || (maj == 1 && (min > 21 || (min == 21 && patch >= 9))) {
        let pack_format = if maj >= 26 {
            84
        } else if patch >= 11 {
            75
        } else {
            69
        };
        serde_json::json!({
            "pack": {
                "description": desc,
                "pack_format": pack_format,
                "min_format": [69, 0],
                "max_format": [999, 0]
            }
        })
        .to_string()
    } else if maj == 1 && (min > 20 || (min == 20 && patch >= 2)) {
        let pack_format = match (min, patch) {
            (21, p) if p >= 7 => 64,
            (21, 6) => 63,
            (21, 5) => 55,
            (21, 4) => 46,
            (21, p) if p >= 2 => 42,
            (21, _) => 34,
            (20, p) if p >= 5 => 32,
            (20, p) if p >= 3 => 22,
            _ => 18,
        };
        serde_json::json!({
            "pack": {
                "description": desc,
                "pack_format": pack_format,
                "supported_formats": [1, 999]
            }
        })
        .to_string()
    } else {
        let pack_format = match (min, patch) {
            (20, _) => 15,
            (19, 4) => 13,
            (19, 3) => 12,
            (19, _) => 9,
            (18, _) => 8,
            (17, _) => 7,
            (16, p) if p >= 2 => 6,
            (15, _) | (16, _) => 5,
            (13, _) | (14, _) => 4,
            (11, _) | (12, _) => 3,
            (9, _) | (10, _) => 2,
            _ => 1,
        };
        serde_json::json!({
            "pack": {
                "description": desc,
                "pack_format": pack_format
            }
        })
        .to_string()
    }
}

fn build_skin_pack_zip(version_id: &str, png_bytes: &[u8]) -> AppResult<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let mcmeta = build_skin_pack_mcmeta(version_id);
        zip.start_file("pack.mcmeta", opts)
            .map_err(|e| AppError::msg(format!("Не удалось создать pack.mcmeta: {e}")))?;
        zip.write_all(mcmeta.as_bytes())?;

        if uses_modern_player_paths(version_id) {
            for name in DEFAULT_SKIN_NAMES {
                for dir in ["wide", "slim"] {
                    let entry = format!("assets/minecraft/textures/entity/player/{dir}/{name}.png");
                    zip.start_file(entry, opts)
                        .map_err(|e| AppError::msg(format!("Не удалось упаковать скин: {e}")))?;
                    zip.write_all(png_bytes)?;
                }
            }
        } else {
            for name in ["steve", "alex"] {
                let entry = format!("assets/minecraft/textures/entity/{name}.png");
                zip.start_file(entry, opts)
                    .map_err(|e| AppError::msg(format!("Не удалось упаковать скин: {e}")))?;
                zip.write_all(png_bytes)?;
            }
        }
        zip.finish()
            .map_err(|e| AppError::msg(format!("Не удалось завершить zip скина: {e}")))?;
    }
    Ok(buf.into_inner())
}

fn detect_skin_mods(game_dir: &Path) -> (bool, bool) {
    let mods_dir = game_dir.join("mods");
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return (false, false);
    };
    let mut has_csl = false;
    let mut has_offlineskins = false;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.ends_with(".jar") {
            continue;
        }
        if name.contains("customskinloader") {
            has_csl = true;
        }
        if name.contains("offlineskins") {
            has_offlineskins = true;
        }
    }
    (has_csl, has_offlineskins)
}

fn set_pack_enabled_in_options_for_version(
    game_dir: &Path,
    version_id: &str,
    enable: bool,
) -> AppResult<()> {
    let modern_prefix = uses_file_prefix_in_options(version_id);
    let active_entry = if modern_prefix {
        LOCAL_SKIN_PACK_ENTRY
    } else {
        LOCAL_SKIN_PACK_NAME
    };
    let options_path = game_dir.join("options.txt");
    if !options_path.exists() {
        if !enable {
            return Ok(());
        }
        let arr = if modern_prefix {
            serde_json::to_string(&vec!["vanilla", active_entry]).unwrap_or_default()
        } else {
            serde_json::to_string(&vec![active_entry]).unwrap_or_default()
        };
        return atomic_write_bytes(&options_path, format!("resourcePacks:{arr}\n").as_bytes());
    }
    let raw_bytes = std::fs::read(&options_path)?;
    let raw = String::from_utf8_lossy(&raw_bytes);
    let newline = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut found = false;
    let mut changed = false;
    let mut out_lines: Vec<String> = Vec::new();

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("resourcePacks:") {
            found = true;
            if let Ok(mut list) = serde_json::from_str::<Vec<String>>(rest.trim()) {
                let had_target = list.iter().any(|x| x == active_entry);
                let had_any = list
                    .iter()
                    .any(|x| x == LOCAL_SKIN_PACK_ENTRY || x == LOCAL_SKIN_PACK_NAME);
                if enable {
                    if modern_prefix && list.is_empty() {
                        list.push("vanilla".to_string());
                        changed = true;
                    }
                    if had_any && !had_target {
                        list.retain(|x| x != LOCAL_SKIN_PACK_ENTRY && x != LOCAL_SKIN_PACK_NAME);
                        changed = true;
                    }
                    if !had_target {
                        list.push(active_entry.to_string());
                        changed = true;
                    }
                } else if had_any {
                    list.retain(|x| x != LOCAL_SKIN_PACK_ENTRY && x != LOCAL_SKIN_PACK_NAME);
                    changed = true;
                }
                let encoded = serde_json::to_string(&list).unwrap_or_else(|_| rest.to_string());
                out_lines.push(format!("resourcePacks:{encoded}"));
            } else {
                out_lines.push(line.to_string());
            }
        } else {
            out_lines.push(line.to_string());
        }
    }

    if !found && enable {
        let arr = if modern_prefix {
            serde_json::to_string(&vec!["vanilla", active_entry]).unwrap_or_default()
        } else {
            serde_json::to_string(&vec![active_entry]).unwrap_or_default()
        };
        out_lines.push(format!("resourcePacks:{arr}"));
        changed = true;
    }

    if !changed {
        return Ok(());
    }
    let mut content = out_lines.join(newline);
    if raw.ends_with('\n') || !raw.is_empty() {
        content.push_str(newline);
    }
    atomic_write_bytes(&options_path, content.as_bytes())
}

#[cfg(test)]
fn set_pack_enabled_in_options(game_dir: &Path, pack_entry: &str, enable: bool) -> AppResult<()> {
    let ver = if pack_entry == LOCAL_SKIN_PACK_NAME {
        "1.12.2"
    } else {
        "1.21.4"
    };
    set_pack_enabled_in_options_for_version(game_dir, ver, enable)
}

fn local_skin_marker_file(game_dir: &Path) -> PathBuf {
    game_dir.join(".helios").join("local_skin_files.json")
}

fn cleanup_mod_skin_files(game_dir: &Path) {
    let marker = local_skin_marker_file(game_dir);
    if let Ok(text) = std::fs::read_to_string(&marker) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&text) {
            let paths = Paths {
                base: game_dir.to_path_buf(),
            };
            for rel in list {
                if let Ok(target) = paths.safe_relative(game_dir, &rel) {
                    if target.is_file() {
                        let _ = std::fs::remove_file(&target);
                    }
                }
            }
        }
    }
    if marker.exists() {
        let _ = std::fs::remove_file(&marker);
    }
}

fn cleanup_local_skin_pack(game_dir: &Path) -> AppResult<()> {
    cleanup_mod_skin_files(game_dir);
    let pack_path = game_dir.join("resourcepacks").join(LOCAL_SKIN_PACK_NAME);
    if pack_path.exists() {
        let _ = std::fs::remove_file(&pack_path);
    }
    set_pack_enabled_in_options_for_version(game_dir, "1.21.4", false)
}

/// Applies the instance-specific saved skin (when set) or the global active skin (`active.png`)
/// to an instance on launch for offline singleplayer sessions.
pub fn sync_local_skin_for_launch(
    paths: &Paths,
    game_dir: &Path,
    version_id: &str,
    session_kind: &str,
    player_name: &str,
    skin_id_override: Option<&str>,
) -> AppResult<()> {
    if session_kind != "offline" {
        return cleanup_local_skin_pack(game_dir);
    }

    let mut chosen_path: Option<PathBuf> = None;
    if let Some(override_id) = skin_id_override.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(p) = skin_file_path(paths, override_id) {
            if p.is_file() {
                chosen_path = Some(p);
            }
        }
    }
    let skin_path = chosen_path.unwrap_or_else(|| paths.skins_dir().join("active.png"));
    let Ok(meta) = std::fs::metadata(&skin_path) else {
        return cleanup_local_skin_pack(game_dir);
    };
    if meta.len() > MAX_SKIN_BYTES as u64 {
        return cleanup_local_skin_pack(game_dir);
    }
    let Ok(bytes) = std::fs::read(&skin_path) else {
        return cleanup_local_skin_pack(game_dir);
    };
    if validate_skin_png(&bytes).is_err() {
        return cleanup_local_skin_pack(game_dir);
    }

    let (has_csl, has_offlineskins) = detect_skin_mods(game_dir);
    if has_csl || has_offlineskins {
        let safe_name = sanitize_filename(&format!("{player_name}.png"))?;
        let mut written_rels: Vec<String> = Vec::new();
        if has_csl {
            let rel = format!("CustomSkinLoader/LocalSkin/skins/{safe_name}");
            let dest = paths.safe_relative(game_dir, &rel)?;
            atomic_write_bytes(&dest, &bytes)?;
            written_rels.push(rel);
        }
        if has_offlineskins {
            let rel = format!("cachedImages/skins/{safe_name}");
            let dest = paths.safe_relative(game_dir, &rel)?;
            atomic_write_bytes(&dest, &bytes)?;
            written_rels.push(rel);
        }
        let pack_path = game_dir.join("resourcepacks").join(LOCAL_SKIN_PACK_NAME);
        if pack_path.exists() {
            let _ = std::fs::remove_file(&pack_path);
        }
        let _ = set_pack_enabled_in_options_for_version(game_dir, version_id, false);
        let marker = local_skin_marker_file(game_dir);
        let _ = atomic_write_bytes(&marker, &serde_json::to_vec(&written_rels)?);
        return Ok(());
    }

    cleanup_mod_skin_files(game_dir);
    let zip_bytes = build_skin_pack_zip(version_id, &bytes)?;
    let pack_path = game_dir.join("resourcepacks").join(LOCAL_SKIN_PACK_NAME);
    atomic_write_bytes(&pack_path, &zip_bytes)?;
    set_pack_enabled_in_options_for_version(game_dir, version_id, true)
}

#[cfg(test)]
mod local_skin_tests {
    use super::*;

    #[test]
    fn pack_mcmeta_matches_minecraft_eras() {
        let old: Value = serde_json::from_str(&build_skin_pack_mcmeta("1.16.5")).unwrap();
        assert_eq!(old["pack"]["pack_format"], 6);
        assert!(old["pack"].get("supported_formats").is_none());

        let mid: Value = serde_json::from_str(&build_skin_pack_mcmeta("1.21.4")).unwrap();
        assert_eq!(mid["pack"]["pack_format"], 46);
        assert!(mid["pack"].get("supported_formats").is_some());

        let modern: Value = serde_json::from_str(&build_skin_pack_mcmeta("26.4.1")).unwrap();
        assert_eq!(modern["pack"]["pack_format"], 84);
        assert!(modern["pack"].get("supported_formats").is_none());
        assert_eq!(modern["pack"]["min_format"], serde_json::json!([69, 0]));
        assert_eq!(modern["pack"]["max_format"], serde_json::json!([999, 0]));
    }

    #[test]
    fn options_txt_enables_and_cleans_up_pack_without_losing_lines() {
        let dir = std::env::temp_dir().join(format!("helios-skin-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let opt = dir.join("options.txt");
        std::fs::write(
            &opt,
            "lang:ru_ru\nresourcePacks:[\"vanilla\",\"file/Other.zip\"]\nfov:0.5\n",
        )
        .unwrap();

        set_pack_enabled_in_options(&dir, LOCAL_SKIN_PACK_ENTRY, true).unwrap();
        let enabled = std::fs::read_to_string(&opt).unwrap();
        assert!(enabled.contains("lang:ru_ru"));
        assert!(enabled.contains("fov:0.5"));
        assert!(enabled.contains("\"file/Other.zip\""));
        assert!(enabled.contains("\"file/HeliosSkin.zip\""));

        set_pack_enabled_in_options(&dir, LOCAL_SKIN_PACK_ENTRY, false).unwrap();
        let disabled = std::fs::read_to_string(&opt).unwrap();
        assert!(disabled.contains("\"file/Other.zip\""));
        assert!(!disabled.contains("HeliosSkin.zip"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip_contains_expected_paths_for_old_and_new_versions() {
        let fake_png = b"png";
        let old_zip = build_skin_pack_zip("1.19.2", fake_png).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(old_zip)).unwrap();
        assert!(archive.by_name("assets/minecraft/textures/entity/steve.png").is_ok());
        assert!(archive.by_name("assets/minecraft/textures/entity/alex.png").is_ok());

        let new_zip = build_skin_pack_zip("26.4.1", fake_png).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(new_zip)).unwrap();
        assert!(archive
            .by_name("assets/minecraft/textures/entity/player/wide/steve.png")
            .is_ok());
        assert!(archive
            .by_name("assets/minecraft/textures/entity/player/slim/zuri.png")
            .is_ok());
    }
}
