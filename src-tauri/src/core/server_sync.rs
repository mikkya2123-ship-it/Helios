use crate::core::crash::normalize_mod_slug;
use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, read_response_bytes_limited};
use crate::core::models::Instance;
use crate::core::modrinth::MODRINTH_API;
use crate::core::paths::{atomic_write_bytes, safe_id, sanitize_filename, Paths};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest as _, Sha1};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::OnceLock;
use zip::ZipArchive;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerModEntry {
    pub filename: String,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub client_only: bool,
    #[serde(default)]
    pub client_only_reason: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerManifest {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub mc_version: String,
    #[serde(default)]
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub source: String,
    pub mods: Vec<ServerModEntry>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModMismatchEntry {
    pub key: String,
    pub title: String,
    pub client: ServerModEntry,
    pub server: ServerModEntry,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModSyncDiff {
    pub matched_count: usize,
    pub matched: Vec<ServerModEntry>,
    pub missing_on_client: Vec<ServerModEntry>,
    pub missing_on_server: Vec<ServerModEntry>,
    pub version_mismatches: Vec<ModMismatchEntry>,
    pub client_only_skipped: Vec<ServerModEntry>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModVersionFix {
    pub mod_id: String,
    pub slug: String,
    pub target_version: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PreflightModIssue {
    pub mod_id: String,
    pub slug: String,
    pub title: String,
    pub client_version: Option<String>,
    pub target_version: Option<String>,
    pub required: bool,
    pub reason: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    /// "ready" | "issues" | "mc_mismatch" | "offline" | "unsupported"
    pub status: String,
    pub headline: String,
    pub detail: String,
    /// "forge_ping" | "remote_mods" | "manifest" | "none"
    pub source: String,
    pub server_online: bool,
    pub latency_ms: Option<u64>,
    pub server_mc_version: Option<String>,
    pub server_loader: Option<String>,
    pub client_mc_version: String,
    pub client_loader: String,
    pub checked_count: usize,
    pub ignored_count: usize,
    pub truncated: bool,
    pub missing_mods: Vec<PreflightModIssue>,
    pub version_mismatches: Vec<PreflightModIssue>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KickDiagnosis {
    pub found: bool,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub detail: String,
    pub missing_slugs: Vec<String>,
    #[serde(default)]
    pub version_fixes: Vec<ModVersionFix>,
    #[serde(default)]
    pub server_mod_ids: Vec<String>,
    #[serde(default)]
    pub suggested_address: Option<String>,
    pub excerpt: String,
}

const KNOWN_CLIENT_ONLY: &[(&str, &str)] = &[
    ("sodium", "рендер-движок клиента"),
    ("embeddium", "рендер-движок клиента"),
    ("rubidium", "рендер-движок клиента"),
    ("iris", "шейдеры клиента"),
    ("oculus", "шейдеры клиента"),
    ("indium", "совместимость рендера Sodium"),
    ("sodium-extra", "настройки рендера клиента"),
    ("reeses-sodium-options", "меню настроек Sodium"),
    ("modmenu", "меню модов клиента"),
    ("entityculling", "оптимизация отрисовки клиента"),
    ("immediatelyfast", "оптимизация HUD и рендера"),
    ("entitytexturefeatures", "текстуры существ (клиент)"),
    ("entity-model-features", "модели существ (клиент)"),
    ("continuity", "соединяющиеся текстуры"),
    ("lambdynamiclights", "динамический свет клиента"),
    ("dynamic-fps", "лимит FPS в фоне"),
    ("dynamicfps", "лимит FPS в фоне"),
    ("bobby", "кеш чанков на клиенте"),
    ("replaymod", "запись реплеев"),
    ("zoomify", "зум камеры"),
    ("ok-zoomer", "зум камеры"),
    ("freelook", "свободная камера"),
    ("controlify", "поддержка геймпадов"),
    ("sound-physics-remastered", "звуковая физика клиента"),
    ("presence-footsteps", "звуки шагов клиента"),
    ("visuality", "частицы клиента"),
    ("eating-animation", "анимация еды"),
    ("betterf3", "оверлей F3"),
    ("better-f3", "оверлей F3"),
    ("xaeros-minimap", "миникарта клиента"),
    ("xaeros-world-map", "карта мира клиента"),
    ("chat-heads", "головы в чате"),
    ("blur", "размытие интерфейса"),
    ("borderless-mining", "окно без рамки"),
    ("cubes-without-borders", "окно без рамки"),
    ("cit-resewn", "пользовательские текстуры"),
    ("better-advancements", "окно достижений"),
    ("mouse-tweaks", "удобный инвентарь клиента"),
    ("inventory-profiles-next", "сортировка инвентаря клиента"),
    ("item-highlighter", "подсветка предметов"),
    ("legendary-tooltips", "оформление подсказок"),
    ("advancement-plaques", "уведомления достижений"),
    ("raised", "сдвиг HUD"),
    ("capes", "плащи клиента"),
];

pub fn check_client_only(
    mod_id: &str,
    slug: &str,
    filename: &str,
    env: Option<&str>,
) -> (bool, Option<String>) {
    if let Some(e) = env {
        if e.trim().eq_ignore_ascii_case("client") {
            return (true, Some("помечен в манифесте как client-only".into()));
        }
    }
    let id_norm = normalize_mod_slug(mod_id);
    let slug_norm = normalize_mod_slug(slug);
    let file_lower = filename.to_ascii_lowercase();
    for (needle, reason) in KNOWN_CLIENT_ONLY {
        if id_norm == *needle
            || slug_norm == *needle
            || file_lower.starts_with(&format!("{needle}-"))
            || file_lower.starts_with(&format!("{needle}_"))
        {
            return (true, Some((*reason).into()));
        }
    }
    (false, None)
}

fn sha1_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex::encode(hasher.finalize()))
}

fn re_toml_kv(key: &str) -> Regex {
    Regex::new(&format!(r#"(?m)^\s*{key}\s*=\s*"([^"]*)""#)).expect("valid toml regex")
}

fn extract_forge_toml_meta(text: &str) -> (String, String, String, Option<String>) {
    let mod_id = re_toml_kv("modId")
        .captures(text)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_default();
    let display = re_toml_kv("displayName")
        .captures(text)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_default();
    let version = re_toml_kv("version")
        .captures(text)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_default();
    let env = if text.to_ascii_lowercase().contains("displaytest=\"ignore_all_version\"") {
        None
    } else if text.to_ascii_lowercase().contains("client_only") {
        Some("client".into())
    } else {
        None
    };
    (mod_id, display, version, env)
}

pub fn clean_filename_stem(filename: &str) -> String {
    let base = filename
        .strip_suffix(".jar")
        .or_else(|| filename.strip_suffix(".JAR"))
        .or_else(|| filename.strip_suffix(".zip"))
        .unwrap_or(filename)
        .to_ascii_lowercase();
    let mut tokens: Vec<&str> = Vec::new();
    for part in base.split(|c: char| matches!(c, '-' | '_' | '+' | ' ')) {
        if part.is_empty() {
            continue;
        }
        let is_loader = matches!(part, "fabric" | "forge" | "neoforge" | "quilt" | "mc" | "snapshot");
        let is_ver = part
            .chars()
            .next()
            .map(|c| c.is_ascii_digit() || (c == 'v' && part.chars().nth(1).map(|n| n.is_ascii_digit()).unwrap_or(false)))
            .unwrap_or(false);
        if (is_loader || is_ver) && !tokens.is_empty() {
            break;
        }
        tokens.push(part);
    }
    if tokens.is_empty() {
        base
    } else {
        tokens.join("-")
    }
}

pub fn inspect_jar_mod(path: &Path) -> Option<ServerModEntry> {
    if !path.is_file() {
        return None;
    }
    let filename = path.file_name()?.to_string_lossy().to_string();
    if !filename.to_ascii_lowercase().ends_with(".jar") {
        return None;
    }
    let file_size = path.metadata().map(|m| m.len()).unwrap_or(0);
    let sha1 = sha1_file(path);

    let mut mod_id = String::new();
    let mut title = String::new();
    let mut version = String::new();
    let mut env: Option<String> = None;

    if let Ok(file) = std::fs::File::open(path) {
        if let Ok(mut zip) = ZipArchive::new(file) {
            let read_entry = |z: &mut ZipArchive<std::fs::File>, name: &str| -> Option<String> {
                let entry = z.by_name(name).ok()?;
                let mut raw = String::new();
                entry.take(64 * 1024).read_to_string(&mut raw).ok()?;
                Some(raw)
            };
            if let Some(raw) = read_entry(&mut zip, "fabric.mod.json") {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    mod_id = val.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    title = val.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    version = val.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    env = val.get("environment").and_then(|v| v.as_str()).map(|s| s.to_string());
                }
            } else if let Some(raw) = read_entry(&mut zip, "quilt.mod.json") {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    let q = val.get("quilt_loader").unwrap_or(&val);
                    mod_id = q.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    version = q.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    title = q
                        .get("metadata")
                        .and_then(|m| m.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    env = val
                        .get("minecraft")
                        .and_then(|m| m.get("environment"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                }
            } else if let Some(raw) = read_entry(&mut zip, "META-INF/neoforge.mods.toml") {
                (mod_id, title, version, env) = extract_forge_toml_meta(&raw);
            } else if let Some(raw) = read_entry(&mut zip, "META-INF/mods.toml") {
                (mod_id, title, version, env) = extract_forge_toml_meta(&raw);
            } else if let Some(raw) = read_entry(&mut zip, "mcmod.info") {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    let first = val
                        .as_array()
                        .and_then(|a| a.first())
                        .or_else(|| val.get("modList").and_then(|a| a.as_array()).and_then(|a| a.first()));
                    if let Some(m) = first {
                        mod_id = m.get("modid").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        title = m.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        version = m.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    }
                }
            }
        }
    }

    let slug = if !mod_id.is_empty() {
        normalize_mod_slug(&mod_id)
    } else {
        clean_filename_stem(&filename)
    };
    if title.is_empty() {
        title = if !mod_id.is_empty() {
            mod_id.clone()
        } else {
            clean_filename_stem(&filename)
        };
    }
    let (client_only, client_only_reason) = check_client_only(&mod_id, &slug, &filename, env.as_deref());

    Some(ServerModEntry {
        filename,
        mod_id,
        slug,
        title,
        version,
        project_id: None,
        version_id: None,
        sha1,
        file_size,
        download_url: None,
        client_only,
        client_only_reason,
    })
}

pub fn scan_mods_dir(dir: &Path) -> Vec<ServerModEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<ServerModEntry> = entries
        .flatten()
        .filter_map(|e| inspect_jar_mod(&e.path()))
        .collect();
    out.sort_by(|a, b| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()));
    out
}

/// Enriches mod entries in one batch request to Modrinth `POST /v2/version_files`.
pub async fn enrich_mods_via_modrinth(mods: &mut [ServerModEntry]) {
    let hashes: Vec<String> = mods
        .iter()
        .filter_map(|m| m.sha1.clone())
        .filter(|h| !h.is_empty())
        .collect();
    if hashes.is_empty() {
        return;
    }
    let body = serde_json::json!({
        "hashes": hashes,
        "algorithm": "sha1"
    });
    let Ok(resp) = client()
        .post(format!("{MODRINTH_API}/version_files"))
        .timeout(std::time::Duration::from_secs(20))
        .json(&body)
        .send()
        .await
    else {
        return;
    };
    if !resp.status().is_success() {
        return;
    }
    let Ok(bytes) = read_response_bytes_limited(resp, 8 * 1024 * 1024).await else {
        return;
    };
    let Ok(map) = serde_json::from_slice::<HashMap<String, Value>>(&bytes) else {
        return;
    };

    let mut project_ids: Vec<String> = Vec::new();
    for m in mods.iter_mut() {
        let Some(ref h) = m.sha1 else { continue };
        let Some(v) = map.get(h) else { continue };
        if let Some(pid) = v.get("project_id").and_then(|x| x.as_str()) {
            m.project_id = Some(pid.to_string());
            if !project_ids.iter().any(|x| x == pid) {
                project_ids.push(pid.to_string());
            }
        }
        if let Some(vid) = v.get("id").and_then(|x| x.as_str()) {
            m.version_id = Some(vid.to_string());
        }
        if let Some(vnum) = v.get("version_number").and_then(|x| x.as_str()) {
            if !vnum.is_empty() {
                m.version = vnum.to_string();
            }
        }
        if let Some(files) = v.get("files").and_then(|x| x.as_array()) {
            let primary = files
                .iter()
                .find(|f| f.get("primary").and_then(|b| b.as_bool()) == Some(true))
                .or_else(|| files.first());
            if let Some(url) = primary.and_then(|f| f.get("url")).and_then(|u| u.as_str()) {
                m.download_url = Some(url.to_string());
            }
        }
    }

    if project_ids.is_empty() {
        return;
    }
    let Ok(ids_param) = serde_json::to_string(&project_ids) else {
        return;
    };
    let Ok(presp) = client()
        .get(format!("{MODRINTH_API}/projects"))
        .query(&[("ids", ids_param)])
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
    else {
        return;
    };
    if !presp.status().is_success() {
        return;
    }
    let Ok(pbytes) = read_response_bytes_limited(presp, 8 * 1024 * 1024).await else {
        return;
    };
    let Ok(projects) = serde_json::from_slice::<Vec<Value>>(&pbytes) else {
        return;
    };
    let pmap: HashMap<String, &Value> = projects
        .iter()
        .filter_map(|p| p.get("id").and_then(|v| v.as_str()).map(|id| (id.to_string(), p)))
        .collect();
    for m in mods.iter_mut() {
        let Some(ref pid) = m.project_id else { continue };
        let Some(proj) = pmap.get(pid) else { continue };
        if let Some(slug) = proj.get("slug").and_then(|v| v.as_str()) {
            if !slug.is_empty() {
                m.slug = slug.to_string();
            }
        }
        if let Some(title) = proj.get("title").and_then(|v| v.as_str()) {
            if !title.is_empty() {
                m.title = title.to_string();
            }
        }
        let server_side = proj.get("server_side").and_then(|v| v.as_str()).unwrap_or("");
        let client_side = proj.get("client_side").and_then(|v| v.as_str()).unwrap_or("");
        if server_side == "unsupported" && client_side != "unsupported" {
            m.client_only = true;
            m.client_only_reason = Some("Modrinth: server_side = unsupported".into());
        } else if !m.client_only {
            let (co, reason) = check_client_only(&m.mod_id, &m.slug, &m.filename, None);
            if co {
                m.client_only = true;
                m.client_only_reason = reason;
            }
        }
    }
}

pub async fn build_instance_manifest(
    paths: &Paths,
    instance: &Instance,
    server_name: &str,
    include_client_only: bool,
    enrich_online: bool,
) -> ServerManifest {
    let mods_dir = paths.instance_dir(&instance.id).join("mods");
    let mut mods = tokio::task::spawn_blocking(move || scan_mods_dir(&mods_dir))
        .await
        .unwrap_or_default();
    if enrich_online {
        enrich_mods_via_modrinth(&mut mods).await;
    }
    if !include_client_only {
        mods.retain(|m| !m.client_only);
    }
    ServerManifest {
        schema_version: 1,
        name: server_name.to_string(),
        mc_version: instance.version_id.clone(),
        loader: instance.loader.clone(),
        loader_version: instance.loader_version.clone(),
        created_at: Utc::now().to_rfc3339(),
        source: "instance".into(),
        mods,
    }
}

pub fn save_cached_manifest(
    paths: &Paths,
    server_id: &str,
    manifest: &ServerManifest,
) -> AppResult<()> {
    let id = safe_id(server_id)?;
    let file = paths.server_manifests_dir().join(format!("{id}.json"));
    let bytes = serde_json::to_vec_pretty(manifest)?;
    atomic_write_bytes(&file, &bytes)
}

pub fn load_cached_manifest(paths: &Paths, server_id: &str) -> Option<ServerManifest> {
    let id = safe_id(server_id).ok()?;
    let file = paths.server_manifests_dir().join(format!("{id}.json"));
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn delete_cached_manifest(paths: &Paths, server_id: &str) {
    if let Ok(id) = safe_id(server_id) {
        let _ = std::fs::remove_file(paths.server_manifests_dir().join(format!("{id}.json")));
    }
}

pub fn import_manifest_from_file(path: &Path) -> AppResult<ServerManifest> {
    if !path.is_file() {
        return Err(AppError::msg("Файл манифеста не найден"));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "mrpack" {
        let file = std::fs::File::open(path)?;
        let mut zip = ZipArchive::new(file)?;
        let entry = zip
            .by_name("modrinth.index.json")
            .map_err(|_| AppError::msg("В архиве .mrpack нет modrinth.index.json"))?;
        let mut raw = String::new();
        entry.take(8 * 1024 * 1024).read_to_string(&mut raw)?;
        let idx: Value = serde_json::from_str(&raw)?;
        let name = idx
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Модпак")
            .to_string();
        let deps = idx.get("dependencies").and_then(|v| v.as_object());
        let mc_version = deps
            .and_then(|d| d.get("minecraft"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let (loader, loader_version) = if let Some(v) = deps.and_then(|d| d.get("neoforge")).and_then(|v| v.as_str()) {
            ("neoforge".to_string(), Some(v.to_string()))
        } else if let Some(v) = deps.and_then(|d| d.get("forge")).and_then(|v| v.as_str()) {
            ("forge".to_string(), Some(v.to_string()))
        } else if let Some(v) = deps.and_then(|d| d.get("quilt-loader")).and_then(|v| v.as_str()) {
            ("quilt".to_string(), Some(v.to_string()))
        } else if let Some(v) = deps.and_then(|d| d.get("fabric-loader")).and_then(|v| v.as_str()) {
            ("fabric".to_string(), Some(v.to_string()))
        } else {
            ("vanilla".to_string(), None)
        };
        let mut mods = Vec::new();
        if let Some(files) = idx.get("files").and_then(|v| v.as_array()) {
            for f in files {
                let rel = f.get("path").and_then(|v| v.as_str()).unwrap_or("");
                if !rel.starts_with("mods/") || !rel.to_ascii_lowercase().ends_with(".jar") {
                    continue;
                }
                let server_env = f
                    .get("env")
                    .and_then(|e| e.get("server"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let fname = rel.rsplit('/').next().unwrap_or(rel).to_string();
                let slug = clean_filename_stem(&fname);
                let sha1 = f
                    .get("hashes")
                    .and_then(|h| h.get("sha1"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let file_size = f.get("fileSize").and_then(|v| v.as_u64()).unwrap_or(0);
                let download_url = f
                    .get("downloads")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string());
                let (co, reason) = check_client_only(
                    &slug,
                    &slug,
                    &fname,
                    if server_env == "unsupported" { Some("client") } else { None },
                );
                mods.push(ServerModEntry {
                    filename: fname,
                    mod_id: String::new(),
                    slug: slug.clone(),
                    title: slug,
                    version: String::new(),
                    project_id: None,
                    version_id: None,
                    sha1,
                    file_size,
                    download_url,
                    client_only: co,
                    client_only_reason: reason,
                });
            }
        }
        return Ok(ServerManifest {
            schema_version: 1,
            name,
            mc_version,
            loader,
            loader_version,
            created_at: Utc::now().to_rfc3339(),
            source: "mrpack".into(),
            mods,
        });
    }

    let raw = std::fs::read_to_string(path)?;
    if raw.len() > 8 * 1024 * 1024 {
        return Err(AppError::msg("Файл манифеста слишком большой"));
    }
    let mut parsed: ServerManifest = serde_json::from_str(&raw)
        .map_err(|e| AppError::msg(format!("Некорректный JSON-манифест сервера: {e}")))?;
    if parsed.schema_version == 0 {
        parsed.schema_version = 1;
    }
    if parsed.source.is_empty() {
        parsed.source = "json".into();
    }
    Ok(parsed)
}

/// Builds a ServerManifest from a plain list of remote filenames (e.g. exaroton/Pterodactyl/SFTP `/mods`).
pub fn manifest_from_filenames(name: &str, filenames: Vec<String>, source: &str) -> ServerManifest {
    let mut mods: Vec<ServerModEntry> = filenames
        .into_iter()
        .filter(|n| n.to_ascii_lowercase().ends_with(".jar"))
        .map(|filename| {
            let slug = clean_filename_stem(&filename);
            let (co, reason) = check_client_only(&slug, &slug, &filename, None);
            ServerModEntry {
                filename,
                mod_id: String::new(),
                slug: slug.clone(),
                title: slug,
                version: String::new(),
                project_id: None,
                version_id: None,
                sha1: None,
                file_size: 0,
                download_url: None,
                client_only: co,
                client_only_reason: reason,
            }
        })
        .collect();
    mods.sort_by(|a, b| a.filename.to_ascii_lowercase().cmp(&b.filename.to_ascii_lowercase()));
    ServerManifest {
        schema_version: 1,
        name: name.to_string(),
        mc_version: String::new(),
        loader: String::new(),
        loader_version: None,
        created_at: Utc::now().to_rfc3339(),
        source: source.to_string(),
        mods,
    }
}

pub fn match_key(m: &ServerModEntry) -> String {
    if let Some(ref pid) = m.project_id {
        if !pid.trim().is_empty() {
            return format!("pid:{}", pid.trim().to_ascii_lowercase());
        }
    }
    let slug_src = if !m.slug.trim().is_empty() {
        &m.slug
    } else if !m.mod_id.trim().is_empty() {
        &m.mod_id
    } else {
        &m.filename
    };
    let norm = normalize_mod_slug(slug_src);
    if !norm.is_empty() {
        format!("slug:{norm}")
    } else {
        format!("file:{}", clean_filename_stem(&m.filename))
    }
}

fn find_matching_index(haystack: &[ServerModEntry], used: &HashSet<usize>, needle: &ServerModEntry) -> Option<usize> {
    // 1. Exact SHA-1 match
    if let Some(ref h) = needle.sha1 {
        if !h.is_empty() {
            if let Some(i) = haystack
                .iter()
                .enumerate()
                .find(|(i, x)| !used.contains(i) && x.sha1.as_deref() == Some(h.as_str()))
                .map(|(i, _)| i)
            {
                return Some(i);
            }
        }
    }
    // 2. Exact filename match
    if let Some(i) = haystack
        .iter()
        .enumerate()
        .find(|(i, x)| !used.contains(i) && x.filename.eq_ignore_ascii_case(&needle.filename))
        .map(|(i, _)| i)
    {
        return Some(i);
    }
    // 3. Exact Modrinth project_id match
    if let Some(ref pid) = needle.project_id {
        if !pid.is_empty() {
            if let Some(i) = haystack
                .iter()
                .enumerate()
                .find(|(i, x)| {
                    !used.contains(i)
                        && x.project_id
                            .as_deref()
                            .map(|p| p.eq_ignore_ascii_case(pid))
                            .unwrap_or(false)
                })
                .map(|(i, _)| i)
            {
                return Some(i);
            }
        }
    }
    // 4. Normalized slug / cleaned filename stem match
    let n_stem = clean_filename_stem(&needle.filename);
    let n_slug = normalize_mod_slug(if !needle.slug.is_empty() { &needle.slug } else { &n_stem });
    haystack
        .iter()
        .enumerate()
        .find(|(i, x)| {
            if used.contains(i) {
                return false;
            }
            let x_stem = clean_filename_stem(&x.filename);
            let x_slug = normalize_mod_slug(if !x.slug.is_empty() { &x.slug } else { &x_stem });
            (!n_slug.is_empty() && n_slug == x_slug) || (!n_stem.is_empty() && n_stem == x_stem)
        })
        .map(|(i, _)| i)
}

pub fn compute_sync_diff(client_mods: &[ServerModEntry], server_mods: &[ServerModEntry]) -> ModSyncDiff {
    let mut diff = ModSyncDiff::default();
    let mut used_server: HashSet<usize> = HashSet::new();

    for c in client_mods {
        if let Some(s_idx) = find_matching_index(server_mods, &used_server, c) {
            used_server.insert(s_idx);
            let s = &server_mods[s_idx];
            let same_file = c.filename.eq_ignore_ascii_case(&s.filename);
            let same_hash = c.sha1.is_some() && c.sha1 == s.sha1;
            let same_ver = !c.version.is_empty() && c.version.eq_ignore_ascii_case(&s.version);
            if same_file || same_hash || same_ver {
                diff.matched_count += 1;
                diff.matched.push(c.clone());
            } else {
                diff.version_mismatches.push(ModMismatchEntry {
                    key: match_key(c),
                    title: if !c.title.is_empty() { c.title.clone() } else { s.title.clone() },
                    client: c.clone(),
                    server: s.clone(),
                });
            }
        } else if c.client_only {
            diff.client_only_skipped.push(c.clone());
        } else {
            diff.missing_on_server.push(c.clone());
        }
    }

    for (i, s) in server_mods.iter().enumerate() {
        if !used_server.contains(&i) {
            // Skip client-only mods listed accidentally in a manifest
            if !s.client_only {
                diff.missing_on_client.push(s.clone());
            }
        }
    }

    diff
}

/// Exports server-compatible mods from an instance into a zip archive alongside `helios-server.json`.
pub async fn export_server_mods_zip(
    paths: &Paths,
    instance: &Instance,
    server_name: &str,
    out_zip: &Path,
) -> AppResult<(usize, usize)> {
    let manifest = build_instance_manifest(paths, instance, server_name, true, true).await;
    let mods_dir = paths.instance_dir(&instance.id).join("mods");
    let out_path = out_zip.to_path_buf();
    let manifest_clone = manifest.clone();

    tokio::task::spawn_blocking(move || -> AppResult<(usize, usize)> {
        let mut included = 0usize;
        let mut skipped_client = 0usize;
        let tmp = out_path.with_extension("zip.tmp");
        let res = (|| -> AppResult<()> {
            let file = std::fs::File::create(&tmp)?;
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            let mut server_only_mods = Vec::new();
            for m in &manifest_clone.mods {
                if m.client_only {
                    skipped_client += 1;
                    continue;
                }
                let Ok(safe) = sanitize_filename(&m.filename) else {
                    continue;
                };
                let src = mods_dir.join(&safe);
                if !src.is_file() {
                    continue;
                }
                let mut f = std::fs::File::open(&src)?;
                zip.start_file(format!("mods/{safe}"), opts)
                    .map_err(|e| AppError::msg(format!("Ошибка упаковки {safe}: {e}")))?;
                std::io::copy(&mut f, &mut zip)?;
                included += 1;
                server_only_mods.push(m.clone());
            }
            let exported_manifest = ServerManifest {
                mods: server_only_mods,
                ..manifest_clone.clone()
            };
            let json_bytes = serde_json::to_vec_pretty(&exported_manifest)?;
            let json_opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("helios-server.json", json_opts)
                .map_err(|e| AppError::msg(format!("Ошибка записи манифеста: {e}")))?;
            zip.write_all(&json_bytes)?;
            zip.finish()
                .map_err(|e| AppError::msg(format!("Не удалось завершить архив: {e}")))?;
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, &out_path)?;
        Ok((included, skipped_client))
    })
    .await
    .map_err(|e| AppError::msg(format!("Ошибка экспорта: {e}")))?
}

fn read_tail_text(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let offset = len.saturating_sub(max_bytes);
    let _ = file.seek(SeekFrom::Start(offset));
    let mut buf = Vec::new();
    file.take(max_bytes).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn slice_last_connection_attempt(text: &str) -> &str {
    let mut last_idx = None;
    let mut pos = 0usize;
    for line in text.split_inclusive('\n') {
        let lower = line.to_ascii_lowercase();
        if lower.contains("connecting to ")
            || lower.contains("starting new vanilla impl connection")
            || lower.contains("connecting to server")
        {
            last_idx = Some(pos);
        }
        pos += line.len();
    }
    match last_idx {
        Some(idx) => &text[idx..],
        None => text,
    }
}

fn read_connection_logs(paths: &Paths, instance_id: &str) -> Option<(String, String)> {
    let logs_dir = paths.instance_dir(instance_id).join("logs");
    let latest_path = logs_dir.join("latest.log");
    let primary_path = if latest_path.is_file() {
        latest_path
    } else {
        let mut best: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
        for entry in std::fs::read_dir(&logs_dir).ok()?.flatten() {
            let p = entry.path();
            if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("log") {
                continue;
            }
            if p.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case("debug.log")).unwrap_or(false) {
                continue;
            }
            let Ok(mt) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            if best.as_ref().map(|(t, _)| mt > *t).unwrap_or(true) {
                best = Some((mt, p));
            }
        }
        best?.1
    };

    let primary_mtime = std::fs::metadata(&primary_path).and_then(|m| m.modified()).ok();
    let primary_text = read_tail_text(&primary_path, 1024 * 1024)?;
    let primary_slice = slice_last_connection_attempt(&primary_text).to_string();

    // Forge writes exact server-side channel version numbers into debug.log, not latest.log.
    let debug_path = logs_dir.join("debug.log");
    let mut debug_slice_owned = String::new();
    if debug_path.is_file() {
        let fresh_enough = match (
            primary_mtime,
            std::fs::metadata(&debug_path).and_then(|m| m.modified()).ok(),
        ) {
            (Some(pm), Some(dm)) => {
                let diff = if pm > dm { pm.duration_since(dm) } else { dm.duration_since(pm) };
                diff.map(|d| d.as_secs() <= 300).unwrap_or(true)
            }
            _ => true,
        };
        if fresh_enough {
            if let Some(dbg_text) = read_tail_text(&debug_path, 1536 * 1024) {
                debug_slice_owned = slice_last_connection_attempt(&dbg_text).to_string();
            }
        }
    }

    Some((primary_slice, debug_slice_owned))
}

fn re_kick_mod_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:missing|requires?)\s+(?:mod\s+)?'?([a-z0-9_-]{2,40})'?|([a-z0-9_-]{2,40}):[a-z0-9_.-]+\s*-\s*server is missing|([a-z0-9_-]{2,40})\s*:\s*missing on client")
            .expect("valid kick regex")
    })
}

fn re_registry_entry() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?im)^\s*minecraft:[a-z0-9_/.-]+\s*:\s*([a-z0-9_.-]{2,40}):[a-z0-9_/.-]+\s*$")
            .expect("valid registry entry regex")
    })
}

fn re_aternos_host() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b([a-z0-9-]+\.aternos\.host(?::\d{1,5})?)\b").expect("valid aternos host regex")
    })
}

fn re_channel_rejected_version() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)Channel\s+'([a-z0-9_.-]+):[a-z0-9_./-]+'\s*:\s*Version test of\s+'([^']+)'\s*from server\s*:\s*REJECTED")
            .expect("valid channel reject regex")
    })
}

