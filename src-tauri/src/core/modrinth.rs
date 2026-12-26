use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, download_verified, HashKind};
use crate::core::models::Instance;
use crate::core::paths::{sanitize_filename, Paths};
use crate::core::progress::Progress;
use chrono::Utc;
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const MODRINTH_API: &str = "https://api.modrinth.com/v2";

fn safe_api_id(value: &str) -> AppResult<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 96
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::msg("Некорректный идентификатор Modrinth"));
    }
    Ok(trimmed)
}

fn is_modrinth_cdn_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    host == "cdn.modrinth.com" || host.ends_with(".modrinth.com") || host.ends_with(".modrinth.tech")
}

fn is_helios_internal_path(rel: &str) -> bool {
    let norm = rel.replace('\\', "/");
    let trimmed = norm.trim_start_matches("./");
    trimmed.eq_ignore_ascii_case(".helios")
        || trimmed.to_ascii_lowercase().starts_with(".helios/")
}

fn connection_error(action: &str, error: &reqwest::Error) -> AppError {
    let reason = if error.is_timeout() {
        "сервер не ответил вовремя"
    } else if error.is_connect() {
        "не удалось установить соединение"
    } else {
        "сетевая ошибка"
    };
    AppError::msg(format!(
        "{action}: {reason}. Проверьте подключение к интернету и повторите запрос."
    ))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
pub struct ModrinthHit {
    pub project_id: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub display_categories: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub date_modified: String,
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub color: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
pub struct ModrinthSearchResult {
    #[serde(default)]
    pub hits: Vec<ModrinthHit>,
    #[serde(default)]
    pub offset: u32,
    #[serde(default)]
    pub limit: u32,
    #[serde(default)]
    pub total_hits: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
pub struct ModrinthGalleryImage {
    pub url: String,
    #[serde(default)]
    pub featured: Option<bool>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
pub struct ModrinthProject {
    pub id: String,
    #[serde(default)]
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub additional_categories: Vec<String>,
    #[serde(default)]
    pub client_side: String,
    #[serde(default)]
    pub server_side: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub gallery: Vec<ModrinthGalleryImage>,
    #[serde(default)]
    pub license: Option<Value>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub issues_url: Option<String>,
    #[serde(default)]
    pub published: String,
    #[serde(default)]
    pub updated: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ModrinthHashes {
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub sha512: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
pub struct ModrinthFile {
    pub filename: String,
    pub url: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub hashes: ModrinthHashes,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
pub struct ModrinthVersion {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub files: Vec<ModrinthFile>,
    #[serde(default)]
    pub dependencies: Vec<Value>,
}

impl ModrinthVersion {
    pub fn primary_file(&self) -> Option<&ModrinthFile> {
        self.files
            .iter()
            .find(|f| f.primary)
            .or_else(|| self.files.first())
    }
}

fn validate_project_type(project_type: &str) -> AppResult<&str> {
    match project_type {
        "mod" | "modpack" | "resourcepack" | "shader" | "datapack" => Ok(project_type),
        other => Err(AppError::msg(format!(
            "Неизвестный тип контента SolsticeMods: {other}"
        ))),
    }
}

fn loader_allowed(project_type: &str) -> bool {
    matches!(project_type, "mod" | "modpack")
}

pub async fn search(
    query: &str,
    project_type: &str,
    loader: &str,
    game_version: &str,
    index: &str,
    offset: u32,
    limit: u32,
) -> AppResult<ModrinthSearchResult> {
    let project_type = validate_project_type(project_type)?;
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
    if loader_allowed(project_type) && !loader.trim().is_empty() {
        facets.push(vec![format!("categories:{}", loader.trim())]);
    }
    if !game_version.trim().is_empty() {
        facets.push(vec![format!("versions:{}", game_version.trim())]);
    }
    let facets_json = serde_json::to_string(&facets)?;
    let sort_index = match index {
        "downloads" | "follows" | "newest" | "updated" => index,
        _ => "relevance",
    };
    let limit = limit.clamp(1, 40);
    let params = vec![
        ("query", query.to_string()),
        ("facets", facets_json),
        ("index", sort_index.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
    ];
    let resp = client()
        .get(format!("{MODRINTH_API}/search"))
        .query(&params)
        .send()
        .await
        .map_err(|e| connection_error("Не удалось связаться с Modrinth", &e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        if status.as_u16() == 429 {
            return Err(AppError::msg(
                "Modrinth временно ограничил частоту запросов. Повторите через несколько секунд.",
            ));
        }
        return Err(AppError::msg(format!(
            "Modrinth вернул HTTP {}: {}",
            status.as_u16(),
            text.chars().take(200).collect::<String>()
        )));
    }
    resp.json::<ModrinthSearchResult>()
        .await
        .map_err(|e| AppError::msg(format!("Некорректный ответ каталога Modrinth: {e}")))
}

pub async fn project(project_id: &str) -> AppResult<ModrinthProject> {
    let id = safe_api_id(project_id)?;
    let resp = client()
        .get(format!("{MODRINTH_API}/project/{id}"))
        .send()
        .await
        .map_err(|e| connection_error("Не удалось связаться с Modrinth", &e))?;
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "Проект Modrinth «{id}» недоступен (HTTP {})",
            resp.status().as_u16()
        )));
    }
    resp.json::<ModrinthProject>()
        .await
        .map_err(|e| AppError::msg(format!("Некорректные данные проекта: {e}")))
}

async fn project_versions_capped(
    project_id: &str,
    game_version: &str,
    loader: &str,
    project_type: &str,
    cap: usize,
) -> AppResult<Vec<ModrinthVersion>> {
    let id = safe_api_id(project_id)?;
    validate_project_type(project_type)?;
    let mut params: Vec<(&str, String)> = Vec::new();
    if !game_version.trim().is_empty() {
        params.push(("game_versions", serde_json::to_string(&vec![game_version.trim()])?));
    }
    if loader_allowed(project_type) && !loader.trim().is_empty() {
        params.push(("loaders", serde_json::to_string(&vec![loader.trim()])?));
    }
    let mut req = client().get(format!("{MODRINTH_API}/project/{id}/version"));
    if !params.is_empty() {
        req = req.query(&params);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| connection_error("Не удалось получить версии проекта", &e))?;
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "Список версий проекта недоступен (HTTP {})",
            resp.status().as_u16()
        )));
    }
    let mut versions: Vec<ModrinthVersion> = resp
        .json()
        .await
        .map_err(|e| AppError::msg(format!("Некорректный список версий: {e}")))?;
    versions.truncate(cap);
    Ok(versions)
}

pub async fn project_versions(
    project_id: &str,
    game_version: &str,
    loader: &str,
    project_type: &str,
) -> AppResult<Vec<ModrinthVersion>> {
    project_versions_capped(project_id, game_version, loader, project_type, 60).await
}

/// Fetches compatible versions and falls back `quilt -> fabric` when no native Quilt build exists.
pub async fn project_versions_with_fallback(
    project_id: &str,
    game_version: &str,
    loader: &str,
    project_type: &str,
) -> AppResult<Vec<ModrinthVersion>> {
    let versions = project_versions(project_id, game_version, loader, project_type).await?;
    if versions.is_empty()
        && loader_allowed(project_type)
        && loader.trim().eq_ignore_ascii_case("quilt")
    {
        return project_versions(project_id, game_version, "fabric", project_type).await;
    }
    Ok(versions)
}

async fn project_versions_with_fallback_all(
    project_id: &str,
    game_version: &str,
    loader: &str,
    project_type: &str,
) -> AppResult<Vec<ModrinthVersion>> {
    let versions = project_versions_capped(project_id, game_version, loader, project_type, 600).await?;
    if versions.is_empty()
        && loader_allowed(project_type)
        && loader.trim().eq_ignore_ascii_case("quilt")
    {
        return project_versions_capped(project_id, game_version, "fabric", project_type, 600).await;
    }
    Ok(versions)
}

fn version_matches_instance(ver: &ModrinthVersion, instance: &Instance, project_type: &str) -> bool {
    let mc_ok = ver.game_versions.is_empty()
        || ver
            .game_versions
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&instance.version_id));
    if !mc_ok {
        return false;
    }
    if !loader_allowed(project_type) || ver.loaders.is_empty() {
        return true;
    }
    let want = instance.loader.trim().to_ascii_lowercase();
    ver.loaders.iter().any(|l| {
        let ll = l.to_ascii_lowercase();
        ll == want || (want == "quilt" && ll == "fabric")
    })
}

