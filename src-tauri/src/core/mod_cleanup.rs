use crate::core::crash::normalize_mod_slug;
use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, read_response_bytes_limited};
use crate::core::models::{FavoriteServer, Instance};
use crate::core::modrinth::{read_installed_mods, read_tracked_mods, save_installed_mods, InstalledMod, MODRINTH_API};
use crate::core::paths::{atomic_write_bytes, sanitize_filename, Paths};
use crate::core::server_sync::{check_client_only, clean_filename_stem, load_cached_manifest, match_key, ServerModEntry};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest as _, Sha1};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};
use zip::ZipArchive;

/// Standalone/core mods that must NEVER be flagged as unused orphan libraries.
const PROTECTED_NON_ORPHAN: &[&str] = &[
    "fabric-api",
    "fabric",
    "qsl",
    "qfapi",
    "quilted-fabric-api",
    "sodium",
    "embeddium",
    "rubidium",
    "iris",
    "oculus",
    "lithium",
    "ferritecore",
    "ferrite-core",
    "entityculling",
    "entity-culling",
    "immediatelyfast",
    "modernfix",
    "forgified-fabric-api",
    "starlight",
    "noisium",
    "c2me",
    "c2me-fabric",
    "scalablelux",
    "krypton",
    "debugify",
    "indium",
    "modmenu",
    "reeses-sodium-options",
    "sodium-extra",
    "xaeros-minimap",
    "xaeros-world-map",
    "journeymap",
    "jei",
    "rei",
    "roughly-enough-items",
    "emi",
    "jade",
    "wthit",
    "appleskin",
    "e4mc",
    "world-host",
    "lan-server-properties",
    "connector",
    "sinytra-connector",
];

/// Well-known pure library/API mod slugs (works even offline without Modrinth).
const KNOWN_LIBRARY_SLUGS: &[&str] = &[
    "mru",
    "yacl",
    "yet-another-config-lib",
    "yet_another_config_lib_v3",
    "cloth-config",
    "architectury",
    "architectury-api",
    "balm",
    "geckolib",
    "curios",
    "trinkets",
    "kotlin-for-forge",
    "kotlinforforge",
    "fabric-language-kotlin",
    "creativecore",
    "moonlight",
    "blueprint",
    "placebo",
    "collective",
    "konkrete",
    "melody",
    "iceberg",
    "framework",
    "unionlib",
    "botarium",
    "polylib",
    "glitchcore",
    "searchables",
    "puzzle",
    "cicada",
    "owo",
    "owo-lib",
    "owolib",
    "cardinal-components-api",
    "playeranimator",
    "player-animation-lib",
    "midnightlib",
    "fzzy-config",
    "resourceful-lib",
    "resourcefullib",
    "resourceful-config",
    "smartbrainlib",
    "azurelib",
    "terrablender",
    "cupboard",
    "puzzleslib",
    "puzzles-lib",
    "supermartijn642corelib",
    "supermartijn642configlib",
    "libipn",
    "malilib",
    "citadel",
    "lionfishapi",
    "caelus",
    "spectrelib",
    "kuma-api",
    "cristellib",
    "fusion-connected-textures",
    "coroutil",
    "prism-lib",
    "octolib",
    "bookshelf",
    "corgilib",
    "patchouli",
    "biolith",
    "forgeconfigapiport",
    "forge-config-api-port",
    "txnilib",
    "athena",
    "chipped-lib",
    "mixinextras",
    "entity-texture-features",
    "almanac",
    "nec",
    "yet-another-config-lib-v3",
    "ftb-library",
    "ftblibrary",
    "obscure-api",
    "apothic-attributes",
    "spell-power",
    "codex",
    "azurelib-armor",
    "accessories",
    "libgui",
    "polymer",
    "sgui",
];

const GAMEPLAY_CATEGORIES: &[&str] = &[
    "adventure",
    "decoration",
    "economy",
    "equipment",
    "food",
    "game-mechanics",
    "magic",
    "minigame",
    "mobs",
    "social",
    "storage",
    "technology",
    "transportation",
    "worldgen",
];