fn re_channels_rejected_list() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)Channels\s+\[([^\]]+)\]\s+rejected their (server|client) side version number")
            .expect("valid channels list regex")
    })
}

fn is_optional_or_perf_server_mod(mod_id: &str) -> bool {
    matches!(
        mod_id.trim().to_ascii_lowercase().as_str(),
        "canary"
            | "modernfix"
            | "memoryleakfix"
            | "clumps"
            | "spark"
            | "nochatreports"
            | "mixinextras"
            | "ferritecore"
            | "lithium"
            | "radium"
            | "starlight"
            | "c2me"
            | "embeddium"
            | "sodium"
            | "iris"
            | "oculus"
            | "entityculling"
            | "immediatelyfast"
            | "kuma_api"
            | "kuma-api"
            | "servercore"
            | "chunky"
            | "luckperms"
            | "essential"
    )
}

fn diff_missing_server_mods(server_mod_ids: &[String], client_mod_ids: &HashSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for id in server_mod_ids {
        let lower = id.trim().to_ascii_lowercase();
        if lower.is_empty()
            || is_loader_namespace(&lower)
            || is_optional_or_perf_server_mod(&lower)
            || client_mod_ids.contains(&lower)
        {
            continue;
        }
        let slug = normalize_mod_slug(&lower);
        if !slug.is_empty() && !client_mod_ids.contains(&slug) && !out.contains(&slug) {
            out.push(slug);
            if out.len() >= 12 {
                break;
            }
        }
    }
    out
}