pub(crate) fn read_any_mod_id(jar_path: &std::path::Path) -> Option<String> {
    let file = std::fs::File::open(jar_path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    if let Ok(entry) = zip.by_name("fabric.mod.json") {
        let mut raw = String::new();
        if entry.take(64 * 1024).read_to_string(&mut raw).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(id) = val
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty() && s != "minecraft" && s != "fabricloader" && s != "java")
                {
                    return Some(id);
                }
            }
        }
    }
    if let Ok(entry) = zip.by_name("quilt.mod.json") {
        let mut raw = String::new();
        if entry.take(64 * 1024).read_to_string(&mut raw).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(id) = val
                    .pointer("/quilt_loader/id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty() && s != "minecraft" && s != "quilt_loader" && s != "java")
                {
                    return Some(id);
                }
            }
        }
    }
    for toml_path in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(entry) = zip.by_name(toml_path) {
            let mut raw = String::new();
            if entry.take(64 * 1024).read_to_string(&mut raw).is_ok() {
                for line in raw.lines() {
                    let trimmed = line.split('#').next().unwrap_or("").trim();
                    if let Some(rest) = trimmed.strip_prefix("modId") {
                        let rhs = rest.trim_start().strip_prefix('=').unwrap_or("").trim();
                        let id = rhs.trim_matches(|c| c == '"' || c == '\'').trim().to_ascii_lowercase();
                        if !id.is_empty() && !matches!(id.as_str(), "minecraft" | "forge" | "neoforge" | "java") {
                            return Some(id);
                        }
                    }
                }
            }
        }
    }
    None
}

fn move_to_disabled_mods(
    paths: &Paths,
    instance_dir: &std::path::Path,
    filename: &str,
) -> AppResult<String> {
    let safe_name = sanitize_filename(filename)?;
    let src = paths.safe_relative(&instance_dir.join("mods"), &safe_name)?;
    if !src.is_file() {
        return Err(AppError::msg(format!("Файл «{safe_name}» не найден в папке mods")));
    }
    let disabled_dir = instance_dir.join(".helios").join("disabled_mods");
    std::fs::create_dir_all(&disabled_dir)?;
    let mut dest_name = safe_name.clone();
    let mut dest = disabled_dir.join(&dest_name);
    if dest.exists() {
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        if let Some(stem) = safe_name.strip_suffix(".jar") {
            dest_name = format!("{stem}-{stamp}.jar");
        } else {
            dest_name = format!("{safe_name}-{stamp}");
        }
        dest = disabled_dir.join(&dest_name);
    }
    if std::fs::rename(&src, &dest).is_err() {
        std::fs::copy(&src, &dest)?;
        let _ = std::fs::remove_file(&src);
    }
    Ok(dest_name)
}

/// Safely disables a mod by moving it from `mods/` to `.helios/disabled_mods/` (reversible).
pub async fn disable_mod(
    paths: &Paths,
    instance_id: &str,
    filename: &str,
) -> AppResult<(String, Vec<InstalledMod>)> {
    let safe_name = sanitize_filename(filename)?;
    let instance_dir = paths.instance_dir(instance_id);
    let paths_clone = paths.clone();
    let dir_clone = instance_dir.clone();
    let name_clone = safe_name.clone();
    let moved_to = tokio::task::spawn_blocking(move || {
        move_to_disabled_mods(&paths_clone, &dir_clone, &name_clone)
    })
    .await
    .map_err(|e| AppError::msg(format!("Не удалось отключить мод: {e}")))??;

    let mut tracked = read_tracked_mods(&instance_dir);
    tracked.retain(|m| !(m.project_type == "mod" && m.filename.eq_ignore_ascii_case(&safe_name)));
    save_installed_mods(&instance_dir, &tracked)?;
    Ok((moved_to, read_installed_mods(paths, instance_id)))
}

fn slug_candidates(raw: &str, loader: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        let t = s.trim().to_ascii_lowercase();
        if !t.is_empty() && safe_api_id(&t).is_ok() && !out.iter().any(|x| x == &t) {
            out.push(t);
        }
    };

    let norm = crate::core::crash::normalize_mod_slug(raw);
    let loader_norm = loader.trim().to_ascii_lowercase();

    // Loader-specific priority aliases
    if loader_norm == "quilt" && norm == "fabric-api" {
        push("qsl".into());
    } else if matches!(loader_norm.as_str(), "forge" | "neoforge") {
        match norm.as_str() {
            "fabric-language-kotlin" => push("kotlin-for-forge".into()),
            "sodium" => push("embeddium".into()),
            "iris" => push("oculus".into()),
            "fabric-api" => push("forgified-fabric-api".into()),
            _ => {}
        }
    }

    push(norm.clone());
    let cleaned = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '\'' | '"' | '`' | ',' | ';' | ':' | ')' | '(' | '[' | ']'));
    let cleaned = cleaned.split('@').next().unwrap_or(cleaned).trim();
    push(cleaned.to_string());
    push(cleaned.replace('_', "-"));
    push(cleaned.replace('-', "_"));
    push(norm.replace('-', "_"));
    push(norm.replace('_', "-"));
    if matches!(loader_norm.as_str(), "forge" | "neoforge") && norm == "lithium" {
        push("radium".into());
        push("canary".into());
    }
    out
}

fn normalize_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn score_mod_hit(hit: &ModrinthHit, candidates: &[String], raw_query: &str) -> u32 {
    let hit_slug = hit.slug.trim().to_ascii_lowercase();
    let hit_pid = hit.project_id.trim().to_ascii_lowercase();
    let hit_title = hit.title.trim().to_ascii_lowercase();
    let hit_slug_alnum = normalize_alnum(&hit_slug);
    let hit_title_alnum = normalize_alnum(&hit_title);
    let raw_lower = raw_query.trim().to_ascii_lowercase();

    let mut base: u32 = 0;
    let all_keys: Vec<String> = candidates
        .iter()
        .cloned()
        .chain(std::iter::once(raw_lower))
        .collect();

    for key in &all_keys {
        if key.is_empty() {
            continue;
        }
        let key_alnum = normalize_alnum(key);
        let score = if hit_slug == *key || hit_pid == *key {
            100
        } else if !key_alnum.is_empty() && key_alnum.len() >= 3 && hit_slug_alnum == key_alnum {
            92
        } else if hit_title == *key
            || (!key_alnum.is_empty() && key_alnum.len() >= 3 && hit_title_alnum == key_alnum)
        {
            86
        } else if key.len() >= 4
            && (hit_slug.starts_with(&format!("{key}-"))
                || hit_slug.starts_with(&format!("{key}_")))
        {
            72
        } else if key.len() >= 4 && hit_title.starts_with(&format!("{key} ")) {
            64
        } else if key.len() >= 5
            && (hit_slug
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|tok| tok == key)
                || hit_title
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|tok| tok == key))
        {
            56
        } else {
            0
        };
        if score > base {
            base = score;
        }
    }

    if base < 55 {
        return 0;
    }

    let lib_bonus = if hit.categories.iter().any(|c| c.eq_ignore_ascii_case("library")) {
        4
    } else {
        0
    };
    let dl_bonus = ((hit.downloads.max(1) as f64).log10() as u32 / 3).min(3);
    base + lib_bonus + dl_bonus
}

pub async fn version_by_id(version_id: &str) -> AppResult<ModrinthVersion> {
    let id = safe_api_id(version_id)?;
    let resp = client()
        .get(format!("{MODRINTH_API}/version/{id}"))
        .send()
        .await
        .map_err(|e| connection_error("Не удалось получить версию мода", &e))?;
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "Версия Modrinth «{id}» недоступна (HTTP {})",
            resp.status().as_u16()
        )));
    }
    resp.json::<ModrinthVersion>()
        .await
        .map_err(|e| AppError::msg(format!("Некорректные данные версии: {e}")))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub version_number: String,
    pub filename: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub installed_at: String,
    #[serde(default)]
    pub file_size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModpackMeta {
    pub name: String,
    pub version_id: String,
    pub project_id: String,
    pub project_title: String,
    pub version_number: String,
    pub summary: String,
    pub icon_url: Option<String>,
    pub installed_at: String,
    pub file_count: usize,
}

fn meta_dir(instance_dir: &std::path::Path) -> PathBuf {
    instance_dir.join(".helios")
}

fn installed_mods_file(instance_dir: &std::path::Path) -> PathBuf {
    meta_dir(instance_dir).join("installed_mods.json")
}