const IGNORED_DEP_IDS: &[&str] = &[
    "minecraft",
    "java",
    "forge",
    "neoforge",
    "fabricloader",
    "fabric-loader",
    "quilt_loader",
    "quilt-loader",
    "fabric",
    "fabric-api",
    "qfapi",
    "qsl",
];

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CleanupCandidate {
    pub filename: String,
    pub title: String,
    pub version: String,
    pub kind: String,
    pub severity: String,
    pub reason: String,
    pub file_size: u64,
    pub auto_selected: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DisabledModRecord {
    pub stored_name: String,
    pub original_name: String,
    pub title: String,
    pub kind: String,
    pub reason: String,
    pub disabled_at: String,
    pub file_size: u64,
    #[serde(default)]
    pub tracked: Option<InstalledMod>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModCleanupReport {
    pub total_mods: usize,
    pub total_bytes: u64,
    pub candidates: Vec<CleanupCandidate>,
    pub reclaimable_bytes: u64,
    pub disabled_mods: Vec<DisabledModRecord>,
    pub used_modrinth: bool,
    pub server_manifest_name: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CleanupActionItem {
    pub filename: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CleanupApplyOutcome {
    pub disabled_count: usize,
    pub deleted_parts: usize,
    pub freed_bytes: u64,
    pub disabled_mods: Vec<DisabledModRecord>,
    pub mods: Vec<InstalledMod>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CleanupRestoreOutcome {
    pub disabled_mods: Vec<DisabledModRecord>,
    pub mods: Vec<InstalledMod>,
}

#[derive(Clone, Debug, Default)]
struct LocalModMeta {
    filename: String,
    file_size: u64,
    modified: Option<SystemTime>,
    is_part: bool,
    corrupt_reason: Option<String>,
    sha1: Option<String>,
    mod_id: String,
    slug: String,
    title: String,
    version: String,
    project_id: Option<String>,
    categories: Vec<String>,
    dep_mod_ids: Vec<String>,
    dep_project_ids: Vec<String>,
    has_fabric: bool,
    has_quilt: bool,
    has_forge: bool,
    has_neoforge: bool,
    client_only: bool,
}

fn cleanup_meta_file(instance_dir: &Path) -> PathBuf {
    instance_dir.join(".helios").join("cleanup_meta.json")
}

fn disabled_mods_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join(".helios").join("disabled_mods")
}

fn read_cleanup_meta(instance_dir: &Path) -> Vec<DisabledModRecord> {
    let mut records: Vec<DisabledModRecord> = std::fs::read_to_string(cleanup_meta_file(instance_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let ddir = disabled_mods_dir(instance_dir);
    records.retain(|r| {
        sanitize_filename(&r.stored_name)
            .map(|n| ddir.join(n).is_file())
            .unwrap_or(false)
    });

    // Also surface any files previously moved to disabled_mods/ by crash autofix without meta
    let known: HashSet<String> = records.iter().map(|r| r.stored_name.to_ascii_lowercase()).collect();
    if let Ok(entries) = std::fs::read_dir(&ddir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.to_ascii_lowercase().ends_with(".jar") || known.contains(&name.to_ascii_lowercase()) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            records.push(DisabledModRecord {
                stored_name: name.clone(),
                original_name: name.clone(),
                title: clean_filename_stem(&name),
                kind: "manual".into(),
                reason: "Отключён ранее".into(),
                disabled_at: String::new(),
                file_size: size,
                tracked: None,
            });
        }
    }
    records.sort_by(|a, b| b.disabled_at.cmp(&a.disabled_at));
    records
}

fn save_cleanup_meta(instance_dir: &Path, records: &[DisabledModRecord]) -> AppResult<()> {
    let bytes = serde_json::to_vec_pretty(records)?;
    atomic_write_bytes(&cleanup_meta_file(instance_dir), &bytes)
}

fn sha1_of_file(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex::encode(hasher.finalize()))
}

fn re_toml_mod_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?m)^\s*modId\s*=\s*["']([^"']+)["']"#).expect("toml modId regex"))
}

fn re_toml_display_name() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?m)^\s*displayName\s*=\s*["']([^"']+)["']"#).expect("toml name regex"))
}

fn re_toml_version() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?m)^\s*version\s*=\s*["']([^"']+)["']"#).expect("toml version regex"))
}

fn re_toml_side() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?m)^\s*side\s*=\s*["']([^"']+)["']"#).expect("toml side regex"))
}

fn parse_toml_meta_and_deps(raw: &str) -> (String, String, String, Vec<String>, Option<String>) {
    let mut mod_id = String::new();
    let mut title = String::new();
    let mut version = String::new();
    let mut deps = Vec::new();
    let mut side = None;

    // Split before first [[dependencies section for main mod metadata
    let split_idx = raw.find("[[dependencies").unwrap_or(raw.len());
    let head = &raw[..split_idx];
    let tail = &raw[split_idx..];

    if let Some(m) = re_toml_mod_id().captures(head).and_then(|c| c.get(1)) {
        mod_id = m.as_str().trim().to_string();
    }
    if let Some(m) = re_toml_display_name().captures(head).and_then(|c| c.get(1)) {
        title = m.as_str().trim().to_string();
    }
    if let Some(m) = re_toml_version().captures(head).and_then(|c| c.get(1)) {
        let v = m.as_str().trim();
        if !v.contains("${file.jarVersion}") {
            version = v.to_string();
        }
    }
    if let Some(m) = re_toml_side().captures(head).and_then(|c| c.get(1)) {
        side = Some(m.as_str().trim().to_ascii_lowercase());
    }
    for cap in re_toml_mod_id().captures_iter(tail) {
        if let Some(m) = cap.get(1) {
            let dep = normalize_mod_slug(m.as_str());
            if !dep.is_empty() && !IGNORED_DEP_IDS.contains(&dep.as_str()) && !deps.contains(&dep) {
                deps.push(dep);
            }
        }
    }
    (mod_id, title, version, deps, side)
}