fn read_client_mod_ids(paths: &Paths, instance_id: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mods_dir = paths.instance_dir(instance_id).join("mods");
    let Ok(entries) = std::fs::read_dir(&mods_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_jar = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("jar"))
            .unwrap_or(false);
        if !is_jar {
            continue;
        }
        if let Some(id) = crate::core::modrinth::read_any_mod_id(&p) {
            let norm = normalize_mod_slug(&id);
            out.insert(id.to_ascii_lowercase());
            if !norm.is_empty() {
                out.insert(norm);
            }
        }
    }
    out
}

fn re_server_mod_list() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)Logging into server with mod list\s+\[([^\]]+)\]")
            .expect("valid server mod list regex")
    })
}

fn is_loader_namespace(id: &str) -> bool {
    matches!(
        id.trim().to_ascii_lowercase().as_str(),
        "minecraft" | "fml" | "forge" | "neoforge" | "fabric" | "quilt" | "mixinextras"
    )
}

fn extract_aternos_redirect_host(text: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    let lines: Vec<&str> = text.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        // Never mistake a normal "Connecting to kinkajou.aternos.host, 27552" line for a redirect error.
        if lower.contains("connecting to ") || lower.contains("server connector") {
            continue;
        }
        let Some(m) = re_aternos_host().captures(line).and_then(|c| c.get(1)) else {
            continue;
        };
        let addr = m.as_str().to_string();
        let prev_lower = idx
            .checked_sub(1)
            .and_then(|i| lines.get(i))
            .map(|l| l.to_ascii_lowercase())
            .unwrap_or_default();
        let next_lower = lines
            .get(idx + 1)
            .map(|l| l.to_ascii_lowercase())
            .unwrap_or_default();
        if lower.contains("different address")
            || lower.contains("try to connect")
            || lower.contains("aternos.org/connect")
            || prev_lower.contains("try to connect")
            || prev_lower.contains("different address")
            || next_lower.contains("aternos.org/connect")
        {
            return Some(addr);
        }
        if fallback.is_none() && line.trim().eq_ignore_ascii_case(&addr) {
            fallback = Some(addr);
        }
    }
    fallback
}