pub(crate) fn read_tracked_mods(instance_dir: &std::path::Path) -> Vec<InstalledMod> {
    std::fs::read_to_string(installed_mods_file(instance_dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<InstalledMod>>(&t).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|m| !m.project_id.is_empty())
        .collect()
}

pub fn read_installed_mods(paths: &Paths, instance_id: &str) -> Vec<InstalledMod> {
    let instance_dir = paths.instance_dir(instance_id);
    let mut mods = read_tracked_mods(&instance_dir);
    mods.retain(|m| {
        let Ok(fname) = sanitize_filename(&m.filename) else {
            return false;
        };
        let folder = folder_for_type(&m.project_type).unwrap_or("mods");
        instance_dir.join(folder).join(fname).exists()
    });

    let mut tracked: std::collections::HashSet<(String, String)> = mods
        .iter()
        .map(|m| (m.project_type.clone(), m.filename.clone()))
        .collect();
    for (project_type, folder) in [
        ("mod", "mods"),
        ("resourcepack", "resourcepacks"),
        ("shader", "shaderpacks"),
        ("datapack", "datapacks"),
    ] {
        let dir = instance_dir.join(folder);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".part") {
                continue;
            }
            if project_type == "mod" && !(name.ends_with(".jar") || name.ends_with(".zip")) {
                continue;
            }
            if tracked.insert((project_type.to_string(), name.clone())) {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                mods.push(InstalledMod {
                    project_id: String::new(),
                    title: name.clone(),
                    version_id: String::new(),
                    version_number: String::new(),
                    filename: name,
                    project_type: project_type.to_string(),
                    icon_url: None,
                    installed_at: String::new(),
                    file_size: size,
                });
            }
        }
    }
    mods
}

pub(crate) fn save_installed_mods(instance_dir: &std::path::Path, mods: &[InstalledMod]) -> AppResult<()> {
    let bytes = serde_json::to_vec_pretty(mods)?;
    crate::core::paths::atomic_write_bytes(&installed_mods_file(instance_dir), &bytes)
}

pub fn folder_for_type(project_type: &str) -> Option<&'static str> {
    match project_type {
        "mod" => Some("mods"),
        "resourcepack" => Some("resourcepacks"),
        "shader" => Some("shaderpacks"),
        "datapack" => Some("datapacks"),
        _ => None,
    }
}

pub fn read_modpack_meta(paths: &Paths, instance_id: &str) -> Option<ModpackMeta> {
    let file = meta_dir(&paths.instance_dir(instance_id)).join("modpack.json");
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

async fn download_single(
    url: &str,
    dest: &std::path::Path,
    size: Option<u64>,
    hashes: &ModrinthHashes,
    label: &str,
    progress: &Progress,
) -> AppResult<()> {
    let (hash, kind) = if !hashes.sha512.trim().is_empty() {
        (Some((hashes.sha512.as_str(), HashKind::Sha512)), "SHA-512")
    } else if !hashes.sha1.trim().is_empty() {
        (Some((hashes.sha1.as_str(), HashKind::Sha1)), "SHA-1")
    } else {
        (None, "")
    };
    let _ = kind;
    let total = size.unwrap_or(1).max(1);
    progress.set_total(total);
    download_verified(url, dest, size, hash)
        .await
        .map_err(|e| AppError::msg(format!("{label}: {e}")))?;
    progress.set_current(total);
    Ok(())
}

pub async fn install_mod(
    paths: &Paths,
    instance_id: &str,
    project_id: &str,
    version_id: &str,
    progress: &Progress,
) -> AppResult<InstalledMod> {
    let proj = project(project_id).await?;
    let version = version_by_id(version_id).await?;
    if !version.project_id.eq_ignore_ascii_case(&proj.id) {
        return Err(AppError::msg(
            "Выбранная версия не принадлежит этому проекту Modrinth",
        ));
    }
    let folder = folder_for_type(&proj.project_type).ok_or_else(|| {
        AppError::msg("Этот тип контента устанавливается иначе (модпаки — отдельной кнопкой)")
    })?;
    let file = version
        .primary_file()
        .ok_or_else(|| AppError::msg("У версии нет файлов для скачивания"))?;
    if !is_modrinth_cdn_url(&file.url) {
        return Err(AppError::msg("Ссылка на файл не ведёт на CDN Modrinth"));
    }
    let filename = sanitize_filename(&file.filename)?;
    let instance_dir = paths.instance_dir(instance_id);
    let target_dir = instance_dir.join(folder);
    tokio::fs::create_dir_all(&target_dir).await?;
    let dest = target_dir.join(&filename);

    progress.stage("mod", &format!("Загрузка «{}»…", proj.title), 0);
    download_single(
        &file.url,
        &dest,
        if file.size > 0 { Some(file.size) } else { None },
        &file.hashes,
        &format!("Не удалось скачать «{}»", proj.title),
        progress,
    )
    .await?;

    let mut mods = read_tracked_mods(&instance_dir);
    if let Some(pos) = mods
        .iter()
        .position(|m| m.project_id == proj.id && m.project_type == proj.project_type)
    {
        let old = mods.remove(pos);
        if old.filename != filename {
            if let Ok(safe_old) = sanitize_filename(&old.filename) {
                if let Ok(old_path) = paths.safe_relative(&target_dir, &safe_old) {
                    if old_path.is_file() {
                        if proj.project_type == "mod" {
                            let _ = move_to_disabled_mods(paths, &instance_dir, &safe_old);
                        } else {
                            let _ = tokio::fs::remove_file(&old_path).await;
                        }
                    }
                }
            }
        }
    }
    // If an untracked older JAR with the exact same mod id is in mods/, move it aside safely
    // so auto-updating or version-pinning a mod never causes a duplicate-mod crash.
    if proj.project_type == "mod" {
        let dest_clone = dest.clone();
        let target_clone = target_dir.clone();
        let filename_clone = filename.clone();
        let paths_clone = paths.clone();
        let inst_dir_clone = instance_dir.clone();
        let disabled_old = tokio::task::spawn_blocking(move || -> Vec<String> {
            let Some(new_mod_id) = read_any_mod_id(&dest_clone) else {
                return Vec::new();
            };
            let Ok(entries) = std::fs::read_dir(&target_clone) else {
                return Vec::new();
            };
            let mut moved = Vec::new();
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case(&filename_clone)
                    || !name.to_ascii_lowercase().ends_with(".jar")
                {
                    continue;
                }
                if read_any_mod_id(&p).as_deref() == Some(new_mod_id.as_str()) {
                    if move_to_disabled_mods(&paths_clone, &inst_dir_clone, &name).is_ok() {
                        moved.push(name);
                    }
                }
            }
            moved
        })
        .await
        .unwrap_or_default();
        if !disabled_old.is_empty() {
            mods.retain(|m| {
                !(m.project_type == "mod"
                    && disabled_old
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(&m.filename)))
            });
        }
    }
    let record = InstalledMod {
        project_id: proj.id.clone(),
        title: proj.title.clone(),
        version_id: version.id.clone(),
        version_number: version.version_number.clone(),
        filename: filename.clone(),
        project_type: proj.project_type.clone(),
        icon_url: proj.icon_url.clone(),
        installed_at: Utc::now().to_rfc3339(),
        file_size: file.size,
    };
    mods.insert(0, record.clone());
    save_installed_mods(&instance_dir, &mods)?;
    progress.done("Установлено");
    Ok(record)
}

/// Installs a mod/shader/resourcepack together with its required Modrinth dependencies (recursive, bounded).
pub async fn install_mod_with_deps(
    paths: &Paths,
    instance: &Instance,
    project_id: &str,
    version_id: &str,
    progress: &Progress,
) -> AppResult<Vec<String>> {
    use std::collections::{HashSet, VecDeque};

    let instance_dir = paths.instance_dir(&instance.id);
    let already_installed: HashSet<String> = read_tracked_mods(&instance_dir)
        .into_iter()
        .map(|m| m.project_id.to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, Option<String>, bool)> = VecDeque::new();
    queue.push_back((project_id.to_string(), Some(version_id.to_string()), true));

    let mut installed_titles: Vec<String> = Vec::new();
    const MAX_CHAIN: usize = 16;

    while let Some((pid, vid_opt, is_root)) = queue.pop_front() {
        if installed_titles.len() >= MAX_CHAIN {
            break;
        }
        let pid_key = pid.trim().to_ascii_lowercase();
        if pid_key.is_empty() || !visited.insert(pid_key.clone()) {
            continue;
        }
        if !is_root && already_installed.contains(&pid_key) {
            continue;
        }

        let proj = match project(&pid).await {
            Ok(p) => p,
            Err(e) => {
                if is_root {
                    return Err(e);
                }
                continue;
            }
        };
        let canonical_key = proj.id.to_ascii_lowercase();
        visited.insert(canonical_key.clone());
        if !is_root && already_installed.contains(&canonical_key) {
            continue;
        }

        let ver = if let Some(vid) = vid_opt {
            let fetched = version_by_id(&vid).await;
            match fetched {
                Ok(v) if is_root || version_matches_instance(&v, instance, &proj.project_type) => v,
                Err(e) if is_root => return Err(e),
                _ => {
                    let versions = match project_versions_with_fallback(
                        &proj.id,
                        &instance.version_id,
                        &instance.loader,
                        &proj.project_type,
                    )
                    .await
                    {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    let Some(picked) = versions
                        .iter()
                        .find(|v| v.version_type == "release")
                        .or_else(|| versions.first())
                        .cloned()
                    else {
                        continue;
                    };
                    picked
                }
            }
        } else {
            let versions = match project_versions_with_fallback(
                &proj.id,
                &instance.version_id,
                &instance.loader,
                &proj.project_type,
            )
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    if is_root {
                        return Err(e);
                    }
                    continue;
                }
            };
            let Some(picked) = versions
                .iter()
                .find(|v| v.version_type == "release")
                .or_else(|| versions.first())
                .cloned()
            else {
                if is_root {
                    return Err(AppError::msg(format!(
                        "Для «{}» нет версии под {} {}",
                        proj.title, instance.loader, instance.version_id
                    )));
                }
                continue;
            };
            picked
        };

        // Only recurse into required mod dependencies for mod projects (avoid pulling weird pack types).
        if proj.project_type == "mod" {
            for dep in &ver.dependencies {
                let dep_type = dep.get("dependency_type").and_then(|v| v.as_str()).unwrap_or("");
                if dep_type != "required" {
                    continue;
                }
                let Some(dep_pid) = dep.get("project_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let dep_vid = dep
                    .get("version_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                if !already_installed.contains(&dep_pid.to_ascii_lowercase()) {
                    // Validate version_id matches loader/mc only loosely by letting install resolve latest if absent.
                    queue.push_back((dep_pid.to_string(), dep_vid, false));
                }
            }
        }

        if !is_root {
            progress.stage("mod", &format!("Ставим зависимость «{}»…", proj.title), 0);
        }
        match install_mod(paths, &instance.id, &proj.id, &ver.id, progress).await {
            Ok(rec) => installed_titles.push(rec.title),
            Err(e) => {
                if is_root {
                    return Err(e);
                }
            }
        }
    }

    progress.done("Установлено");
    Ok(installed_titles)
}