fn inspect_for_cleanup(path: &Path) -> Option<LocalModMeta> {
    if !path.is_file() {
        return None;
    }
    let filename = path.file_name()?.to_string_lossy().to_string();
    let lower = filename.to_ascii_lowercase();
    let meta = path.metadata().ok()?;
    let file_size = meta.len();
    let modified = meta.modified().ok();

    if lower.ends_with(".part") {
        return Some(LocalModMeta {
            filename: filename.clone(),
            file_size,
            modified,
            is_part: true,
            corrupt_reason: Some("Недокачанный временный файл (.part)".into()),
            title: filename,
            ..Default::default()
        });
    }
    if !lower.ends_with(".jar") {
        return None;
    }

    if file_size == 0 {
        return Some(LocalModMeta {
            filename: filename.clone(),
            file_size: 0,
            modified,
            corrupt_reason: Some("Пустой файл размером 0 Б".into()),
            title: clean_filename_stem(&filename),
            ..Default::default()
        });
    }

    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => {
            return Some(LocalModMeta {
                filename: filename.clone(),
                file_size,
                modified,
                corrupt_reason: Some("Не удалось открыть файл мода".into()),
                title: clean_filename_stem(&filename),
                ..Default::default()
            });
        }
    };
    let mut zip = match ZipArchive::new(file) {
        Ok(z) => z,
        Err(_) => {
            return Some(LocalModMeta {
                filename: filename.clone(),
                file_size,
                modified,
                corrupt_reason: Some("Повреждённый архив (.jar не открывается)".into()),
                title: clean_filename_stem(&filename),
                ..Default::default()
            });
        }
    };

    let read_entry = |z: &mut ZipArchive<std::fs::File>, name: &str| -> Option<String> {
        let entry = z.by_name(name).ok()?;
        let mut raw = String::new();
        entry.take(128 * 1024).read_to_string(&mut raw).ok()?;
        Some(raw)
    };

    let mut out = LocalModMeta {
        filename: filename.clone(),
        file_size,
        modified,
        sha1: sha1_of_file(path),
        ..Default::default()
    };

    if let Some(raw) = read_entry(&mut zip, "fabric.mod.json") {
        out.has_fabric = true;
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            out.mod_id = val.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            out.title = val.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            out.version = val.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if val.get("environment").and_then(|v| v.as_str()) == Some("client") {
                out.client_only = true;
            }
            if let Some(deps) = val.get("depends").and_then(|v| v.as_object()) {
                for k in deps.keys() {
                    let norm = normalize_mod_slug(k);
                    if !norm.is_empty() && !IGNORED_DEP_IDS.contains(&norm.as_str()) && !out.dep_mod_ids.contains(&norm) {
                        out.dep_mod_ids.push(norm);
                    }
                }
            }
        }
    }
    if let Some(raw) = read_entry(&mut zip, "quilt.mod.json") {
        out.has_quilt = true;
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            let q = val.get("quilt_loader").unwrap_or(&val);
            if out.mod_id.is_empty() {
                out.mod_id = q.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            }
            if out.version.is_empty() {
                out.version = q.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            }
            if out.title.is_empty() {
                out.title = q
                    .get("metadata")
                    .and_then(|m| m.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
            }
            if val.get("minecraft").and_then(|m| m.get("environment")).and_then(|v| v.as_str()) == Some("client") {
                out.client_only = true;
            }
            if let Some(deps) = q.get("depends").and_then(|v| v.as_array()) {
                for d in deps {
                    let dep_id = d.as_str().or_else(|| d.get("id").and_then(|v| v.as_str())).unwrap_or("");
                    let norm = normalize_mod_slug(dep_id);
                    if !norm.is_empty() && !IGNORED_DEP_IDS.contains(&norm.as_str()) && !out.dep_mod_ids.contains(&norm) {
                        out.dep_mod_ids.push(norm);
                    }
                }
            }
        }
    }
    if let Some(raw) = read_entry(&mut zip, "META-INF/neoforge.mods.toml") {
        out.has_neoforge = true;
        let (id, name, ver, deps, side) = parse_toml_meta_and_deps(&raw);
        if out.mod_id.is_empty() {
            out.mod_id = id;
        }
        if out.title.is_empty() {
            out.title = name;
        }
        if out.version.is_empty() {
            out.version = ver;
        }
        if side.as_deref() == Some("client") {
            out.client_only = true;
        }
        for d in deps {
            if !out.dep_mod_ids.contains(&d) {
                out.dep_mod_ids.push(d);
            }
        }
    }
    if let Some(raw) = read_entry(&mut zip, "META-INF/mods.toml") {
        out.has_forge = true;
        let (id, name, ver, deps, side) = parse_toml_meta_and_deps(&raw);
        if out.mod_id.is_empty() {
            out.mod_id = id;
        }
        if out.title.is_empty() {
            out.title = name;
        }
        if out.version.is_empty() {
            out.version = ver;
        }
        if side.as_deref() == Some("client") {
            out.client_only = true;
        }
        for d in deps {
            if !out.dep_mod_ids.contains(&d) {
                out.dep_mod_ids.push(d);
            }
        }
    }
    if let Some(raw) = read_entry(&mut zip, "mcmod.info") {
        out.has_forge = true;
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            let first = val
                .as_array()
                .and_then(|a| a.first())
                .or_else(|| val.get("modList").and_then(|a| a.as_array()).and_then(|a| a.first()));
            if let Some(m) = first {
                if out.mod_id.is_empty() {
                    out.mod_id = m.get("modid").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                }
                if out.title.is_empty() {
                    out.title = m.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                }
                if out.version.is_empty() {
                    out.version = m.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                }
                if let Some(deps) = m.get("dependencies").and_then(|v| v.as_array()) {
                    for d in deps.iter().filter_map(|x| x.as_str()) {
                        let norm = normalize_mod_slug(d);
                        if !norm.is_empty() && !IGNORED_DEP_IDS.contains(&norm.as_str()) && !out.dep_mod_ids.contains(&norm) {
                            out.dep_mod_ids.push(norm);
                        }
                    }
                }
            }
        }
    }

    out.slug = if !out.mod_id.is_empty() {
        normalize_mod_slug(&out.mod_id)
    } else {
        clean_filename_stem(&filename)
    };
    if out.title.is_empty() {
        out.title = if !out.mod_id.is_empty() {
            out.mod_id.clone()
        } else {
            clean_filename_stem(&filename)
        };
    }
    let (co, _) = check_client_only(&out.mod_id, &out.slug, &out.filename, None);
    if co {
        out.client_only = true;
    }
    Some(out)
}