fn extract_server_mod_ids(text: &str) -> Vec<String> {
    let Some(last_caps) = re_server_mod_list().captures_iter(text).last() else {
        return Vec::new();
    };
    let list_raw = last_caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let mut out = Vec::new();
    for part in list_raw.split(',') {
        let clean = part.trim().to_ascii_lowercase();
        if !clean.is_empty() && !is_loader_namespace(&clean) && !out.contains(&clean) {
            out.push(clean);
            if out.len() >= 400 {
                break;
            }
        }
    }
    out
}

pub fn parse_server_kick_text(text: &str, loader: &str) -> KickDiagnosis {
    parse_server_kick_focused(slice_last_connection_attempt(text), loader)
}

fn parse_server_kick_focused(focused: &str, loader: &str) -> KickDiagnosis {
    let lower = focused.to_ascii_lowercase();
    let server_mod_ids = extract_server_mod_ids(focused);
    let excerpt: String = focused
        .lines()
        .rev()
        .take(28)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(2000)
        .collect();

    // 1. Exact Forge/NeoForge channel version mismatch (debug.log + latest.log fallback)
    let mut version_fixes: Vec<ModVersionFix> = Vec::new();
    let mut absent_on_server: Vec<String> = Vec::new();
    for caps in re_channel_rejected_version().captures_iter(focused) {
        let mod_id = caps.get(1).map(|m| m.as_str()).unwrap_or("").trim().to_ascii_lowercase();
        let ver_raw = caps.get(2).map(|m| m.as_str()).unwrap_or("").trim();
        if mod_id.is_empty() || is_loader_namespace(&mod_id) {
            continue;
        }
        let slug = normalize_mod_slug(&mod_id);
        if ver_raw.to_ascii_uppercase().starts_with("ABSENT") {
            if !absent_on_server.contains(&slug) {
                absent_on_server.push(slug);
            }
            continue;
        }
        let target_version = if ver_raw.is_empty() { None } else { Some(ver_raw.to_string()) };
        if let Some(existing) = version_fixes.iter_mut().find(|v| v.mod_id == mod_id) {
            if existing.target_version.is_none() && target_version.is_some() {
                existing.target_version = target_version;
            }
        } else {
            version_fixes.push(ModVersionFix { mod_id, slug, target_version });
        }
    }
    let mut client_side_rejected: Vec<String> = Vec::new();
    for caps in re_channels_rejected_list().captures_iter(focused) {
        let raw_list = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let side = caps.get(2).map(|m| m.as_str()).unwrap_or("server").to_ascii_lowercase();
        for item in raw_list.split(',') {
            let ns = item.trim().split(':').next().unwrap_or("").trim().to_ascii_lowercase();
            if ns.is_empty() || is_loader_namespace(&ns) {
                continue;
            }
            let slug = normalize_mod_slug(&ns);
            if side == "client" {
                if !client_side_rejected.contains(&slug) {
                    client_side_rejected.push(slug);
                }
            } else if !version_fixes.iter().any(|v| v.mod_id == ns) && !absent_on_server.contains(&slug) {
                version_fixes.push(ModVersionFix {
                    slug,
                    mod_id: ns,
                    target_version: None,
                });
            }
        }
    }
    if !client_side_rejected.is_empty() && version_fixes.is_empty() {
        return KickDiagnosis {
            found: true,
            kind: "mod_mismatch".into(),
            title: "Сервер отклонил моды клиента".into(),
            summary: format!("На стороне сервера не прошёл канал: {}.", client_side_rejected.join(", ")),
            detail: "Нажмите «Исправить автоматически» — Helios установит недостающие моды с Modrinth (или обновит их до нужной версии).".into(),
            missing_slugs: client_side_rejected,
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if !version_fixes.is_empty() {
        let parts: Vec<String> = version_fixes
            .iter()
            .map(|vf| match &vf.target_version {
                Some(v) => format!("{} (сервер: {v})", vf.slug),
                None => vf.slug.clone(),
            })
            .collect();
        let has_exact = version_fixes.iter().any(|v| v.target_version.is_some());
        let absent_note = if absent_on_server.is_empty() {
            String::new()
        } else {
            format!(" На сервере нет: {}.", absent_on_server.join(", "))
        };
        let detail = if has_exact {
            format!("Helios прочитал debug.log и знает точные версии сервера. Нажмите «Исправить автоматически» — он скачает нужные версии с Modrinth и уберёт старые файлы в отключённые.{absent_note}")
        } else {
            format!("В latest.log нет точных номеров версий (они пишутся в debug.log). Сверьте версии на экране игры или перезапустите сборку через Helios.{absent_note}")
        };
        return KickDiagnosis {
            found: true,
            kind: "mod_version_mismatch".into(),
            title: "Не совпадают версии модов с сервером".into(),
            summary: format!("Разные версии: {}.", parts.join(", ")),
            detail,
            missing_slugs: vec![],
            version_fixes,
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }

    if lower.contains("failed to verify username") || lower.contains("invalid session") || lower.contains("not authenticated") {
        return KickDiagnosis {
            found: true,
            kind: "auth".into(),
            title: "Сервер требует лицензию Microsoft".into(),
            summary: "У сервера включён режим online-mode=true, а сейчас используется локальный (офлайн) профиль.".into(),
            detail: "Либо войдите через Microsoft в Helios, либо включите cracked/offline в настройках сервера (для локального сервера: online-mode=false).".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("you are not white-listed") || lower.contains("not whitelisted") {
        return KickDiagnosis {
            found: true,
            kind: "whitelist".into(),
            title: "Вас нет в белом списке (whitelist)".into(),
            summary: "Сервер закрыт белым списком игроков.".into(),
            detail: "Добавьте свой ник командой `whitelist add <ник>` в консоли сервера или попросите владельца.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("already connected to this proxy") || lower.contains("you are already logged in") || lower.contains("already playing") {
        return KickDiagnosis {
            found: true,
            kind: "already_connected".into(),
            title: "Прошлая сессия ещё не закрылась".into(),
            summary: "Сервер считает, что ваш ник всё ещё в игре.".into(),
            detail: "Подождите 10–15 секунд и нажмите «Войти в игру» ещё раз.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("you are banned") || lower.contains("permanently banned") || lower.contains("banned from this server") {
        return KickDiagnosis {
            found: true,
            kind: "banned".into(),
            title: "Доступ на сервер ограничен (бан)".into(),
            summary: "Сервер отклонил вход из-за блокировки аккаунта или IP.".into(),
            detail: "Проверьте список банов в панели сервера или свяжитесь с администратором.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("missing profile public key") || lower.contains("invalid signature") {
        return KickDiagnosis {
            found: true,
            kind: "chat_signature".into(),
            title: "Ошибка подписи профиля".into(),
            summary: "Сервер требует криптографическую подпись сообщений Microsoft.".into(),
            detail: "Войдите через Microsoft или выключите `enforce-secure-profile` на стороне сервера.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("outdated client") || lower.contains("incompatible client") {
        return KickDiagnosis {
            found: true,
            kind: "version".into(),
            title: "Устаревшая версия Minecraft на ПК".into(),
            summary: "Сервер работает на более новой версии игры, чем текущий инстанс.".into(),
            detail: "Выберите инстанс с версией сервера или создайте новый.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("outdated server") || lower.contains("this server is only compatible") {
        return KickDiagnosis {
            found: true,
            kind: "version".into(),
            title: "Сервер на другой версии Minecraft".into(),
            summary: "Версия вашего клиента не совпадает с версией сервера.".into(),
            detail: "Запустите инстанс под версию сервера или обновите ядро на хостинге.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }
    if lower.contains("mismatched mod channel list")
        || lower.contains("fatally missing registry entries")
        || lower.contains("failed to load registry")
        || lower.contains("incomplete set of tags received from server")
        || lower.contains("server is missing")
        || lower.contains("missing on client")
        || lower.contains("network mismatch")
        || lower.contains("mismatched mod list")
    {
        let mut slugs: Vec<String> = Vec::new();
        for caps in re_registry_entry().captures_iter(focused) {
            let raw = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let norm = normalize_mod_slug(raw);
            if !norm.is_empty()
                && !matches!(norm.as_str(), "minecraft" | "forge" | "neoforge" | "fabric" | "quilt" | "c")
                && !slugs.contains(&norm)
            {
                slugs.push(norm);
            }
            if slugs.len() >= 16 {
                break;
            }
        }
        for caps in re_kick_mod_id().captures_iter(focused) {
            let full = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let fl = full.to_ascii_lowercase();
            // Skip vanilla sound engine warnings like "Missing sound for event: ..."
            if fl == "missing sound" {
                continue;
            }
            let raw = caps
                .get(1)
                .or_else(|| caps.get(2))
                .or_else(|| caps.get(3))
                .map(|m| m.as_str())
                .unwrap_or("");
            let norm = normalize_mod_slug(raw);
            if !norm.is_empty()
                && !matches!(
                    norm.as_str(),
                    "the"
                        | "mod"
                        | "mods"
                        | "this"
                        | "server"
                        | "client"
                        | "minecraft"
                        | "forge"
                        | "fabric"
                        | "neoforge"
                        | "quilt"
                        | "registry"
                        | "entries"
                        | "entry"
                        | "sound"
                        | "sounds"
                        | "event"
                        | "events"
                        | "file"
                        | "files"
                        | "data"
                        | "world"
                        | "channel"
                        | "channels"
                        | "mapping"
                        | "mappings"
                        | "tag"
                        | "tags"
                        | "block"
                        | "item"
                        | "entity"
                        | "asset"
                        | "assets"
                        | "texture"
                        | "textures"
                        | "model"
                        | "recipe"
                        | "class"
                        | "key"
                        | "value"
                        | "unknown"
                        | "default"
                        | "missing"
                        | "for"
                )
                && !slugs.contains(&norm)
            {
                slugs.push(norm);
            }
            if slugs.len() >= 16 {
                break;
            }
        }
        let summary = if slugs.is_empty() {
            format!(
                "Набор или версии модов на ПК не совпадают с сервером ({}).",
                if loader.is_empty() { "загрузчик" } else { loader }
            )
        } else {
            format!("Обнаружено несовпадение по модам: {}.", slugs.join(", "))
        };
        return KickDiagnosis {
            found: true,
            kind: "mod_mismatch".into(),
            title: "Не совпадают моды с сервером".into(),
            summary,
            detail: "Нажмите «Исправить автоматически» ниже — Helios скачает недостающие моды вместе с зависимостями.".into(),
            missing_slugs: slugs,
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }

    if let Some(dyn_addr) = extract_aternos_redirect_host(focused) {
        return KickDiagnosis {
            found: true,
            kind: "dyn_ip".into(),
            title: "Aternos попросил динамический адрес".into(),
            summary: format!("Вместо обычного адреса сервер просит зайти через {dyn_addr}."),
            detail: "Нажмите «Подключить через этот адрес» — Helios сразу запустит игру напрямую. Чтобы постоянно заходить по *.aternos.me, можно сменить DNS в Windows на 1.1.1.1 или 8.8.8.8.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: Some(dyn_addr),
            excerpt,
        };
    }

    if lower.contains("this server is offline")
        || lower.contains("connection refused")
        || lower.contains("connection timed out")
        || lower.contains("unknown host")
        || lower.contains("connection reset")
    {
        let is_aternos = lower.contains("aternos.me");
        return KickDiagnosis {
            found: true,
            kind: "offline".into(),
            title: "Сервер выключен или не отвечает".into(),
            summary: "Не удалось достучаться до сервера Minecraft.".into(),
            detail: if is_aternos {
                "Если сервер запущен — проверьте динамический адрес *.aternos.host:порт или смените DNS в Windows на 1.1.1.1 / 8.8.8.8.".into()
            } else {
                "Если это Aternos — запустите его на сайте aternos.org. Для exaroton / Pterodactyl / локального сервера нажмите «Запустить» прямо в Helios.".into()
            },
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }

    if lower.contains("aternos.me") && lower.contains("connected to a vanilla server") {
        return KickDiagnosis {
            found: true,
            kind: "aternos_redirect_hint".into(),
            title: "Aternos отклонил вход на уровне прокси".into(),
            summary: "Minecraft не записывает текст экрана Aternos в latest.log — обычно там указан временный адрес вида *.aternos.host:порт.".into(),
            detail: "Вставьте ниже адрес (или весь текст ошибки с экрана игры) — Helios сам вытащит *.aternos.host:порт и зайдёт через него. Постоянное решение: DNS 1.1.1.1 или 8.8.8.8.".into(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids,
            suggested_address: None,
            excerpt,
        };
    }

    KickDiagnosis {
        found: false,
        kind: "none".into(),
        title: "Ошибок входа в свежем логе не найдено".into(),
        summary: "Попробуйте зайти на сервер ещё раз, и если вас отключит — нажмите проверку снова.".into(),
        detail: String::new(),
        missing_slugs: vec![],
        version_fixes: vec![],
        server_mod_ids,
        suggested_address: None,
        excerpt,
    }
}

fn re_mc_version() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(\d+\.\d+(?:\.\d+)?)\b").expect("valid mc version regex"))
}

fn read_manifest_impl_version(zip: &mut ZipArchive<std::fs::File>) -> Option<String> {
    let entry = zip.by_name("META-INF/MANIFEST.MF").ok()?;
    let mut raw = String::new();
    entry.take(64 * 1024).read_to_string(&mut raw).ok()?;
    // Handle RFC-style folded continuation lines starting with a single space.
    let mut unfolded = String::with_capacity(raw.len());
    for line in raw.lines() {
        let trimmed_cr = line.trim_end_matches('\r');
        if let Some(cont) = trimmed_cr.strip_prefix(' ') {
            unfolded.push_str(cont);
        } else {
            if !unfolded.is_empty() {
                unfolded.push('\n');
            }
            unfolded.push_str(trimmed_cr);
        }
    }
    for line in unfolded.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Implementation-Version") {
                let ver = v.trim();
                if !ver.is_empty() && !ver.starts_with("${") {
                    return Some(ver.to_string());
                }
            }
        }
    }
    None
}

fn read_jar_mod_ids_and_versions(jar_path: &Path) -> Vec<(String, String)> {
    let Ok(file) = std::fs::File::open(jar_path) else {
        return Vec::new();
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    if let Ok(entry) = zip.by_name("fabric.mod.json") {
        let mut raw = String::new();
        if entry.take(64 * 1024).read_to_string(&mut raw).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let id = val.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                let ver = val.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if !id.is_empty() && !is_loader_namespace(&id) && id != "fabricloader" && id != "java" {
                    out.push((id, ver));
                    return out;
                }
            }
        }
    }
    if let Ok(entry) = zip.by_name("quilt.mod.json") {
        let mut raw = String::new();
        if entry.take(64 * 1024).read_to_string(&mut raw).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let id = val.pointer("/quilt_loader/id").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                let ver = val.pointer("/quilt_loader/version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if !id.is_empty() && !is_loader_namespace(&id) && id != "quilt_loader" && id != "java" {
                    out.push((id, ver));
                    return out;
                }
            }
        }
    }
    for toml_path in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        let raw_opt = zip.by_name(toml_path).ok().and_then(|entry| {
            let mut raw = String::new();
            entry.take(64 * 1024).read_to_string(&mut raw).ok().map(|_| raw)
        });
        let Some(raw) = raw_opt else {
            continue;
        };
        let manifest_ver = if raw.contains("${file.jarVersion}") {
            read_manifest_impl_version(&mut zip)
        } else {
            None
        };
        let mut cur_id: Option<String> = None;
        let mut cur_ver: Option<String> = None;
        let mut in_mods_block = false;
        let flush = |out: &mut Vec<(String, String)>, id_o: &mut Option<String>, ver_o: &mut Option<String>| {
            if let Some(id) = id_o.take() {
                let mut v = ver_o.take().unwrap_or_default();
                if v == "${file.jarVersion}" {
                    v = manifest_ver.clone().unwrap_or_default();
                } else if v.starts_with("${") {
                    v.clear();
                }
                if !id.is_empty() && !is_loader_namespace(&id) && id != "java" {
                    out.push((id, v));
                }
            } else {
                ver_o.take();
            }
        };
        for line in raw.lines() {
            let t = line.split('#').next().unwrap_or("").trim();
            if t.starts_with("[[mods]]") {
                flush(&mut out, &mut cur_id, &mut cur_ver);
                in_mods_block = true;
                continue;
            }
            if t.starts_with('[') {
                flush(&mut out, &mut cur_id, &mut cur_ver);
                in_mods_block = false;
                continue;
            }
            if !in_mods_block {
                continue;
            }
            if let Some(rest) = t.strip_prefix("modId") {
                if let Some(rhs) = rest.trim_start().strip_prefix('=') {
                    let val = rhs.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_ascii_lowercase();
                    if !val.is_empty() {
                        cur_id = Some(val);
                    }
                }
            } else if let Some(rest) = t.strip_prefix("version") {
                if let Some(rhs) = rest.trim_start().strip_prefix('=') {
                    let val = rhs.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string();
                    cur_ver = Some(val);
                }
            }
        }
        flush(&mut out, &mut cur_id, &mut cur_ver);
        if !out.is_empty() {
            return out;
        }
    }
    if let Ok(entry) = zip.by_name("mcmod.info") {
        let mut raw = String::new();
        if entry.take(64 * 1024).read_to_string(&mut raw).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let arr_opt = val
                    .as_array()
                    .or_else(|| val.get("modList").and_then(|v| v.as_array()));
                if let Some(arr) = arr_opt {
                    for item in arr.iter().take(16) {
                        let id = item.get("modid").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                        let ver = item.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        if !id.is_empty() && !is_loader_namespace(&id) {
                            out.push((id, ver));
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn read_client_mod_map(paths: &Paths, instance_id: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mods_dir = paths.instance_dir(instance_id).join("mods");
    let Ok(entries) = std::fs::read_dir(&mods_dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file()
            || !p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("jar"))
                .unwrap_or(false)
        {
            continue;
        }
        for (id, ver) in read_jar_mod_ids_and_versions(&p) {
            let norm = normalize_mod_slug(&id);
            map.entry(id).or_insert_with(|| ver.clone());
            if !norm.is_empty() {
                map.entry(norm).or_insert(ver);
            }
        }
    }
    map
}

pub fn normalize_version_core(raw: &str, mc_version: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    if let Some(rest) = s.strip_prefix('v') {
        if rest.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            s = rest.to_string();
        }
    }
    let mc = mc_version.trim().to_ascii_lowercase();
    for pat in [
        format!("+mc{mc}"),
        format!("-mc{mc}"),
        format!("+{mc}"),
        format!("-{mc}"),
    ] {
        if !mc.is_empty() && pat.len() > 2 {
            s = s.replace(&pat, "");
        }
    }
    if !mc.is_empty() {
        if let Some(rest) = s.strip_prefix(&format!("{mc}-")) {
            s = rest.to_string();
        }
    }
    for loader_tok in ["neoforge", "forge", "fabric", "quilt"] {
        if let Some(rest) = s.strip_prefix(&format!("{loader_tok}-")) {
            s = rest.to_string();
        }
        if let Some(rest) = s.strip_suffix(&format!("-{loader_tok}")) {
            s = rest.to_string();
        }
        if let Some(rest) = s.strip_suffix(&format!("+{loader_tok}")) {
            s = rest.to_string();
        }
    }
    s.trim_matches(|c| matches!(c, '-' | '+' | '_' | ' ')).to_string()
}

pub fn versions_compatible(client_ver: &str, server_ver: &str, mc_version: &str) -> bool {
    let sv = server_ver.trim();
    if sv.is_empty()
        || sv == "*"
        || sv.eq_ignore_ascii_case("any")
        || sv.eq_ignore_ascii_case("none")
        || sv.eq_ignore_ascii_case("IGNORESERVERONLY")
        || sv.contains("IGNORE_SERVER_ONLY")
    {
        return true;
    }
    let cv = client_ver.trim();
    if cv.is_empty() || cv.starts_with("${") {
        // Unknown client version inside jar: avoid false alarm unless server explicitly rejects later.
        return true;
    }
    if cv.eq_ignore_ascii_case(sv) {
        return true;
    }
    let c_core = normalize_version_core(cv, mc_version);
    let s_core = normalize_version_core(sv, mc_version);
    !c_core.is_empty() && c_core == s_core
}

pub fn build_preflight_from_ping_meta(
    ping: &crate::core::servers::ServerPingResult,
    instance: &Instance,
    client_mods: &HashMap<String, String>,
) -> PreflightReport {
    let meta = ping.mod_meta.as_ref().expect("mod_meta required");
    let server_mc = re_mc_version()
        .captures(&ping.version_name)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .or_else(|| {
            meta.mods
                .iter()
                .find(|m| m.mod_id == "minecraft" && !m.version.is_empty())
                .map(|m| m.version.clone())
        });

    let mut missing_mods = Vec::new();
    let mut version_mismatches = Vec::new();
    let mut checked_count = 0usize;
    let mut ignored_count = 0usize;

    for m in &meta.mods {
        if is_loader_namespace(&m.mod_id) {
            continue;
        }
        if m.ignore_server_only || is_optional_or_perf_server_mod(&m.mod_id) {
            ignored_count += 1;
            continue;
        }
        checked_count += 1;
        let slug = normalize_mod_slug(&m.mod_id);
        let client_ver_opt = client_mods
            .get(&m.mod_id)
            .or_else(|| client_mods.get(&slug));
        let target_ver_opt = if m.version.trim().is_empty() {
            None
        } else {
            Some(m.version.trim().to_string())
        };
        match client_ver_opt {
            None => {
                missing_mods.push(PreflightModIssue {
                    mod_id: m.mod_id.clone(),
                    slug: slug.clone(),
                    title: slug,
                    client_version: None,
                    target_version: target_ver_opt,
                    required: m.has_required_channel,
                    reason: if m.has_required_channel {
                        "Обязательный мод сервера — отсутствует на ПК".into()
                    } else {
                        "Мод установлен на сервере — отсутствует на ПК".into()
                    },
                });
            }
            Some(cv) => {
                if let Some(ref tv) = target_ver_opt {
                    if !versions_compatible(cv, tv, &instance.version_id) {
                        version_mismatches.push(PreflightModIssue {
                            mod_id: m.mod_id.clone(),
                            slug: slug.clone(),
                            title: slug,
                            client_version: Some(cv.clone()),
                            target_version: Some(tv.clone()),
                            required: m.has_required_channel,
                            reason: format!("У вас {cv}, на сервере {tv}"),
                        });
                    }
                }
            }
        }
    }

    missing_mods.sort_by(|a, b| b.required.cmp(&a.required).then_with(|| a.slug.cmp(&b.slug)));
    version_mismatches.sort_by(|a, b| b.required.cmp(&a.required).then_with(|| a.slug.cmp(&b.slug)));

    let mc_bad = server_mc
        .as_deref()
        .map(|sm| !sm.eq_ignore_ascii_case(&instance.version_id))
        .unwrap_or(false);
    let loader_bad = !instance.loader.eq_ignore_ascii_case(&meta.loader);

    let total_issues = missing_mods.len() + version_mismatches.len();
    let (status, headline, detail) = if mc_bad {
        let sm = server_mc.clone().unwrap_or_default();
        (
            "mc_mismatch".to_string(),
            format!("Другая версия Minecraft: сервер {sm}"),
            format!(
                "В выбранной сборке стоит {} {}, а сервер работает на {} {}. Выберите или создайте подходящую сборку.",
                instance.loader, instance.version_id, meta.loader, sm
            ),
        )
    } else if loader_bad {
        (
            "mc_mismatch".to_string(),
            format!("Другой загрузчик: сервер {}", meta.loader),
            format!(
                "Сборка на «{}», а сервер на «{}». Переключите сборку в настройках сервера.",
                instance.loader, meta.loader
            ),
        )
    } else if total_issues > 0 {
        let trunc_note = if meta.truncated {
            " Список сервера в пинге частично усечён (много модов)."
        } else {
            ""
        };
        (
            "issues".to_string(),
            format!("Нужно поправить перед входом ({total_issues})"),
            format!(
                "Helios заранее сравнил ваши моды с сервером ({checked_count} проверено, {ignored_count} серверных/оптимизационных пропущено). Нажмите «Исправить автоматически» — все нужные версии поставятся разом.{trunc_note}"
            ),
        )
    } else {
        (
            "ready".to_string(),
            "Готово к запуску".to_string(),
            format!(
                "Minecraft {} и все моды сервера ({checked_count}) совпадают. Пропущено серверных/необязательных: {ignored_count}.",
                instance.version_id
            ),
        )
    };

    PreflightReport {
        status,
        headline,
        detail,
        source: "forge_ping".into(),
        server_online: ping.online,
        latency_ms: ping.latency_ms,
        server_mc_version: server_mc,
        server_loader: Some(meta.loader.clone()),
        client_mc_version: instance.version_id.clone(),
        client_loader: instance.loader.clone(),
        checked_count,
        ignored_count,
        truncated: meta.truncated,
        missing_mods,
        version_mismatches,
    }
}

pub async fn run_preflight_check(
    paths: &Paths,
    srv: &crate::core::models::FavoriteServer,
    instance: &Instance,
) -> PreflightReport {
    let ping = crate::core::servers::ping_server(srv.address.clone()).await;
    let client_mods = read_client_mod_map(paths, &instance.id);

    if ping.online && ping.mod_meta.is_some() {
        return build_preflight_from_ping_meta(&ping, instance, &client_mods);
    }

    // Fallback 1: direct remote mods/ listing (exaroton, Pterodactyl, SFTP, folder, local) — works even if server is offline!
    let kind = srv.kind.as_str();
    let manifest_opt = if matches!(kind, "exaroton" | "pterodactyl" | "sftp" | "folder" | "local") {
        match crate::core::remote_hosts::remote_list_mods(paths, srv).await {
            Ok(files) if !files.is_empty() => Some((
                manifest_from_filenames(&srv.name, files, kind),
                "remote_mods",
            )),
            _ => load_cached_manifest(paths, &srv.id).map(|m| (m, "manifest")),
        }
    } else {
        load_cached_manifest(paths, &srv.id).map(|m| (m, "manifest"))
    };

    if let Some((manifest, src)) = manifest_opt {
        let client_manifest = build_instance_manifest(paths, instance, &instance.name, false, false).await;
        let diff = compute_sync_diff(&client_manifest.mods, &manifest.mods);
        let mut missing_mods = Vec::new();
        let mut version_mismatches = Vec::new();
        for m in diff.missing_on_client {
            let slug = if !m.slug.is_empty() { m.slug } else { clean_filename_stem(&m.filename) };
            let key = normalize_mod_slug(&slug);
            if is_optional_or_perf_server_mod(&key) {
                continue;
            }
            missing_mods.push(PreflightModIssue {
                mod_id: key.clone(),
                slug: key,
                title: if !m.title.is_empty() { m.title } else { m.filename },
                client_version: None,
                target_version: if m.version.is_empty() { None } else { Some(m.version) },
                required: true,
                reason: "Есть на сервере, отсутствует на ПК".into(),
            });
        }
        for mm in diff.version_mismatches {
            let key = normalize_mod_slug(&mm.key);
            if is_optional_or_perf_server_mod(&key) {
                continue;
            }
            let reason = format!("ПК: {} → Сервер: {}", mm.client.version, mm.server.version);
            version_mismatches.push(PreflightModIssue {
                mod_id: key.clone(),
                slug: if !mm.server.slug.is_empty() { mm.server.slug } else { key },
                title: mm.title,
                client_version: if mm.client.version.is_empty() { None } else { Some(mm.client.version) },
                target_version: if mm.server.version.is_empty() { None } else { Some(mm.server.version) },
                required: true,
                reason,
            });
        }
        let total = missing_mods.len() + version_mismatches.len();
        let mc_bad = !manifest.mc_version.is_empty()
            && !manifest.mc_version.eq_ignore_ascii_case(&instance.version_id);
        let (status, headline, detail) = if mc_bad {
            (
                "mc_mismatch".to_string(),
                format!("Другая версия Minecraft: {}", manifest.mc_version),
                format!("Манифест сервера собран под {}, а у вас {}.", manifest.mc_version, instance.version_id),
            )
        } else if total > 0 {
            (
                "issues".to_string(),
                format!("Нужно поправить перед входом ({total})"),
                "Сверка выполнена по списку модов сервера. Нажмите «Исправить автоматически».".to_string(),
            )
        } else {
            (
                "ready".to_string(),
                "Готово к запуску".to_string(),
                format!("Сверка по {} прошла успешно: {} совпало.", src, diff.matched_count),
            )
        };
        return PreflightReport {
            status,
            headline,
            detail,
            source: src.into(),
            server_online: ping.online,
            latency_ms: ping.latency_ms,
            server_mc_version: if manifest.mc_version.is_empty() { None } else { Some(manifest.mc_version) },
            server_loader: if manifest.loader.is_empty() { None } else { Some(manifest.loader) },
            client_mc_version: instance.version_id.clone(),
            client_loader: instance.loader.clone(),
            checked_count: manifest.mods.len(),
            ignored_count: diff.client_only_skipped.len(),
            truncated: false,
            missing_mods,
            version_mismatches,
        };
    }

    if !ping.online {
        return PreflightReport {
            status: "offline".into(),
            headline: "Сервер выключен".into(),
            detail: "Включите сервер, чтобы Helios заранее проверил все моды и версии до запуска игры — или импортируйте .mrpack/JSON во вкладке «Моды и сверка».".into(),
            source: "none".into(),
            server_online: false,
            latency_ms: None,
            server_mc_version: None,
            server_loader: None,
            client_mc_version: instance.version_id.clone(),
            client_loader: instance.loader.clone(),
            checked_count: 0,
            ignored_count: 0,
            truncated: false,
            missing_mods: vec![],
            version_mismatches: vec![],
        };
    }

    let server_mc = re_mc_version()
        .captures(&ping.version_name)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());
    if let Some(ref sm) = server_mc {
        if !sm.eq_ignore_ascii_case(&instance.version_id) {
            return PreflightReport {
                status: "mc_mismatch".into(),
                headline: format!("Другая версия Minecraft: сервер {sm}"),
                detail: format!("В сборке стоит {}, а сервер работает на {sm}.", instance.version_id),
                source: "none".into(),
                server_online: true,
                latency_ms: ping.latency_ms,
                server_mc_version: Some(sm.clone()),
                server_loader: None,
                client_mc_version: instance.version_id.clone(),
                client_loader: instance.loader.clone(),
                checked_count: 0,
                ignored_count: 0,
                truncated: false,
                missing_mods: vec![],
                version_mismatches: vec![],
            };
        }
    }

    PreflightReport {
        status: "unsupported".into(),
        headline: "Сервер онлайн (список модов скрыт)".into(),
        detail: "Этот сервер не отдаёт список модов в пинге (обычно это Fabric, Paper или Vanilla). Для проверки до запуска импортируйте .mrpack/JSON во вкладке «Моды и сверка».".into(),
        source: "none".into(),
        server_online: true,
        latency_ms: ping.latency_ms,
        server_mc_version: server_mc,
        server_loader: None,
        client_mc_version: instance.version_id.clone(),
        client_loader: instance.loader.clone(),
        checked_count: 0,
        ignored_count: 0,
        truncated: false,
        missing_mods: vec![],
        version_mismatches: vec![],
    }
}

pub fn analyze_kick_log(paths: &Paths, instance_id: &str, loader: &str) -> KickDiagnosis {
    match read_connection_logs(paths, instance_id) {
        Some((latest_slice, debug_slice)) => {
            let combined = if debug_slice.is_empty() {
                latest_slice
            } else {
                format!("{latest_slice}\n{debug_slice}")
            };
            let mut diag = parse_server_kick_focused(&combined, loader);
            // Forge 1.20.1 servers close the socket silently (Connection reset) after registry injection
            // when the client is missing a required server mod (e.g. carryon). Diff debug.log's server list.
            if diag.kind == "none"
                && !diag.server_mod_ids.is_empty()
                && debug_slice.to_ascii_lowercase().contains("registry load complete, continuing handshake")
            {
                let client_ids = read_client_mod_ids(paths, instance_id);
                let missing = diff_missing_server_mods(&diag.server_mod_ids, &client_ids);
                if !missing.is_empty() {
                    diag.found = true;
                    diag.kind = "mod_mismatch".into();
                    diag.title = "Соединение оборвалось после реестров".into();
                    diag.summary = format!(
                        "Сервер сбросил вход (Connection reset) — у вас нет этих модов сервера: {}.",
                        missing.join(", ")
                    );
                    diag.detail = "Обычно так Forge закрывает вход, когда не хватает обязательного мода на ПК (причина точно видна в серверном логе aternos.org/log). Можете поставить недостающие моды ниже.".into();
                    diag.missing_slugs = missing;
                }
            }
            diag
        }
        None => KickDiagnosis {
            found: false,
            kind: "none".into(),
            title: "Логов запуска пока нет".into(),
            summary: "Сначала запустите игру и попробуйте подключиться к серверу.".into(),
            detail: String::new(),
            missing_slugs: vec![],
            version_fixes: vec![],
            server_mod_ids: vec![],
            suggested_address: None,
            excerpt: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_client_only_mods_and_skips_them_in_sync_diff() {
        let (co, _) = check_client_only("sodium", "sodium", "sodium-fabric-0.5.8.jar", None);
        assert!(co);
        let (co_env, _) = check_client_only("customhud", "customhud", "customhud.jar", Some("client"));
        assert!(co_env);
        let (co_srv, _) = check_client_only("create", "create", "create-1.20.1-0.5.1.jar", Some("*"));
        assert!(!co_srv);

        let client = vec![
            ServerModEntry { filename: "sodium-0.5.8.jar".into(), slug: "sodium".into(), title: "Sodium".into(), client_only: true, ..Default::default() },
            ServerModEntry { filename: "create-0.5.1.jar".into(), slug: "create".into(), title: "Create".into(), version: "0.5.1".into(), ..Default::default() },
            ServerModEntry { filename: "curios-5.2.0.jar".into(), slug: "curios".into(), title: "Curios".into(), version: "5.2.0".into(), ..Default::default() },
        ];
        let server = vec![
            ServerModEntry { filename: "create-0.5.2.jar".into(), slug: "create".into(), title: "Create".into(), version: "0.5.2".into(), ..Default::default() },
            ServerModEntry { filename: "geckolib-4.4.jar".into(), slug: "geckolib".into(), title: "GeckoLib".into(), version: "4.4".into(), ..Default::default() },
        ];
        let diff = compute_sync_diff(&client, &server);
        assert_eq!(diff.client_only_skipped.len(), 1);
        assert_eq!(diff.missing_on_server.len(), 1);
        assert_eq!(diff.missing_on_server[0].slug, "curios");
        assert_eq!(diff.missing_on_client.len(), 1);
        assert_eq!(diff.missing_on_client[0].slug, "geckolib");
        assert_eq!(diff.version_mismatches.len(), 1);
        assert_eq!(diff.version_mismatches[0].client.version, "0.5.1");
        assert_eq!(diff.version_mismatches[0].server.version, "0.5.2");
    }

    #[test]
    fn parses_kick_logs_cleanly() {
        let d1 = parse_server_kick_text("Disconnected: Failed to verify username!", "fabric");
        assert_eq!(d1.kind, "auth");
        let d2 = parse_server_kick_text("Connection closed - mismatched mod channel list. Missing mod 'geckolib'", "forge");
        assert_eq!(d2.kind, "mod_mismatch");
        assert!(d2.missing_slugs.contains(&"geckolib".to_string()));
        let d3 = parse_server_kick_text("You are not white-listed on this server!", "vanilla");
        assert_eq!(d3.kind, "whitelist");

        let d4 = parse_server_kick_text(
            "[Render thread/WARN] [SoundEngine/]: Missing sound for event: minecraft:item.goat_horn.play\n\tminecraft:menu: corpse:corpse_inventory\n\tminecraft:menu: sophisticatedbackpacks:backpack\n\tminecraft:menu: waystones:waystone_selection\n\tminecraft:fluid: sophisticatedcore:xp_still\n[Netty Client IO #3/ERROR] [net.minecraftforge.network.HandshakeHandler/FMLHANDSHAKE]: Failed to load registry, closing connection.",
            "forge",
        );
        assert_eq!(d4.kind, "mod_mismatch");
        assert!(d4.missing_slugs.contains(&"corpse".to_string()));
        assert!(d4.missing_slugs.contains(&"sophisticated-backpacks".to_string()));
        assert!(d4.missing_slugs.contains(&"waystones".to_string()));
        assert!(d4.missing_slugs.contains(&"sophisticated-core".to_string()));
        assert!(!d4.missing_slugs.contains(&"sound".to_string()));

        let d5 = parse_server_kick_text(
            "Unfortunately, you have to use a different address to connect.\nTry to connect using this address:\nspookfish.aternos.host:27552\naternos.org/connect",
            "forge",
        );
        assert_eq!(d5.kind, "dyn_ip");
        assert_eq!(d5.suggested_address.as_deref(), Some("spookfish.aternos.host:27552"));

        let d6 = parse_server_kick_text(
            "[Render thread/INFO] Connecting to NegativePidernos.aternos.me, 27552\n[Netty Client IO #1/INFO] Connected to a vanilla server. Catching up missing behaviour.",
            "forge",
        );
        assert_eq!(d6.kind, "aternos_redirect_hint");

        let d7 = parse_server_kick_text("You are already connected to this proxy!", "fabric");
        assert_eq!(d7.kind, "already_connected");

        let real_forge_dbg = r#"
[26дек.2026 16:56:08.127] [Render thread/INFO] [net.minecraft.client.gui.screens.ConnectScreen/]: Connecting to kinkajou.aternos.host, 27552
[26дек.2026 16:56:08.223] [Netty Client IO #1/DEBUG] [net.minecraftforge.network.HandshakeHandler/FMLHANDSHAKE]: Starting new vanilla impl connection.
[26дек.2026 16:56:08.395] [Netty Client IO #1/DEBUG] [net.minecraftforge.network.HandshakeHandler/FMLHANDSHAKE]: Logging into server with mod list [minecraft, canary, sophisticatedbackpacks, sophisticatedcore, waystones, corpse]
[26дек.2026 16:56:08.396] [Netty Client IO #1/DEBUG] [net.minecraftforge.network.NetworkRegistry/NETREGISTRY]: Channel 'architectury:network' : Version test of 'ABSENT ?' from server : ACCEPTED
[26дек.2026 16:56:08.396] [Netty Client IO #1/DEBUG] [net.minecraftforge.network.NetworkRegistry/NETREGISTRY]: Channel 'sophisticatedbackpacks:channel' : Version test of '3.26.22.2264' from server : REJECTED
[26дек.2026 16:56:08.396] [Netty Client IO #1/DEBUG] [net.minecraftforge.network.NetworkRegistry/NETREGISTRY]: Channel 'sophisticatedcore:channel' : Version test of '1.5.42.2509' from server : REJECTED
[26дек.2026 16:56:08.397] [Netty Client IO #1/ERROR] [net.minecraftforge.network.NetworkRegistry/NETREGISTRY]: Channels [sophisticatedbackpacks:channel,sophisticatedcore:channel] rejected their server side version number
[26дек.2026 16:56:08.397] [Netty Client IO #1/ERROR] [net.minecraftforge.network.HandshakeHandler/FMLHANDSHAKE]: Terminating connection with server, mismatched mod list
"#;
        let d8 = parse_server_kick_text(real_forge_dbg, "forge");
        assert_eq!(d8.kind, "mod_version_mismatch");
        assert_eq!(d8.suggested_address, None);
        assert_eq!(d8.version_fixes.len(), 2);
        assert_eq!(d8.version_fixes[0].slug, "sophisticated-backpacks");
        assert_eq!(d8.version_fixes[0].target_version.as_deref(), Some("3.26.22.2264"));
        assert_eq!(d8.version_fixes[1].slug, "sophisticated-core");
        assert_eq!(d8.version_fixes[1].target_version.as_deref(), Some("1.5.42.2509"));
        assert!(d8.server_mod_ids.contains(&"canary".to_string()));
        assert!(!d8.server_mod_ids.contains(&"minecraft".to_string()));

        let srv_reject = "[26Dec2026 17:49:24.132] [Netty Epoll Server IO #1/ERROR] [net.minecraftforge.network.NetworkRegistry/NETREGISTRY]: Channels [carryon:carryonpackets] rejected their client side version number\nTerminating connection with client, mismatched mod list";
        let d9 = parse_server_kick_text(srv_reject, "forge");
        assert_eq!(d9.kind, "mod_mismatch");
        assert_eq!(d9.missing_slugs, vec!["carry-on".to_string()]);

        let srv_mods: Vec<String> = ["minecraft", "canary", "spark", "modernfix", "ferritecore", "kuma_api", "carryon", "waystones", "trashslot"]
            .into_iter()
            .map(String::from)
            .collect();
        let client_ids: HashSet<String> = ["waystones", "balm", "corpse"].into_iter().map(String::from).collect();
        let diffed = diff_missing_server_mods(&srv_mods, &client_ids);
        assert_eq!(diffed, vec!["carry-on".to_string(), "trashslot".to_string()]);
    }

    #[test]
    fn clean_filename_stem_strips_loader_and_version() {
        assert_eq!(clean_filename_stem("entityculling-forge-1.12.3-mc1.20.1.jar"), "entityculling");
        assert_eq!(clean_filename_stem("fabric-api-0.92.0+1.20.1.jar"), "fabric-api");
        assert_eq!(clean_filename_stem("embeddium-0.3.31+mc1.20.1.jar"), "embeddium");
    }

    #[test]
    fn preflight_detects_missing_and_mismatched_forge_mods_accurately() {
        use crate::core::servers::{PingModInfo, ServerModMeta, ServerPingResult};

        let ping = ServerPingResult {
            address: "negativepidernos.aternos.me:27552".into(),
            online: true,
            latency_ms: Some(80),
            players_online: 0,
            players_max: 20,
            version_name: "1.20.1".into(),
            motd: "SMP".into(),
            favicon: None,
            error: None,
            mod_meta: Some(ServerModMeta {
                loader: "forge".into(),
                fml_network_version: Some(3),
                truncated: false,
                mods: vec![
                    PingModInfo { mod_id: "minecraft".into(), version: "1.20.1".into(), ignore_server_only: false, has_required_channel: true },
                    PingModInfo { mod_id: "canary".into(), version: "0.3.3".into(), ignore_server_only: false, has_required_channel: false },
                    PingModInfo { mod_id: "jade".into(), version: String::new(), ignore_server_only: true, has_required_channel: false },
                    PingModInfo { mod_id: "carryon".into(), version: "2.1.2.7".into(), ignore_server_only: false, has_required_channel: true },
                    PingModInfo { mod_id: "sophisticatedbackpacks".into(), version: "3.26.22.2264".into(), ignore_server_only: false, has_required_channel: true },
                    PingModInfo { mod_id: "corpse".into(), version: "1.20.1-1.0.23".into(), ignore_server_only: false, has_required_channel: false },
                ],
            }),
        };
        let inst = Instance {
            id: "test".into(),
            name: "test".into(),
            avatar: "default".into(),
            version_id: "1.20.1".into(),
            loader: "forge".into(),
            loader_version: Some("47.4.32".into()),
            resolved_version_id: None,
            memory_mb: 4096,
            created_at: String::new(),
            last_played: None,
            playtime_secs: 0,
            launch_count: 0,
            optimize_jvm: true,
            custom_jvm_args: vec![],
            resolution: None,
            notes: String::new(),
            skin_id: None,
        };
        let mut client_mods = HashMap::new();
        client_mods.insert("sophisticatedbackpacks".into(), "3.26.27.2293".into());
        client_mods.insert("corpse".into(), "1.0.23".into());

        let report = build_preflight_from_ping_meta(&ping, &inst, &client_mods);
        assert_eq!(report.status, "issues");
        assert_eq!(report.missing_mods.len(), 1);
        assert_eq!(report.missing_mods[0].slug, "carry-on");
        assert_eq!(report.missing_mods[0].target_version.as_deref(), Some("2.1.2.7"));
        assert_eq!(report.version_mismatches.len(), 1);
        assert_eq!(report.version_mismatches[0].slug, "sophisticated-backpacks");
        assert_eq!(report.version_mismatches[0].client_version.as_deref(), Some("3.26.27.2293"));
        assert_eq!(report.version_mismatches[0].target_version.as_deref(), Some("3.26.22.2264"));
        assert_eq!(report.ignored_count, 2);
        assert!(versions_compatible("1.0.23", "1.20.1-1.0.23", "1.20.1"));
        assert!(!versions_compatible("2.1.6", "2.1.2.7", "1.20.1"));
    }
}