/// Resolves a missing mod slug/name from a crash report via Modrinth and installs it with dependencies.
pub async fn resolve_and_install_missing_mod(
    paths: &Paths,
    instance: &Instance,
    query_or_slug: &str,
    progress: &Progress,
) -> AppResult<Vec<String>> {
    let cleaned = query_or_slug.trim();
    if cleaned.is_empty() || cleaned.len() > 64 {
        return Err(AppError::msg("Некорректное имя мода для автоустановки"));
    }
    if instance.loader == "vanilla" {
        return Err(AppError::msg("Ванильный инстанс не поддерживает установку модов"));
    }
    progress.stage("mod", &format!("Ищем «{cleaned}» в SolsticeMods…"), 0);

    // 1. Direct slug/id lookup across normalized & loader-aware candidates
    let candidates = slug_candidates(cleaned, &instance.loader);
    for cand in &candidates {
        if let Ok(versions) =
            project_versions_with_fallback(cand, &instance.version_id, &instance.loader, "mod").await
        {
            if let Some(ver) = versions
                .iter()
                .find(|v| v.version_type == "release")
                .or_else(|| versions.first())
            {
                return install_mod_with_deps(paths, instance, cand, &ver.id, progress).await;
            }
        }
    }

    // 2. Scored Modrinth search fallback (never installs an unrelated mod!)
    let mut queries = vec![candidates.first().cloned().unwrap_or_else(|| cleaned.to_string())];
    let spaced = cleaned.replace(['_', '-'], " ");
    if !queries.iter().any(|q| q.eq_ignore_ascii_case(&spaced)) {
        queries.push(spaced);
    }
    let mut best_hit: Option<(u32, ModrinthHit)> = None;
    for q in &queries {
        let Ok(search_res) = search(q, "mod", &instance.loader, &instance.version_id, "relevance", 0, 8).await else {
            continue;
        };
        for hit in search_res.hits {
            let sc = score_mod_hit(&hit, &candidates, cleaned);
            if sc >= 55 && best_hit.as_ref().map(|(s, _)| sc > *s).unwrap_or(true) {
                best_hit = Some((sc, hit));
            }
        }
        if best_hit.as_ref().map(|(s, _)| *s >= 90).unwrap_or(false) {
            break;
        }
    }
    // On Quilt, also check Fabric search results if Quilt returned nothing strong
    if best_hit.is_none() && instance.loader.eq_ignore_ascii_case("quilt") {
        if let Some(q) = queries.first() {
            if let Ok(search_res) = search(q, "mod", "fabric", &instance.version_id, "relevance", 0, 8).await {
                for hit in search_res.hits {
                    let sc = score_mod_hit(&hit, &candidates, cleaned);
                    if sc >= 55 && best_hit.as_ref().map(|(s, _)| sc > *s).unwrap_or(true) {
                        best_hit = Some((sc, hit));
                    }
                }
            }
        }
    }

    let (_, best) = best_hit.ok_or_else(|| {
        AppError::msg(format!(
            "В SolsticeMods не найдено точного совпадения для «{cleaned}» под {} {}",
            instance.loader, instance.version_id
        ))
    })?;
    let versions =
        project_versions_with_fallback(&best.project_id, &instance.version_id, &instance.loader, "mod")
            .await?;
    let ver = versions
        .iter()
        .find(|v| v.version_type == "release")
        .or_else(|| versions.first())
        .ok_or_else(|| {
            AppError::msg(format!(
                "Для «{}» нет версии под {} {}",
                best.title, instance.loader, instance.version_id
            ))
        })?;
    install_mod_with_deps(paths, instance, &best.project_id, &ver.id, progress).await
}

fn contains_version_segment(haystack: &str, needle: &str) -> bool {
    let h = haystack.to_ascii_lowercase();
    let n = needle.trim().to_ascii_lowercase();
    if n.is_empty() {
        return false;
    }
    let is_delim = |c: char| !c.is_ascii_alphanumeric() && c != '.';
    let mut start = 0usize;
    while let Some(rel) = h[start..].find(&n) {
        let idx = start + rel;
        let end = idx + n.len();
        let left_ok = idx == 0 || h[..idx].chars().next_back().map(is_delim).unwrap_or(true);
        let right_ok = end == h.len() || h[end..].chars().next().map(is_delim).unwrap_or(true);
        if left_ok && right_ok {
            return true;
        }
        start = idx + n.len().max(1);
    }
    false
}

fn is_protocol_like_version(v: &str) -> bool {
    let t = v.trim();
    if t.is_empty() || t.len() > 5 {
        return false;
    }
    let parts: Vec<&str> = t.split('.').collect();
    parts.len() <= 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn pick_exact_version<'a>(versions: &'a [ModrinthVersion], target: &str) -> Option<&'a ModrinthVersion> {
    let want = target.trim();
    if want.is_empty() {
        return None;
    }
    if let Some(v) = versions.iter().find(|v| v.version_number.eq_ignore_ascii_case(want)) {
        return Some(v);
    }
    if let Some(v) = versions.iter().find(|v| contains_version_segment(&v.version_number, want)) {
        return Some(v);
    }
    versions.iter().find(|v| {
        v.primary_file()
            .map(|f| contains_version_segment(&f.filename, want))
            .unwrap_or(false)
    })
}