async fn enrich_cleanup_meta(mods: &mut [LocalModMeta]) -> bool {
    let hashes: Vec<String> = mods
        .iter()
        .filter(|m| m.corrupt_reason.is_none())
        .filter_map(|m| m.sha1.clone())
        .collect();
    if hashes.is_empty() {
        return false;
    }
    let Ok(resp) = client()
        .post(format!("{MODRINTH_API}/version_files"))
        .timeout(Duration::from_secs(12))
        .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))
        .send()
        .await
    else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(bytes) = read_response_bytes_limited(resp, 8 * 1024 * 1024).await else {
        return false;
    };
    let Ok(vmap) = serde_json::from_slice::<HashMap<String, Value>>(&bytes) else {
        return false;
    };

    let mut project_ids = Vec::new();
    for m in mods.iter_mut() {
        let Some(ref h) = m.sha1 else { continue };
        let Some(v) = vmap.get(h) else { continue };
        if let Some(pid) = v.get("project_id").and_then(|x| x.as_str()) {
            m.project_id = Some(pid.to_string());
            if !project_ids.iter().any(|x| x == pid) {
                project_ids.push(pid.to_string());
            }
        }
        if let Some(vn) = v.get("version_number").and_then(|x| x.as_str()) {
            if !vn.is_empty() {
                m.version = vn.to_string();
            }
        }
        if let Some(deps) = v.get("dependencies").and_then(|x| x.as_array()) {
            for d in deps {
                let dtype = d.get("dependency_type").and_then(|x| x.as_str()).unwrap_or("");
                if matches!(dtype, "required" | "optional") {
                    if let Some(dpid) = d.get("project_id").and_then(|x| x.as_str()) {
                        let s = dpid.to_string();
                        if !m.dep_project_ids.contains(&s) {
                            m.dep_project_ids.push(s);
                        }
                    }
                }
            }
        }
    }

    if project_ids.is_empty() {
        return true;
    }
    let Ok(ids_param) = serde_json::to_string(&project_ids) else {
        return true;
    };
    let Ok(presp) = client()
        .get(format!("{MODRINTH_API}/projects"))
        .query(&[("ids", ids_param)])
        .timeout(Duration::from_secs(12))
        .send()
        .await
    else {
        return true;
    };
    if !presp.status().is_success() {
        return true;
    }
    let Ok(pbytes) = read_response_bytes_limited(presp, 8 * 1024 * 1024).await else {
        return true;
    };
    let Ok(projects) = serde_json::from_slice::<Vec<Value>>(&pbytes) else {
        return true;
    };
    let pmap: HashMap<String, &Value> = projects
        .iter()
        .filter_map(|p| p.get("id").and_then(|v| v.as_str()).map(|id| (id.to_string(), p)))
        .collect();
    for m in mods.iter_mut() {
        let Some(ref pid) = m.project_id else { continue };
        let Some(p) = pmap.get(pid) else { continue };
        if let Some(slug) = p.get("slug").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            m.slug = slug.to_string();
        }
        if let Some(title) = p.get("title").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            m.title = title.to_string();
        }
        if let Some(cats) = p.get("categories").and_then(|v| v.as_array()) {
            m.categories = cats
                .iter()
                .filter_map(|c| c.as_str().map(|s| s.to_ascii_lowercase()))
                .collect();
        }
        let server_side = p.get("server_side").and_then(|v| v.as_str()).unwrap_or("");
        let client_side = p.get("client_side").and_then(|v| v.as_str()).unwrap_or("");
        if server_side == "unsupported" && client_side != "unsupported" {
            m.client_only = true;
        }
    }
    true
}

fn version_tokens(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse::<u64>().ok())
        .take(6)
        .collect()
}

fn compare_versions_desc(a: &LocalModMeta, b: &LocalModMeta) -> std::cmp::Ordering {
    let va = version_tokens(&a.version);
    let vb = version_tokens(&b.version);
    match vb.cmp(&va) {
        std::cmp::Ordering::Equal => b.modified.unwrap_or(SystemTime::UNIX_EPOCH).cmp(&a.modified.unwrap_or(SystemTime::UNIX_EPOCH)),
        ord => ord,
    }
}

fn is_library_mod(m: &LocalModMeta) -> bool {
    let slug_raw = m.slug.trim().to_ascii_lowercase();
    let id_raw = m.mod_id.trim().to_ascii_lowercase();
    let slug_norm = normalize_mod_slug(&m.slug);
    let id_norm = normalize_mod_slug(&m.mod_id);
    if PROTECTED_NON_ORPHAN.iter().any(|p| {
        *p == slug_raw || *p == id_raw || *p == slug_norm || *p == id_norm
    }) {
        return false;
    }
    if KNOWN_LIBRARY_SLUGS.iter().any(|p| {
        *p == slug_raw || *p == id_raw || *p == slug_norm || *p == id_norm
    }) {
        return true;
    }
    let has_lib_cat = m.categories.iter().any(|c| c == "library");
    let has_gameplay_cat = m
        .categories
        .iter()
        .any(|c| GAMEPLAY_CATEGORIES.contains(&c.as_str()));
    has_lib_cat && !has_gameplay_cat
}