/// Resolves a mod by slug/id and installs the exact server-requested version number (no 60-version cap).
pub async fn resolve_and_install_mod_version(
    paths: &Paths,
    instance: &Instance,
    query_or_slug: &str,
    target_version: &str,
    progress: &Progress,
) -> AppResult<Vec<String>> {
    let cleaned = query_or_slug.trim();
    let want_ver = target_version.trim();
    if cleaned.is_empty() || cleaned.len() > 64 {
        return Err(AppError::msg("Некорректное имя мода для автоподбора версии"));
    }
    if want_ver.is_empty() || want_ver.len() > 64 {
        return Err(AppError::msg("Некорректный номер версии мода"));
    }
    if instance.loader == "vanilla" {
        return Err(AppError::msg("Ванильный инстанс не поддерживает установку модов"));
    }
    progress.stage("mod", &format!("Ищем «{cleaned}» v{want_ver} в SolsticeMods…"), 0);

    let candidates = slug_candidates(cleaned, &instance.loader);
    for cand in &candidates {
        if let Ok(versions) =
            project_versions_with_fallback_all(cand, &instance.version_id, &instance.loader, "mod").await
        {
            if let Some(ver) = pick_exact_version(&versions, want_ver) {
                let rec = install_mod(paths, &instance.id, cand, &ver.id, progress).await?;
                return Ok(vec![format!("{} ({})", rec.title, rec.version_number)]);
            }
            if is_protocol_like_version(want_ver) && !versions.is_empty() {
                return Err(AppError::msg(format!(
                    "«{want_ver}» — это номер сетевого протокола мода «{cleaned}», а не версия файла на Modrinth. Откройте «{cleaned}» в SolsticeMods → Версии и выберите сборку, как на сервере (обычно предыдущую)."
                )));
            }
        }
    }

    let mut queries = vec![candidates.first().cloned().unwrap_or_else(|| cleaned.to_string())];
    let spaced = cleaned.replace(['_', '-'], " ");
    if !queries.iter().any(|q| q.eq_ignore_ascii_case(&spaced)) {
        queries.push(spaced);
    }
    let mut best_hit: Option<(u32, ModrinthHit)> = None;
    for q in &queries {
        let Ok(search_res) = search(q, "mod", &instance.loader, &instance.version_id, "relevance", 0, 8).await else {
            continue;
        };
        for hit in search_res.hits {
            let sc = score_mod_hit(&hit, &candidates, cleaned);
            if sc >= 55 && best_hit.as_ref().map(|(s, _)| sc > *s).unwrap_or(true) {
                best_hit = Some((sc, hit));
            }
        }
        if best_hit.as_ref().map(|(s, _)| *s >= 90).unwrap_or(false) {
            break;
        }
    }

    let (_, best) = best_hit.ok_or_else(|| {
        AppError::msg(format!(
            "В SolsticeMods не найден мод «{cleaned}» под {} {}",
            instance.loader, instance.version_id
        ))
    })?;
    let versions =
        project_versions_with_fallback_all(&best.project_id, &instance.version_id, &instance.loader, "mod")
            .await?;
    let ver = pick_exact_version(&versions, want_ver).ok_or_else(|| {
        if is_protocol_like_version(want_ver) {
            AppError::msg(format!(
                "«{want_ver}» — это номер сетевого протокола мода «{}», а не версия файла на Modrinth. Откройте «{}» в SolsticeMods → Версии и выберите версию, как на сервере (обычно более раннюю).",
                best.title, best.title
            ))
        } else {
            AppError::msg(format!(
                "Версия «{want_ver}» для «{}» не найдена на Modrinth ({} {})",
                best.title, instance.loader, instance.version_id
            ))
        }
    })?;
    let rec = install_mod(paths, &instance.id, &best.project_id, &ver.id, progress).await?;
    Ok(vec![format!("{} ({})", rec.title, rec.version_number)])
}

pub async fn remove_mod(
    paths: &Paths,
    instance_id: &str,
    project_type: &str,
    filename: &str,
) -> AppResult<Vec<InstalledMod>> {
    let folder = folder_for_type(project_type)
        .ok_or_else(|| AppError::msg("Неизвестный тип контента"))?;
    let filename = sanitize_filename(filename)?;
    let instance_dir = paths.instance_dir(instance_id);
    let target = paths.safe_relative(&instance_dir.join(folder), &filename)?;
    if target.is_file() {
        tokio::fs::remove_file(&target).await?;
    }
    let mut tracked = read_tracked_mods(&instance_dir);
    tracked.retain(|m| !(m.project_type == project_type && m.filename == filename));
    save_installed_mods(&instance_dir, &tracked)?;
    Ok(read_installed_mods(paths, instance_id))
}

// ------------------------- Modpacks (.mrpack) -------------------------

#[derive(Deserialize, Clone, Debug, Default)]
struct MrpackEnv {
    #[serde(default)]
    client: Option<String>,
    #[serde(default, rename = "server")]
    _server: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
struct MrpackFile {
    #[serde(default)]
    path: String,
    #[serde(default)]
    hashes: ModrinthHashes,
    #[serde(default)]
    env: Option<MrpackEnv>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default, rename = "fileSize")]
    file_size: u64,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct MrpackIndex {
    #[serde(default, rename = "formatVersion")]
    format_version: u32,
    #[serde(default)]
    game: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    _version_id: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    files: Vec<MrpackFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct ModpackPlan {
    pub name: String,
    pub summary: String,
    pub version_id: String,
    pub project_id: String,
    pub project_title: String,
    pub version_number: String,
    pub icon_url: Option<String>,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub archive_path: PathBuf,
    pub index: MrpackIndex,
}

fn read_index_from_archive(archive_path: &std::path::Path) -> AppResult<MrpackIndex> {
    let file = std::fs::File::open(archive_path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let entry = zip
        .by_name("modrinth.index.json")
        .map_err(|_| AppError::msg("В архиве модпака нет modrinth.index.json"))?;
    const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
    let mut text = String::new();
    let read_bytes = entry.take(MAX_INDEX_BYTES + 1).read_to_string(&mut text)?;
    if read_bytes as u64 > MAX_INDEX_BYTES {
        return Err(AppError::msg("Файл modrinth.index.json слишком большой"));
    }
    let index: MrpackIndex = serde_json::from_str(&text)
        .map_err(|e| AppError::msg(format!("Некорректный modrinth.index.json: {e}")))?;
    if index.format_version != 1 {
        return Err(AppError::msg(format!(
            "Формат модпака {} не поддерживается (нужен formatVersion 1)",
            index.format_version
        )));
    }
    if !index.game.is_empty() && index.game != "minecraft" {
        return Err(AppError::msg("Модпак не для Minecraft"));
    }
    Ok(index)
}

pub async fn resolve_modpack(paths: &Paths, version_id: &str, progress: &Progress) -> AppResult<ModpackPlan> {
    let version = version_by_id(version_id).await?;
    let proj = project(&version.project_id).await?;
    if proj.project_type != "modpack" {
        return Err(AppError::msg("Выбранный проект не является модпаком"));
    }
    let file = version
        .primary_file()
        .ok_or_else(|| AppError::msg("У версии модпака нет файла"))?;
    if !is_modrinth_cdn_url(&file.url) {
        return Err(AppError::msg("Ссылка на модпак не ведёт на CDN Modrinth"));
    }
    let filename = sanitize_filename(&file.filename)?;
    let cache_dir = paths.download_cache_dir();
    tokio::fs::create_dir_all(&cache_dir).await?;
    let archive_path = cache_dir.join(format!("{}-{}", version.id, filename));
    progress.stage("modpack", &format!("Загрузка модпака «{}»…", proj.title), 0);
    download_single(
        &file.url,
        &archive_path,
        if file.size > 0 { Some(file.size) } else { None },
        &file.hashes,
        "Не удалось скачать модпак",
        progress,
    )
    .await?;

    let index = read_index_from_archive(&archive_path)?;
    let mc_version = crate::core::paths::safe_id(
        index
            .dependencies
            .get("minecraft")
            .ok_or_else(|| AppError::msg("В модпаке не указана версия Minecraft"))?,
    )?;
    let (loader, loader_version) = if let Some(v) = index.dependencies.get("neoforge") {
        let mut norm = crate::core::paths::safe_id(v)?;
        if mc_version == "1.20.1" && norm.starts_with("47.1.") {
            norm = format!("1.20.1-{norm}");
        }
        ("neoforge".to_string(), Some(norm))
    } else if let Some(v) = index.dependencies.get("forge") {
        let normalized = v
            .strip_prefix(&format!("{mc_version}-"))
            .unwrap_or(v.as_str());
        ("forge".to_string(), Some(crate::core::paths::safe_id(normalized)?))
    } else if let Some(v) = index.dependencies.get("quilt-loader") {
        ("quilt".to_string(), Some(crate::core::paths::safe_id(v)?))
    } else if let Some(v) = index.dependencies.get("fabric-loader") {
        ("fabric".to_string(), Some(crate::core::paths::safe_id(v)?))
    } else {
        ("vanilla".to_string(), None)
    };
    let name = if index.name.trim().is_empty() {
        proj.title.clone()
    } else {
        index.name.trim().to_string()
    };
    Ok(ModpackPlan {
        name: name.chars().take(60).collect(),
        summary: if index.summary.trim().is_empty() { proj.description.clone() } else { index.summary.clone() },
        version_id: version.id.clone(),
        project_id: proj.id.clone(),
        project_title: proj.title.clone(),
        version_number: version.version_number.clone(),
        icon_url: proj.icon_url.clone(),
        mc_version,
        loader,
        loader_version,
        archive_path,
        index,
    })
}

pub async fn apply_modpack(
    paths: &Paths,
    instance: &Instance,
    plan: &ModpackPlan,
    progress: &Progress,
) -> AppResult<()> {
    let instance_dir = paths.instance_dir(&instance.id);
    tokio::fs::create_dir_all(&instance_dir).await?;

    struct Job {
        dest: PathBuf,
        url: String,
        size: Option<u64>,
        hashes: ModrinthHashes,
        path_label: String,
    }
    let mut jobs: Vec<Job> = Vec::new();
    let mut seen_dest: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for file in &plan.index.files {
        if file
            .env
            .as_ref()
            .and_then(|e| e.client.as_deref())
            .map(|s| s.eq_ignore_ascii_case("unsupported"))
            .unwrap_or(false)
        {
            continue;
        }
        if is_helios_internal_path(&file.path) {
            continue;
        }
        let Some(url) = file.downloads.iter().find(|u| is_modrinth_cdn_url(u)) else {
            return Err(AppError::msg(format!(
                "У файла модпака {} нет разрешённой HTTPS-ссылки CDN Modrinth",
                file.path
            )));
        };
        if file.hashes.sha512.trim().is_empty() && file.hashes.sha1.trim().is_empty() {
            return Err(AppError::msg(format!(
                "У файла модпака {} отсутствует контрольная сумма",
                file.path
            )));
        }
        let dest = paths.safe_relative(&instance_dir, &file.path)?;
        if !seen_dest.insert(dest.clone()) {
            continue;
        }
        jobs.push(Job {
            dest,
            url: url.clone(),
            size: if file.file_size > 0 { Some(file.file_size) } else { None },
            hashes: file.hashes.clone(),
            path_label: file.path.clone(),
        });
    }

    let total: u64 = jobs.iter().fold(0u64, |acc, j| acc.saturating_add(j.size.unwrap_or(1)));
    progress.stage(
        "modpack",
        &format!("Установка модпака «{}»: {} файлов…", plan.name, jobs.len()),
        total,
    );
    let progress_outer = progress.clone();
    let aborted = Arc::new(AtomicBool::new(false));
    let first_error: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));
    let mut stream = stream::iter(jobs)
        .map(|job| {
            let progress = progress_outer.clone();
            let aborted = aborted.clone();
            let first_error = first_error.clone();
            async move {
                if aborted.load(Ordering::Relaxed) {
                    return;
                }
                let hash = if !job.hashes.sha512.trim().is_empty() {
                    Some((job.hashes.sha512.as_str(), HashKind::Sha512))
                } else if !job.hashes.sha1.trim().is_empty() {
                    Some((job.hashes.sha1.as_str(), HashKind::Sha1))
                } else {
                    None
                };
                match download_verified(&job.url, &job.dest, job.size, hash).await {
                    Ok(()) => progress.advance(job.size.unwrap_or(1)),
                    Err(e) => {
                        aborted.store(true, Ordering::Relaxed);
                        if let Ok(mut slot) = first_error.lock() {
                            if slot.is_none() {
                                *slot = Some(format!("{}: {e}", job.path_label));
                            }
                        }
                    }
                }
            }
        })
        .buffer_unordered(8);
    while stream.next().await.is_some() {}
    if let Some(err) = first_error.lock().ok().and_then(|g| g.clone()) {
        return Err(AppError::msg(format!("Ошибка загрузки файлов модпака: {err}")));
    }

    // Extract overrides (both root overrides and client-only overrides) on a blocking worker with strict limits.
    progress.stage("modpack", "Распаковка overrides модпака…", 0);
    let archive_path_clone = plan.archive_path.clone();
    let instance_dir_clone = instance_dir.clone();
    let paths_clone = paths.clone();
    tokio::task::spawn_blocking(move || -> AppResult<()> {
        const MAX_OVERRIDE_ENTRIES: usize = 20_000;
        const MAX_OVERRIDE_FILE_BYTES: u64 = 128 * 1024 * 1024;
        const MAX_OVERRIDE_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
        let archive_file = std::fs::File::open(&archive_path_clone)?;
        let mut archive = zip::ZipArchive::new(archive_file)?;
        if archive.len() > MAX_OVERRIDE_ENTRIES {
            return Err(AppError::msg("Архив модпака содержит слишком много файлов"));
        }
        let mut total_written: u64 = 0;
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if entry.is_dir() || entry.is_symlink() {
                continue;
            }
            let raw = entry.name().replace('\\', "/");
            let rel = raw
                .strip_prefix("overrides/")
                .or_else(|| raw.strip_prefix("client-overrides/"))
                .unwrap_or("");
            if rel.is_empty() || is_helios_internal_path(rel) {
                continue;
            }
            let dest = paths_clone.safe_relative(&instance_dir_clone, rel)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&dest)?;
            let mut limited = std::io::Read::take(entry, MAX_OVERRIDE_FILE_BYTES + 1);
            let copied = std::io::copy(&mut limited, &mut out)?;
            if copied > MAX_OVERRIDE_FILE_BYTES {
                drop(out);
                let _ = std::fs::remove_file(&dest);
                return Err(AppError::msg("Файл внутри overrides превышает допустимый размер"));
            }
            total_written = total_written.saturating_add(copied);
            if total_written > MAX_OVERRIDE_TOTAL_BYTES {
                return Err(AppError::msg("Файлы overrides превышают допустимый общий размер"));
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| AppError::msg(format!("Ошибка распаковки модпака: {e}")))??;

    let meta = ModpackMeta {
        name: plan.name.clone(),
        version_id: plan.version_id.clone(),
        project_id: plan.project_id.clone(),
        project_title: plan.project_title.clone(),
        version_number: plan.version_number.clone(),
        summary: plan.summary.clone(),
        icon_url: plan.icon_url.clone(),
        installed_at: Utc::now().to_rfc3339(),
        file_count: plan.index.files.len(),
    };
    let meta_path = meta_dir(&instance_dir).join("modpack.json");
    crate::core::paths::atomic_write_bytes(&meta_path, &serde_json::to_vec_pretty(&meta)?)?;
    progress.done("Модпак установлен");
    Ok(())
}

// ------------------------- Bulk mod updates & rollback -------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdateCandidate {
    pub project_id: String,
    pub title: String,
    pub project_type: String,
    pub filename: String,
    pub current_version_id: String,
    pub current_version_number: String,
    pub latest_version_id: String,
    pub latest_version_number: String,
    pub file_size: u64,
    pub icon_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModBackupInfo {
    pub id: String,
    pub created_at: String,
    pub count: usize,
    pub size_bytes: u64,
    #[serde(default)]
    pub replaced_filenames: Vec<(String, String)>, // (project_type, filename)
    #[serde(default)]
    pub added_filenames: Vec<(String, String)>, // (project_type, filename)
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdateOutcome {
    pub updated_count: usize,
    pub skipped: Vec<String>,
    pub backup_id: Option<String>,
    pub world_backups_created: usize,
}

fn mod_backups_dir(instance_dir: &std::path::Path) -> PathBuf {
    meta_dir(instance_dir).join("mod_backups")
}

pub async fn check_mod_updates(paths: &Paths, instance: &Instance) -> AppResult<Vec<ModUpdateCandidate>> {
    let instance_dir = paths.instance_dir(&instance.id);
    let tracked = read_tracked_mods(&instance_dir);
    let candidates: Vec<InstalledMod> = tracked
        .into_iter()
        .filter(|m| !m.project_id.is_empty() && !m.version_id.is_empty() && folder_for_type(&m.project_type).is_some())
        .collect();
    let loader = instance.loader.clone();
    let mc_version = instance.version_id.clone();

    let mut out = Vec::new();
    let mut results = stream::iter(candidates)
        .map(|m| {
            let loader = loader.clone();
            let mc_version = mc_version.clone();
            async move {
                let versions = project_versions(&m.project_id, &mc_version, &loader, &m.project_type)
                    .await
                    .ok()?;
                let latest = versions
                    .iter()
                    .find(|v| v.version_type == "release")
                    .or_else(|| versions.first())?;
                if latest.id == m.version_id {
                    return None;
                }
                let file = latest.primary_file()?;
                Some(ModUpdateCandidate {
                    project_id: m.project_id,
                    title: m.title,
                    project_type: m.project_type,
                    filename: m.filename,
                    current_version_id: m.version_id,
                    current_version_number: m.version_number,
                    latest_version_id: latest.id.clone(),
                    latest_version_number: latest.version_number.clone(),
                    file_size: file.size,
                    icon_url: m.icon_url,
                })
            }
        })
        .buffer_unordered(6);

    while let Some(item) = results.next().await {
        if let Some(upd) = item {
            out.push(upd);
        }
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(out)
}

pub async fn update_all_mods(
    paths: &Paths,
    instance: &Instance,
    auto_backup_worlds: bool,
    progress: &Progress,
) -> AppResult<ModUpdateOutcome> {
    progress.stage("mod", "Проверяем обновления модов…", 0);
    let updates = check_mod_updates(paths, instance).await?;
    if updates.is_empty() {
        progress.done("Все моды уже актуальны");
        return Ok(ModUpdateOutcome {
            updated_count: 0,
            skipped: Vec::new(),
            backup_id: None,
            world_backups_created: 0,
        });
    }

    let world_backups_created = if auto_backup_worlds {
        progress.stage("mod", "Делаем резервные копии миров…", 0);
        let paths_c = paths.clone();
        let iid = instance.id.clone();
        tokio::task::spawn_blocking(move || {
            crate::core::worlds::auto_backup_all_worlds(&paths_c, &iid, "auto-mod-update")
        })
        .await
        .unwrap_or(0)
    } else {
        0
    };

    let instance_dir = paths.instance_dir(&instance.id);
    let backup_id = format!(
        "{}-{}",
        Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let backup_dir = mod_backups_dir(&instance_dir).join(&backup_id);
    std::fs::create_dir_all(&backup_dir)?;

    // Save snapshot of installed_mods.json before modifying anything.
    let old_tracked = read_tracked_mods(&instance_dir);
    crate::core::paths::atomic_write_bytes(
        &backup_dir.join("installed_mods.json"),
        &serde_json::to_vec_pretty(&old_tracked)?,
    )?;

    let mut replaced_filenames: Vec<(String, String)> = Vec::new();
    let mut added_filenames: Vec<(String, String)> = Vec::new();
    let mut backup_size = 0u64;
    for upd in &updates {
        if let (Some(folder), Ok(fname)) = (folder_for_type(&upd.project_type), sanitize_filename(&upd.filename)) {
            let src = instance_dir.join(folder).join(&fname);
            if src.is_file() {
                let dst_dir = backup_dir.join(folder);
                std::fs::create_dir_all(&dst_dir)?;
                let dst = dst_dir.join(&fname);
                if std::fs::copy(&src, &dst).is_ok() {
                    backup_size = backup_size.saturating_add(std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0));
                    replaced_filenames.push((upd.project_type.clone(), fname));
                }
            }
        }
    }

    let total = updates.len() as u64;
    let mut updated_count = 0usize;
    let mut skipped: Vec<String> = Vec::new();
    for (idx, upd) in updates.iter().enumerate() {
        progress.stage(
            "mod",
            &format!("Обновляем «{}» ({}/{})…", upd.title, idx + 1, total),
            total,
        );
        progress.set_current(idx as u64);
        match install_mod(paths, &instance.id, &upd.project_id, &upd.latest_version_id, progress).await {
            Ok(rec) => {
                updated_count += 1;
                added_filenames.push((rec.project_type, rec.filename));
            }
            Err(e) => {
                skipped.push(format!("{}: {e}", upd.title));
            }
        }
    }

    let backup_info = ModBackupInfo {
        id: backup_id.clone(),
        created_at: Utc::now().to_rfc3339(),
        count: replaced_filenames.len(),
        size_bytes: backup_size,
        replaced_filenames,
        added_filenames,
    };
    crate::core::paths::atomic_write_bytes(
        &backup_dir.join("meta.json"),
        &serde_json::to_vec_pretty(&backup_info)?,
    )?;
    progress.done(&format!("Обновлено модов: {updated_count}"));
    Ok(ModUpdateOutcome {
        updated_count,
        skipped,
        backup_id: Some(backup_id),
        world_backups_created,
    })
}

pub fn list_mod_backups(paths: &Paths, instance_id: &str) -> Vec<ModBackupInfo> {
    let root = mod_backups_dir(&paths.instance_dir(instance_id));
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let meta_file = p.join("meta.json");
        if let Ok(text) = std::fs::read_to_string(&meta_file) {
            if let Ok(info) = serde_json::from_str::<ModBackupInfo>(&text) {
                out.push(info);
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn rollback_mod_backup(paths: &Paths, instance_id: &str, backup_id: &str) -> AppResult<Vec<InstalledMod>> {
    let safe_bid = crate::core::paths::safe_id(backup_id)?;
    let instance_dir = paths.instance_dir(instance_id);
    let backup_dir = mod_backups_dir(&instance_dir).join(&safe_bid);
    let meta_text = std::fs::read_to_string(backup_dir.join("meta.json"))
        .map_err(|_| AppError::msg("Точка отката модов не найдена"))?;
    let info: ModBackupInfo = serde_json::from_str(&meta_text)?;

    // Remove newly added files from that update.
    for (ptype, fname) in &info.added_filenames {
        if let (Some(folder), Ok(safe_name)) = (folder_for_type(ptype), sanitize_filename(fname)) {
            if let Ok(target) = paths.safe_relative(&instance_dir.join(folder), &safe_name) {
                if target.is_file() {
                    let _ = std::fs::remove_file(&target);
                }
            }
        }
    }

    // Restore backed up files.
    for (ptype, fname) in &info.replaced_filenames {
        if let (Some(folder), Ok(safe_name)) = (folder_for_type(ptype), sanitize_filename(fname)) {
            let src = backup_dir.join(folder).join(&safe_name);
            if src.is_file() {
                let dst_dir = instance_dir.join(folder);
                std::fs::create_dir_all(&dst_dir)?;
                let dst = paths.safe_relative(&dst_dir, &safe_name)?;
                std::fs::copy(&src, &dst)?;
            }
        }
    }

    // Restore installed_mods.json snapshot if present.
    let snap = backup_dir.join("installed_mods.json");
    if snap.is_file() {
        let bytes = std::fs::read(&snap)?;
        crate::core::paths::atomic_write_bytes(&installed_mods_file(&instance_dir), &bytes)?;
    }

    Ok(read_installed_mods(paths, instance_id))
}

// ------------------------- Starter mod presets -------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PresetOutcome {
    pub installed: Vec<String>,
    pub skipped: Vec<String>,
}

pub async fn install_preset_mods(
    paths: &Paths,
    instance: &Instance,
    presets: &[String],
    progress: &Progress,
) -> AppResult<PresetOutcome> {
    if instance.loader == "vanilla" || presets.is_empty() {
        return Ok(PresetOutcome {
            installed: Vec::new(),
            skipped: Vec::new(),
        });
    }
    let is_fabric_like = matches!(instance.loader.as_str(), "fabric" | "quilt");
    let mut slugs: Vec<(&str, &str)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |slug: &'static str, label: &'static str| {
        if seen.insert(slug) {
            slugs.push((slug, label));
        }
    };

    for p in presets {
        match p.as_str() {
            "fps" => {
                if is_fabric_like {
                    push("fabric-api", "Fabric API");
                    push("sodium", "Sodium");
                    push("lithium", "Lithium");
                    push("ferrite-core", "FerriteCore");
                    push("entityculling", "EntityCulling");
                } else {
                    push("embeddium", "Embeddium");
                    push("ferrite-core", "FerriteCore");
                    push("entityculling", "EntityCulling");
                }
            }
            "shaders" => {
                if is_fabric_like {
                    push("fabric-api", "Fabric API");
                    push("sodium", "Sodium");
                    push("iris", "Iris Shaders");
                } else {
                    push("embeddium", "Embeddium");
                    push("oculus", "Oculus");
                }
            }
            "coop" => {
                if is_fabric_like {
                    push("fabric-api", "Fabric API");
                }
                push("e4mc", "e4mc");
            }
            _ => {}
        }
    }

    let mut installed = Vec::new();
    let mut skipped = Vec::new();
    let total = slugs.len() as u64;
    for (idx, (slug, label)) in slugs.into_iter().enumerate() {
        progress.stage("mod", &format!("Ставим «{label}» ({}/{})…", idx + 1, total), total);
        progress.set_current(idx as u64);
        let versions = match project_versions(slug, &instance.version_id, &instance.loader, "mod").await {
            Ok(v) => v,
            Err(_) => {
                skipped.push(label.to_string());
                continue;
            }
        };
        let Some(ver) = versions.iter().find(|v| v.version_type == "release").or_else(|| versions.first()) else {
            skipped.push(label.to_string());
            continue;
        };
        match install_mod_with_deps(paths, instance, slug, &ver.id, progress).await {
            Ok(titles) => {
                for t in titles {
                    if !installed.contains(&t) {
                        installed.push(t);
                    }
                }
            }
            Err(_) => skipped.push(label.to_string()),
        }
    }
    progress.done("Набор модов установлен");
    Ok(PresetOutcome { installed, skipped })
}

// ------------------------- Export / Import .mrpack -------------------------

fn should_skip_export_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("session.lock")
        || name.eq_ignore_ascii_case("HeliosSkin.zip")
        || name.ends_with(".part")
        || name.ends_with(".tmp")
}

pub async fn export_instance_mrpack(
    paths: &Paths,
    instance: &Instance,
    output_path: PathBuf,
    include_worlds: bool,
) -> AppResult<u64> {
    let instance_dir = paths.instance_dir(&instance.id);
    let inst_clone = instance.clone();
    tokio::task::spawn_blocking(move || -> AppResult<u64> {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::{CompressionMethod, ZipWriter};

        let mut deps: serde_json::Map<String, Value> = serde_json::Map::new();
        deps.insert("minecraft".into(), Value::String(inst_clone.version_id.clone()));
        if let Some(lv) = &inst_clone.loader_version {
            let key = match inst_clone.loader.as_str() {
                "fabric" => Some("fabric-loader"),
                "quilt" => Some("quilt-loader"),
                "forge" => Some("forge"),
                "neoforge" => Some("neoforge"),
                _ => None,
            };
            if let Some(k) = key {
                deps.insert(k.into(), Value::String(lv.clone()));
            }
        }
        let index = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": Utc::now().format("%Y.%m.%d").to_string(),
            "name": inst_clone.name,
            "summary": inst_clone.notes,
            "files": [],
            "dependencies": deps,
        });

        let tmp = output_path.with_extension(format!("mrpack.{}.tmp", uuid::Uuid::new_v4().simple()));
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let res = (|| -> AppResult<()> {
            let out = std::fs::File::create(&tmp)?;
            let mut zip = ZipWriter::new(out);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("modrinth.index.json", opts)
                .map_err(|e| AppError::msg(format!("Не удалось записать манифест сборки: {e}")))?;
            zip.write_all(&serde_json::to_vec_pretty(&index)?)?;

            let mut include_items: Vec<&str> = vec!["mods", "config", "resourcepacks", "shaderpacks", "datapacks", "options.txt"];
            if include_worlds {
                include_items.push("saves");
            }

            let mut file_count = 0usize;
            let mut total_bytes = 0u64;
            const MAX_EXPORT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
            for item in include_items {
                let root = instance_dir.join(item);
                if !root.exists() || crate::core::paths::is_symlink_or_reparse(&root) {
                    continue;
                }
                if root.is_file() {
                    let mut f = std::fs::File::open(&root)?;
                    zip.start_file(format!("overrides/{item}"), opts)
                        .map_err(|e| AppError::msg(format!("Ошибка упаковки {item}: {e}")))?;
                    total_bytes = total_bytes.saturating_add(std::io::copy(&mut f, &mut zip)?);
                    continue;
                }
                let mut stack = vec![(root, format!("overrides/{item}"))];
                while let Some((cur, prefix)) = stack.pop() {
                    let Ok(entries) = std::fs::read_dir(&cur) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if crate::core::paths::is_symlink_or_reparse(&p) {
                            continue;
                        }
                        let name = entry.file_name().to_string_lossy().to_string();
                        if should_skip_export_name(&name) {
                            continue;
                        }
                        let rel = format!("{prefix}/{name}");
                        let Ok(ft) = entry.file_type() else {
                            continue;
                        };
                        if ft.is_dir() {
                            stack.push((p, rel));
                        } else if ft.is_file() {
                            file_count += 1;
                            if file_count > 30_000 {
                                return Err(AppError::msg("В сборке слишком много файлов для экспорта"));
                            }
                            let mut f = std::fs::File::open(&p)?;
                            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                            total_bytes = total_bytes.saturating_add(len);
                            if total_bytes > MAX_EXPORT_BYTES {
                                return Err(AppError::msg("Сборка превышает 2 ГБ — снимите галочку «Включить миры»"));
                            }
                            zip.start_file(&rel, opts)
                                .map_err(|e| AppError::msg(format!("Ошибка упаковки {rel}: {e}")))?;
                            std::io::copy(&mut f, &mut zip)?;
                        }
                    }
                }
            }
            zip.finish()
                .map_err(|e| AppError::msg(format!("Не удалось завершить архив .mrpack: {e}")))?;
            Ok(())
        })();

        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, &output_path)?;
        Ok(std::fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0))
    })
    .await
    .map_err(|e| AppError::msg(format!("Ошибка экспорта сборки: {e}")))?
}