fn wrong_loader_reason(m: &LocalModMeta, loader: &str, has_connector: bool) -> Option<String> {
    let l = loader.trim().to_ascii_lowercase();
    match l.as_str() {
        "vanilla" => Some("Ванильный Minecraft не загружает моды".into()),
        "fabric" => {
            if !m.has_fabric && !m.has_quilt && (m.has_forge || m.has_neoforge) {
                Some("Собран для Forge / NeoForge, не для Fabric".into())
            } else {
                None
            }
        }
        "quilt" => {
            if !m.has_quilt && !m.has_fabric && (m.has_forge || m.has_neoforge) {
                Some("Собран для Forge / NeoForge, не для Quilt".into())
            } else {
                None
            }
        }
        "forge" => {
            if !has_connector && !m.has_forge && !m.has_neoforge && (m.has_fabric || m.has_quilt) {
                Some("Собран для Fabric / Quilt, не для Forge".into())
            } else {
                None
            }
        }
        "neoforge" => {
            if !has_connector && !m.has_neoforge && !m.has_forge && (m.has_fabric || m.has_quilt) {
                Some("Собран для Fabric / Quilt, не для NeoForge".into())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn analyze_cleanup_candidates(
    mods: &[LocalModMeta],
    loader: &str,
    server_manifest: Option<(&str, &[ServerModEntry])>,
) -> Vec<CleanupCandidate> {
    let mut candidates = Vec::new();
    let mut flagged: HashSet<String> = HashSet::new();

    let has_connector = mods.iter().any(|m| {
        let s = m.slug.to_ascii_lowercase();
        let id = m.mod_id.to_ascii_lowercase();
        s.contains("connector") || id == "connector"
    });

    // Pass 1: corrupt / incomplete .part files
    for m in mods {
        if let Some(ref reason) = m.corrupt_reason {
            flagged.insert(m.filename.clone());
            candidates.push(CleanupCandidate {
                filename: m.filename.clone(),
                title: m.title.clone(),
                version: m.version.clone(),
                kind: "corrupt".into(),
                severity: "high".into(),
                reason: reason.clone(),
                file_size: m.file_size,
                auto_selected: true,
            });
        }
    }

    // Pass 2: wrong loader
    for m in mods {
        if flagged.contains(&m.filename) {
            continue;
        }
        if let Some(reason) = wrong_loader_reason(m, loader, has_connector) {
            flagged.insert(m.filename.clone());
            candidates.push(CleanupCandidate {
                filename: m.filename.clone(),
                title: m.title.clone(),
                version: m.version.clone(),
                kind: "wrong_loader".into(),
                severity: "high".into(),
                reason,
                file_size: m.file_size,
                auto_selected: true,
            });
        }
    }

    // Pass 3: duplicate mod IDs (keep newest version / file time)
    let mut groups: HashMap<String, Vec<&LocalModMeta>> = HashMap::new();
    for m in mods {
        if flagged.contains(&m.filename) || m.mod_id.trim().is_empty() {
            continue;
        }
        let key = normalize_mod_slug(&m.mod_id);
        if key.is_empty() || matches!(key.as_str(), "examplemod" | "unknown" | "mod") {
            continue;
        }
        groups.entry(key).or_default().push(m);
    }
    for (_key, mut group) in groups {
        if group.len() < 2 {
            continue;
        }
        group.sort_by(|a, b| compare_versions_desc(a, b));
        let keep = group[0];
        let keep_ver = if keep.version.is_empty() {
            keep.filename.as_str()
        } else {
            keep.version.as_str()
        };
        for dup in &group[1..] {
            flagged.insert(dup.filename.clone());
            candidates.push(CleanupCandidate {
                filename: dup.filename.clone(),
                title: dup.title.clone(),
                version: dup.version.clone(),
                kind: "duplicate".into(),
                severity: "high".into(),
                reason: format!("Дубликат «{}» — оставляем {}", keep.title, keep_ver),
                file_size: dup.file_size,
                auto_selected: true,
            });
        }
    }

    // Pass 4: iterative unused library pruning
    let mut active_indices: HashSet<usize> = mods
        .iter()
        .enumerate()
        .filter(|(_, m)| !flagged.contains(&m.filename))
        .map(|(i, _)| i)
        .collect();

    loop {
        let mut needed_mod_ids: HashSet<String> = HashSet::new();
        let mut needed_proj_ids: HashSet<String> = HashSet::new();
        for &idx in &active_indices {
            let src = &mods[idx];
            let self_id = normalize_mod_slug(&src.mod_id);
            let self_slug = normalize_mod_slug(&src.slug);
            for d in &src.dep_mod_ids {
                if d != &self_id && d != &self_slug {
                    needed_mod_ids.insert(d.clone());
                }
            }
            for dp in &src.dep_project_ids {
                if src.project_id.as_deref() != Some(dp.as_str()) {
                    needed_proj_ids.insert(dp.clone());
                }
            }
        }

        let mut removed_any = false;
        let snapshot: Vec<usize> = active_indices.iter().copied().collect();
        for idx in snapshot {
            let m = &mods[idx];
            if !is_library_mod(m) {
                continue;
            }
            let id_norm = normalize_mod_slug(&m.mod_id);
            let slug_norm = normalize_mod_slug(&m.slug);
            let used_by_id = (!id_norm.is_empty() && needed_mod_ids.contains(&id_norm))
                || (!slug_norm.is_empty() && needed_mod_ids.contains(&slug_norm));
            let used_by_proj = m
                .project_id
                .as_deref()
                .map(|p| needed_proj_ids.contains(p))
                .unwrap_or(false);
            if !used_by_id && !used_by_proj {
                active_indices.remove(&idx);
                flagged.insert(m.filename.clone());
                candidates.push(CleanupCandidate {
                    filename: m.filename.clone(),
                    title: m.title.clone(),
                    version: m.version.clone(),
                    kind: "orphan_library".into(),
                    severity: "medium".into(),
                    reason: "Неиспользуемая библиотека — от неё не зависит ни один оставшийся мод".into(),
                    file_size: m.file_size,
                    auto_selected: true,
                });
                removed_any = true;
            }
        }
        if !removed_any {
            break;
        }
    }

    // Pass 5 (optional, unchecked): non-client mods absent from linked server manifest
    if let Some((srv_name, srv_mods)) = server_manifest {
        let srv_keys: HashSet<String> = srv_mods.iter().map(match_key).collect();
        // Protect mods required by client-only mods
        let mut protected_deps: HashSet<String> = HashSet::new();
        let mut protected_projs: HashSet<String> = HashSet::new();
        for m in mods {
            if m.client_only {
                for d in &m.dep_mod_ids {
                    protected_deps.insert(d.clone());
                }
                for dp in &m.dep_project_ids {
                    protected_projs.insert(dp.clone());
                }
            }
        }
        for m in mods {
            if flagged.contains(&m.filename) || m.client_only {
                continue;
            }
            let as_entry = ServerModEntry {
                filename: m.filename.clone(),
                mod_id: m.mod_id.clone(),
                slug: m.slug.clone(),
                title: m.title.clone(),
                project_id: m.project_id.clone(),
                ..Default::default()
            };
            let k = match_key(&as_entry);
            let id_norm = normalize_mod_slug(&m.mod_id);
            let slug_norm = normalize_mod_slug(&m.slug);
            let used_by_client = protected_deps.contains(&id_norm)
                || protected_deps.contains(&slug_norm)
                || m.project_id.as_deref().map(|p| protected_projs.contains(p)).unwrap_or(false);
            if !used_by_client && !srv_keys.contains(&k) {
                candidates.push(CleanupCandidate {
                    filename: m.filename.clone(),
                    title: m.title.clone(),
                    version: m.version.clone(),
                    kind: "not_on_server".into(),
                    severity: "low".into(),
                    reason: format!("Не найден в списке сервера «{srv_name}» (и не помечен как клиентский)"),
                    file_size: m.file_size,
                    auto_selected: false,
                });
            }
        }
    }

    candidates
}

pub async fn scan_instance_cleanup(
    paths: &Paths,
    instance: &Instance,
    servers: &[FavoriteServer],
) -> ModCleanupReport {
    let instance_dir = paths.instance_dir(&instance.id);
    let mods_dir = instance_dir.join("mods");
    let mut mods: Vec<LocalModMeta> = std::fs::read_dir(&mods_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| inspect_for_cleanup(&e.path()))
        .collect();
    mods.sort_by(|a, b| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()));

    let total_mods = mods.iter().filter(|m| !m.is_part).count();
    let total_bytes: u64 = mods.iter().map(|m| m.file_size).sum();

    let used_modrinth = enrich_cleanup_meta(&mut mods).await;

    // Optional linked server manifest lookup
    let linked_manifest = servers
        .iter()
        .find(|s| s.instance_id.as_deref() == Some(instance.id.as_str()))
        .and_then(|s| load_cached_manifest(paths, &s.id).map(|m| (s.name.clone(), m)));
    let server_manifest_name = linked_manifest.as_ref().map(|(n, _)| n.clone());
    let server_ref = linked_manifest.as_ref().map(|(n, m)| (n.as_str(), m.mods.as_slice()));

    let candidates = analyze_cleanup_candidates(&mods, &instance.loader, server_ref);
    let reclaimable_bytes: u64 = candidates.iter().filter(|c| c.auto_selected).map(|c| c.file_size).sum();
    let disabled_mods = read_cleanup_meta(&instance_dir);

    ModCleanupReport {
        total_mods,
        total_bytes,
        candidates,
        reclaimable_bytes,
        disabled_mods,
        used_modrinth,
        server_manifest_name,
    }
}

pub fn apply_mod_cleanup(
    paths: &Paths,
    instance_id: &str,
    items: Vec<CleanupActionItem>,
) -> AppResult<CleanupApplyOutcome> {
    let instance_dir = paths.instance_dir(instance_id);
    let mods_dir = instance_dir.join("mods");
    let ddir = disabled_mods_dir(&instance_dir);
    std::fs::create_dir_all(&ddir)?;

    let mut tracked = read_tracked_mods(&instance_dir);
    let mut meta = read_cleanup_meta(&instance_dir);
    let mut disabled_count = 0usize;
    let mut deleted_parts = 0usize;
    let mut freed_bytes = 0u64;

    for item in items.into_iter().take(200) {
        let Ok(safe_name) = sanitize_filename(&item.filename) else {
            continue;
        };
        let Ok(src) = paths.safe_relative(&mods_dir, &safe_name) else {
            continue;
        };
        if !src.is_file() {
            continue;
        }
        let size = src.metadata().map(|m| m.len()).unwrap_or(0);
        if safe_name.to_ascii_lowercase().ends_with(".part") {
            let _ = std::fs::remove_file(&src);
            deleted_parts += 1;
            freed_bytes += size;
            continue;
        }

        let mut dest_name = safe_name.clone();
        let mut dest = ddir.join(&dest_name);
        if dest.exists() {
            let stamp = Utc::now().format("%Y%m%d-%H%M%S");
            if let Some(stem) = safe_name.strip_suffix(".jar") {
                dest_name = format!("{stem}-{stamp}.jar");
            } else {
                dest_name = format!("{safe_name}-{stamp}");
            }
            dest = ddir.join(&dest_name);
        }
        if std::fs::rename(&src, &dest).is_err() {
            std::fs::copy(&src, &dest)?;
            let _ = std::fs::remove_file(&src);
        }

        let tracked_entry = tracked
            .iter()
            .position(|m| m.project_type == "mod" && m.filename.eq_ignore_ascii_case(&safe_name))
            .map(|idx| tracked.remove(idx));

        let title = if !item.title.trim().is_empty() {
            item.title.trim().to_string()
        } else if let Some(ref tr) = tracked_entry {
            tr.title.clone()
        } else {
            clean_filename_stem(&safe_name)
        };

        meta.insert(
            0,
            DisabledModRecord {
                stored_name: dest_name,
                original_name: safe_name,
                title,
                kind: if item.kind.is_empty() { "manual".into() } else { item.kind },
                reason: if item.reason.is_empty() { "Отключён очисткой".into() } else { item.reason },
                disabled_at: Utc::now().to_rfc3339(),
                file_size: size,
                tracked: tracked_entry,
            },
        );
        disabled_count += 1;
        freed_bytes += size;
    }

    save_installed_mods(&instance_dir, &tracked)?;
    save_cleanup_meta(&instance_dir, &meta)?;

    Ok(CleanupApplyOutcome {
        disabled_count,
        deleted_parts,
        freed_bytes,
        disabled_mods: read_cleanup_meta(&instance_dir),
        mods: read_installed_mods(paths, instance_id),
    })
}

pub fn restore_disabled_mod(
    paths: &Paths,
    instance_id: &str,
    stored_name: &str,
) -> AppResult<CleanupRestoreOutcome> {
    let safe_stored = sanitize_filename(stored_name)?;
    let instance_dir = paths.instance_dir(instance_id);
    let ddir = disabled_mods_dir(&instance_dir);
    let mods_dir = instance_dir.join("mods");
    std::fs::create_dir_all(&mods_dir)?;

    let src = paths.safe_relative(&ddir, &safe_stored)?;
    if !src.is_file() {
        return Err(AppError::msg("Отключённый файл не найден"));
    }

    let mut meta = read_cleanup_meta(&instance_dir);
    let rec_opt = meta
        .iter()
        .position(|r| r.stored_name.eq_ignore_ascii_case(&safe_stored))
        .map(|i| meta.remove(i));

    let orig_name = rec_opt
        .as_ref()
        .and_then(|r| sanitize_filename(&r.original_name).ok())
        .unwrap_or_else(|| safe_stored.clone());
    let dest = paths.safe_relative(&mods_dir, &orig_name)?;
    if dest.exists() {
        return Err(AppError::msg(format!("Файл «{orig_name}» уже есть в папке mods")));
    }

    if std::fs::rename(&src, &dest).is_err() {
        std::fs::copy(&src, &dest)?;
        let _ = std::fs::remove_file(&src);
    }

    if let Some(rec) = rec_opt {
        if let Some(mut tr) = rec.tracked {
            tr.filename = orig_name;
            let mut tracked = read_tracked_mods(&instance_dir);
            tracked.retain(|m| !(m.project_type == tr.project_type && m.filename.eq_ignore_ascii_case(&tr.filename)));
            tracked.push(tr);
            save_installed_mods(&instance_dir, &tracked)?;
        }
    }
    save_cleanup_meta(&instance_dir, &meta)?;

    Ok(CleanupRestoreOutcome {
        disabled_mods: read_cleanup_meta(&instance_dir),
        mods: read_installed_mods(paths, instance_id),
    })
}

pub fn delete_disabled_mods(
    paths: &Paths,
    instance_id: &str,
    stored_names: Vec<String>,
) -> AppResult<Vec<DisabledModRecord>> {
    let instance_dir = paths.instance_dir(instance_id);
    let ddir = disabled_mods_dir(&instance_dir);
    let mut meta = read_cleanup_meta(&instance_dir);
    for raw in stored_names.into_iter().take(200) {
        let Ok(safe) = sanitize_filename(&raw) else {
            continue;
        };
        if let Ok(target) = paths.safe_relative(&ddir, &safe) {
            if target.is_file() {
                let _ = std::fs::remove_file(&target);
            }
        }
        meta.retain(|r| !r.stored_name.eq_ignore_ascii_case(&safe));
    }
    save_cleanup_meta(&instance_dir, &meta)?;
    Ok(read_cleanup_meta(&instance_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use uuid::Uuid;

    fn make_zip_jar(path: &Path, entry_name: &str, content: &str) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        z.start_file(entry_name, opts).unwrap();
        z.write_all(content.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn detects_corrupt_wrong_loader_and_duplicate_mods() {
        let mods = vec![
            LocalModMeta {
                filename: "broken.jar.part".into(),
                is_part: true,
                corrupt_reason: Some("partial".into()),
                file_size: 120,
                title: "broken.jar.part".into(),
                ..Default::default()
            },
            LocalModMeta {
                filename: "sodium-fabric.jar".into(),
                mod_id: "sodium".into(),
                slug: "sodium".into(),
                title: "Sodium".into(),
                has_fabric: true,
                file_size: 500,
                ..Default::default()
            },
            LocalModMeta {
                filename: "waystones-1.0.0.jar".into(),
                mod_id: "waystones".into(),
                slug: "waystones".into(),
                title: "Waystones".into(),
                version: "1.0.0".into(),
                has_forge: true,
                file_size: 300,
                ..Default::default()
            },
            LocalModMeta {
                filename: "waystones-2.1.0.jar".into(),
                mod_id: "waystones".into(),
                slug: "waystones".into(),
                title: "Waystones".into(),
                version: "2.1.0".into(),
                has_forge: true,
                file_size: 320,
                ..Default::default()
            },
        ];
        let c = analyze_cleanup_candidates(&mods, "forge", None);
        assert!(c.iter().any(|x| x.filename == "broken.jar.part" && x.kind == "corrupt"));
        assert!(c.iter().any(|x| x.filename == "sodium-fabric.jar" && x.kind == "wrong_loader"));
        assert!(c.iter().any(|x| x.filename == "waystones-1.0.0.jar" && x.kind == "duplicate"));
        assert!(!c.iter().any(|x| x.filename == "waystones-2.1.0.jar"));
    }

    #[test]
    fn prunes_orphan_libraries_only_when_no_mod_depends_on_them() {
        let mru = LocalModMeta {
            filename: "MRU-1.0.4.jar".into(),
            mod_id: "mru".into(),
            slug: "mru".into(),
            title: "MRU".into(),
            categories: vec!["library".into()],
            has_forge: true,
            ..Default::default()
        };
        let yacl = LocalModMeta {
            filename: "yacl-3.6.6.jar".into(),
            mod_id: "yet_another_config_lib_v3".into(),
            slug: "yacl".into(),
            title: "YACL".into(),
            categories: vec!["library".into()],
            has_forge: true,
            ..Default::default()
        };
        let ferrite = LocalModMeta {
            filename: "ferritecore-6.0.1.jar".into(),
            mod_id: "ferritecore".into(),
            slug: "ferritecore".into(),
            title: "FerriteCore".into(),
            categories: vec!["library".into()],
            has_forge: true,
            ..Default::default()
        };
        let sounds = LocalModMeta {
            filename: "Sounds-2.2.1.jar".into(),
            mod_id: "sounds".into(),
            slug: "sounds".into(),
            title: "Sounds".into(),
            dep_mod_ids: vec!["mru".into(), "yet-another-config-lib-v3".into()],
            has_forge: true,
            ..Default::default()
        };

        // While Sounds is present, MRU must NOT be flagged.
        let with_sounds = vec![mru.clone(), yacl.clone(), ferrite.clone(), sounds];
        let c1 = analyze_cleanup_candidates(&with_sounds, "forge", None);
        assert!(!c1.iter().any(|x| x.filename == "MRU-1.0.4.jar"));
        assert!(!c1.iter().any(|x| x.filename == "ferritecore-6.0.1.jar"));

        // Once Sounds is removed, both MRU and YACL are flagged, FerriteCore stays safe!
        let without_sounds = vec![mru, yacl, ferrite];
        let c2 = analyze_cleanup_candidates(&without_sounds, "forge", None);
        assert!(c2.iter().any(|x| x.filename == "MRU-1.0.4.jar" && x.kind == "orphan_library"));
        assert!(c2.iter().any(|x| x.filename == "yacl-3.6.6.jar" && x.kind == "orphan_library"));
        assert!(!c2.iter().any(|x| x.filename == "ferritecore-6.0.1.jar"));
    }

    #[test]
    fn disable_and_restore_roundtrip_preserves_tracking() {
        let base = std::env::temp_dir().join(format!("helios-clean-{}", Uuid::new_v4()));
        let paths = Paths::new(base.clone());
        let id = "inst-clean";
        let inst_dir = paths.instance_dir(id);
        let mods_dir = inst_dir.join("mods");
        std::fs::create_dir_all(&mods_dir).unwrap();

        let jar_path = mods_dir.join("mru-test.jar");
        make_zip_jar(&jar_path, "META-INF/mods.toml", "modId=\"mru\"\ndisplayName=\"MRU\"\n");
        let tracked = vec![InstalledMod {
            project_id: "mruproj".into(),
            title: "MRU".into(),
            version_id: "v1".into(),
            version_number: "1.0.4".into(),
            filename: "mru-test.jar".into(),
            project_type: "mod".into(),
            icon_url: None,
            installed_at: Utc::now().to_rfc3339(),
            file_size: 100,
        }];
        save_installed_mods(&inst_dir, &tracked).unwrap();

        let out = apply_mod_cleanup(
            &paths,
            id,
            vec![CleanupActionItem {
                filename: "mru-test.jar".into(),
                title: "MRU".into(),
                kind: "orphan_library".into(),
                reason: "unused".into(),
            }],
        )
        .unwrap();
        assert_eq!(out.disabled_count, 1);
        assert!(!jar_path.exists());
        assert_eq!(out.disabled_mods.len(), 1);

        let stored = out.disabled_mods[0].stored_name.clone();
        let rest = restore_disabled_mod(&paths, id, &stored).unwrap();
        assert!(jar_path.exists());
        assert!(rest.disabled_mods.is_empty());
        assert!(rest.mods.iter().any(|m| m.project_id == "mruproj" && m.filename == "mru-test.jar"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