pub fn resolve_local_mrpack(archive_path: &std::path::Path) -> AppResult<ModpackPlan> {
    if !archive_path.is_file() {
        return Err(AppError::msg("Файл модпака не найден"));
    }
    let meta = std::fs::metadata(archive_path)?;
    if meta.len() > 2 * 1024 * 1024 * 1024 {
        return Err(AppError::msg("Файл сборки слишком большой"));
    }
    let index = read_index_from_archive(archive_path)?;
    let mc_version = crate::core::paths::safe_id(
        index
            .dependencies
            .get("minecraft")
            .ok_or_else(|| AppError::msg("В модпаке не указана версия Minecraft"))?,
    )?;
    let (loader, loader_version) = if let Some(v) = index.dependencies.get("neoforge") {
        let mut norm = crate::core::paths::safe_id(v)?;
        if mc_version == "1.20.1" && norm.starts_with("47.1.") {
            norm = format!("1.20.1-{norm}");
        }
        ("neoforge".to_string(), Some(norm))
    } else if let Some(v) = index.dependencies.get("forge") {
        let normalized = v
            .strip_prefix(&format!("{mc_version}-"))
            .unwrap_or(v.as_str());
        ("forge".to_string(), Some(crate::core::paths::safe_id(normalized)?))
    } else if let Some(v) = index.dependencies.get("quilt-loader") {
        ("quilt".to_string(), Some(crate::core::paths::safe_id(v)?))
    } else if let Some(v) = index.dependencies.get("fabric-loader") {
        ("fabric".to_string(), Some(crate::core::paths::safe_id(v)?))
    } else {
        ("vanilla".to_string(), None)
    };
    let stem = archive_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Импортированная сборка");
    let name = if index.name.trim().is_empty() {
        stem.to_string()
    } else {
        index.name.trim().to_string()
    };
    Ok(ModpackPlan {
        name: name.chars().take(60).collect(),
        summary: index.summary.clone(),
        version_id: "local".into(),
        project_id: "local".into(),
        project_title: name.chars().take(60).collect(),
        version_number: if index._version_id.is_empty() { "1.0".into() } else { index._version_id.clone() },
        icon_url: None,
        mc_version,
        loader,
        loader_version,
        archive_path: archive_path.to_path_buf(),
        index,
    })
}

#[cfg(test)]
mod tests {
    use super::{is_protocol_like_version, pick_exact_version, score_mod_hit, slug_candidates, ModrinthFile, ModrinthHashes, ModrinthHit, ModrinthVersion};

    fn fake_hit(slug: &str, title: &str, downloads: u64, library: bool) -> ModrinthHit {
        ModrinthHit {
            project_id: "TESTID12".into(),
            project_type: "mod".into(),
            slug: slug.into(),
            title: title.into(),
            description: String::new(),
            author: String::new(),
            categories: if library { vec!["library".into()] } else { vec![] },
            display_categories: vec![],
            versions: vec![],
            downloads,
            follows: 0,
            icon_url: None,
            date_modified: String::new(),
            latest_version: None,
            color: None,
        }
    }

    #[test]
    fn slug_candidates_handles_loader_swaps_and_underscores() {
        let forge = slug_candidates("fabric_language_kotlin", "forge");
        assert!(forge.contains(&"kotlin-for-forge".to_string()));
        assert!(forge.contains(&"fabric-language-kotlin".to_string()));

        let quilt = slug_candidates("fabric-networking-api-v1", "quilt");
        assert_eq!(quilt[0], "qsl");
        assert!(quilt.contains(&"fabric-api".to_string()));
    }

    #[test]
    fn score_mod_hit_prefers_exact_and_rejects_unrelated_hits() {
        let cands = slug_candidates("cloth_config", "fabric");
        let exact = fake_hit("cloth-config", "Cloth Config API", 50_000_000, true);
        let unrelated = fake_hit("better-storage", "Better Storage Overhaul", 1_000_000, false);
        assert!(score_mod_hit(&exact, &cands, "cloth_config") >= 100);
        assert_eq!(score_mod_hit(&unrelated, &cands, "cloth_config"), 0);
    }

    #[test]
    fn pick_exact_version_matches_bounded_segments() {
        let mk = |id: &str, vnum: &str, fname: &str| ModrinthVersion {
            id: id.into(),
            project_id: "TEST".into(),
            name: String::new(),
            version_number: vnum.into(),
            version_type: "release".into(),
            game_versions: vec!["1.20.1".into()],
            loaders: vec!["forge".into()],
            date_published: String::new(),
            downloads: 0,
            files: vec![ModrinthFile {
                filename: fname.into(),
                url: String::new(),
                primary: true,
                size: 100,
                hashes: ModrinthHashes::default(),
            }],
            dependencies: vec![],
        };
        let list = vec![
            mk("v_new", "1.20.1-1.5.51.2549", "sophisticatedcore-1.20.1-1.5.51.2549.jar"),
            mk("v_srv", "1.20.1-1.5.42.2509", "sophisticatedcore-1.20.1-1.5.42.2509.jar"),
        ];
        assert_eq!(pick_exact_version(&list, "1.5.42.2509").map(|v| v.id.as_str()), Some("v_srv"));
        assert_eq!(pick_exact_version(&list, "1.20.1-1.5.42.2509").map(|v| v.id.as_str()), Some("v_srv"));
        assert!(pick_exact_version(&list, "1.5.4").is_none());
        assert!(pick_exact_version(&list, "1.5.42").is_none());
        assert!(is_protocol_like_version("1.0"));
        assert!(is_protocol_like_version("1.0.0"));
        assert!(is_protocol_like_version("2"));
        assert!(!is_protocol_like_version("3.26.22.2264"));
        assert!(!is_protocol_like_version("2.1.2.7"));
    }
}
