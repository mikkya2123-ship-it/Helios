use crate::core::error::{AppError, AppResult};
use crate::core::http::{download_verified, get_json, HashKind};
use crate::core::paths::Paths;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime};

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionSummary>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct VersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    #[serde(default)]
    pub time: String,
    #[serde(rename = "releaseTime", default)]
    pub release_time: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct VersionCounts {
    pub release: usize,
    pub snapshot: usize,
    pub old_beta: usize,
    pub old_alpha: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VersionItem {
    pub id: String,
    pub kind: String,
    pub release_time: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VersionCatalog {
    pub latest_release: String,
    pub latest_snapshot: String,
    pub counts: VersionCounts,
    pub versions: Vec<VersionItem>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct DetailedVersion {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(rename = "inheritsFrom", default)]
    pub inherits_from: Option<String>,
    #[serde(rename = "mainClass", default)]
    pub main_class: Option<String>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(rename = "assetIndex", default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub downloads: Option<VersionDownloads>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(rename = "minecraftArguments", default)]
    pub minecraft_arguments: Option<String>,
    #[serde(rename = "javaVersion", default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub logging: Option<Logging>,
    #[serde(rename = "releaseTime", default)]
    pub release_time: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct VersionDownloads {
    #[serde(default)]
    pub client: Option<DownloadInfo>,
    #[serde(default)]
    pub server: Option<DownloadInfo>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct DownloadInfo {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub url: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct AssetIndexRef {
    pub id: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    #[serde(rename = "totalSize", default)]
    pub total_size: u64,
    pub url: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct JavaVersion {
    #[serde(default)]
    pub component: String,
    #[serde(rename = "majorVersion", default)]
    pub major_version: u32,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct LoggingClient {
    #[serde(default)]
    pub argument: String,
    #[serde(default)]
    pub file: DownloadInfo,
    #[serde(default)]
    pub r#type: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<DownloadInfo>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, DownloadInfo>>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub extract: Option<Extract>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional { rules: Vec<Rule>, value: ArgumentValue },
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum ArgumentValue {
    Single(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct AssetIndex {
    #[serde(rename = "virtual", default)]
    pub is_virtual: bool,
    #[serde(rename = "map_to_resources", default)]
    pub map_to_resources: bool,
    #[serde(default)]
    pub objects: HashMap<String, AssetObject>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct AssetObject {
    pub hash: String,
    #[serde(default)]
    pub size: u64,
}

/// Merged (inheritsFrom-resolved) version description used to build a launch plan.
#[derive(Clone, Debug, Default)]
pub struct ResolvedVersion {
    pub id: String,
    pub kind: String,
    pub main_class: String,
    pub assets: String,
    pub asset_index: Option<AssetIndexRef>,
    pub libraries: Vec<Library>,
    pub arguments_game: Vec<Argument>,
    pub arguments_jvm: Vec<Argument>,
    pub minecraft_arguments: Option<String>,
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
    pub client: Option<DownloadInfo>,
    pub jar_version_id: String,
    pub release_time: Option<String>,
}

impl ResolvedVersion {
    pub fn jvm_major(&self) -> u32 {
        if let Some(j) = &self.java_version {
            if j.major_version > 0 {
                return j.major_version;
            }
        }
        infer_java_major(&self.id)
    }

    pub fn runtime_component(&self) -> String {
        if let Some(j) = &self.java_version {
            if !j.component.is_empty() {
                return j.component.clone();
            }
        }
        infer_runtime_component(&self.id)
    }
}

pub fn infer_java_major(version_id: &str) -> u32 {
    // 26.x uses Java 25, 1.20.5+ uses Java 21, 1.17–1.20.4 uses Java 17, older releases use Java 8.
    if version_id.starts_with("26.") {
        return 25;
    }
    let parts: Vec<&str> = version_id.split(['.', '-', ' ']).collect();
    if version_id.starts_with("1.") && parts.len() >= 2 {
        if let Ok(minor) = parts[1].parse::<u32>() {
            let patch = parts
                .get(2)
                .and_then(|p| p.parse::<u32>().ok())
                .unwrap_or(0);
            if minor > 20 || (minor == 20 && patch >= 5) {
                return 21;
            }
            if minor >= 17 {
                return 17;
            }
        }
    }
    8
}

pub fn infer_runtime_component(version_id: &str) -> String {
    match infer_java_major(version_id) {
        25.. => "java-runtime-epsilon".to_string(),
        21..=24 => "java-runtime-delta".to_string(),
        17..=20 => "java-runtime-beta".to_string(),
        16 => "java-runtime-alpha".to_string(),
        _ => "jre-legacy".to_string(),
    }
}

pub fn runtime_component_for(major: u32) -> &'static str {
    match major {
        25.. => "java-runtime-epsilon",
        21..=24 => "java-runtime-delta",
        17..=20 => "java-runtime-beta",
        16 => "java-runtime-alpha",
        _ => "jre-legacy",
    }
}

fn manifest_cache_path(paths: &Paths) -> std::path::PathBuf {
    paths.cache_dir().join("version_manifest_v2.json")
}

pub async fn load_manifest(paths: &Paths, force_refresh: bool) -> AppResult<VersionManifest> {
    let cache = manifest_cache_path(paths);
    let fresh = std::fs::metadata(&cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map(|age| age < Duration::from_secs(30 * 60))
        .unwrap_or(false);

    if !force_refresh && fresh {
        if let Ok(text) = tokio::fs::read_to_string(&cache).await {
            if let Ok(manifest) = serde_json::from_str::<VersionManifest>(&text) {
                return Ok(manifest);
            }
        }
    }

    match get_json::<VersionManifest>(VERSION_MANIFEST_URL).await {
        Ok(manifest) => {
            tokio::fs::create_dir_all(paths.cache_dir()).await?;
            let text = serde_json::to_string(&manifest)?;
            crate::core::paths::atomic_write_bytes(&cache, text.as_bytes())?;
            Ok(manifest)
        }
        Err(network_error) => {
            if let Ok(text) = tokio::fs::read_to_string(&cache).await {
                if let Ok(manifest) = serde_json::from_str::<VersionManifest>(&text) {
                    return Ok(manifest);
                }
            }
            Err(AppError::msg(format!(
                "Не удалось получить список версий Mojang: {network_error}"
            )))
        }
    }
}

pub fn catalog_from_manifest(manifest: &VersionManifest) -> VersionCatalog {
    let mut counts = VersionCounts::default();
    let mut versions = Vec::with_capacity(manifest.versions.len());
    for v in &manifest.versions {
        match v.kind.as_str() {
            "release" => counts.release += 1,
            "snapshot" => counts.snapshot += 1,
            "old_beta" => counts.old_beta += 1,
            "old_alpha" => counts.old_alpha += 1,
            _ => {}
        }
        versions.push(VersionItem {
            id: v.id.clone(),
            kind: v.kind.clone(),
            release_time: v.release_time.clone(),
        });
    }
    counts.total = versions.len();
    VersionCatalog {
        latest_release: manifest.latest.release.clone(),
        latest_snapshot: manifest.latest.snapshot.clone(),
        counts,
        versions,
    }
}

pub async fn get_catalog(paths: &Paths, force_refresh: bool) -> AppResult<VersionCatalog> {
    let manifest = load_manifest(paths, force_refresh).await?;
    Ok(catalog_from_manifest(&manifest))
}

pub async fn fetch_base_version(paths: &Paths, version_id: &str) -> AppResult<DetailedVersion> {
    let version_id = crate::core::paths::safe_id(version_id)?;
    let cache_file = paths.version_json_cache(&version_id);
    if let Ok(text) = tokio::fs::read_to_string(&cache_file).await {
        if let Ok(v) = serde_json::from_str::<DetailedVersion>(&text) {
            return Ok(v);
        }
    }
    let manifest = load_manifest(paths, false).await?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == version_id)
        .ok_or_else(|| AppError::msg(format!("Версия «{version_id}» не найдена в манифесте Mojang")))?;
    let version: DetailedVersion = get_json(&entry.url).await?;
    crate::core::paths::atomic_write_bytes(&cache_file, serde_json::to_string(&version)?.as_bytes())?;
    Ok(version)
}

pub async fn read_installed_version(paths: &Paths, version_id: &str) -> AppResult<Option<DetailedVersion>> {
    let version_id = crate::core::paths::safe_id(version_id)?;
    let file = paths.version_json(&version_id);
    if !file.exists() {
        return Ok(None);
    }
    let text = tokio::fs::read_to_string(&file).await?;
    Ok(Some(serde_json::from_str(&text)?))
}

/// Loads a version JSON from the shared versions folder, falling back to Mojang metadata.
pub async fn load_version_json(paths: &Paths, version_id: &str) -> AppResult<DetailedVersion> {
    if let Some(v) = read_installed_version(paths, version_id).await? {
        return Ok(v);
    }
    fetch_base_version(paths, version_id).await
}

pub async fn resolve_version(paths: &Paths, version_id: &str) -> AppResult<ResolvedVersion> {
    let mut chain: Vec<DetailedVersion> = Vec::new();
    let mut current = version_id.to_string();
    let mut guard = 0;
    loop {
        guard += 1;
        if guard > 12 {
            return Err(AppError::msg("Слишком глубокая цепочка inheritsFrom в описании версии"));
        }
        let version = load_version_json(paths, &current).await?;
        let parent_id = version.inherits_from.clone();
        chain.push(version);
        match parent_id {
            Some(parent) if !parent.is_empty() && parent != current => current = parent,
            _ => break,
        }
    }
    // chain[0] is the child, last is the root/base.
    let mut resolved: Option<ResolvedVersion> = None;
    for version in chain.into_iter().rev() {
        let merged = merge_version(resolved, version);
        resolved = Some(merged);
    }
    let resolved = resolved.ok_or_else(|| AppError::msg("Пустое описание версии"))?;
    if resolved.main_class.is_empty() {
        return Err(AppError::msg("В описании версии отсутствует mainClass"));
    }
    Ok(resolved)
}

fn merge_version(parent: Option<ResolvedVersion>, child: DetailedVersion) -> ResolvedVersion {
    let parent = parent.unwrap_or_default();
    let child_client = child
        .downloads
        .as_ref()
        .and_then(|d| d.client.clone())
        .filter(|c| !c.url.is_empty());

    let jar_version_id = if child_client.is_some() {
        child.id.clone()
    } else if !parent.jar_version_id.is_empty() {
        parent.jar_version_id.clone()
    } else {
        child.id.clone()
    };
    let client = child_client.or(parent.client);

    let mut libraries: Vec<Library> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for lib in child.libraries.into_iter().chain(parent.libraries.into_iter()) {
        let key = library_key(&lib.name);
        if seen.insert(key) {
            libraries.push(lib);
        }
    }

    let mut arguments_game = parent.arguments_game;
    arguments_game.extend(child.arguments.clone().map(|a| a.game).unwrap_or_default());
    let mut arguments_jvm = parent.arguments_jvm;
    arguments_jvm.extend(child.arguments.map(|a| a.jvm).unwrap_or_default());

    ResolvedVersion {
        id: if child.id.is_empty() { parent.id } else { child.id },
        kind: if child.kind.is_empty() { parent.kind } else { child.kind },
        main_class: child.main_class.unwrap_or(parent.main_class),
        assets: child.assets.unwrap_or_else(|| {
            if parent.assets.is_empty() {
                "legacy".to_string()
            } else {
                parent.assets
            }
        }),
        asset_index: child.asset_index.or(parent.asset_index),
        libraries,
        arguments_game,
        arguments_jvm,
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        java_version: child.java_version.or(parent.java_version),
        logging: child.logging.or(parent.logging),
        client,
        jar_version_id,
        release_time: child.release_time.or(parent.release_time),
    }
}

/// Returns (maven relative path, dedupe key). Supports `group:artifact:version[:classifier][@ext]`.
pub fn maven_coordinate(name: &str) -> (String, String) {
    let (coord, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() < 3 {
        return (coord.replace(':', "/"), coord.to_string());
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).copied().unwrap_or("");
    let file = if classifier.is_empty() {
        format!("{artifact}-{version}.{ext}")
    } else {
        format!("{artifact}-{version}-{classifier}.{ext}")
    };
    let path = format!("{group}/{artifact}/{version}/{file}");
    let key = if classifier.is_empty() {
        format!("{}:{}", parts[0], artifact)
    } else {
        format!("{}:{}:{}", parts[0], artifact, classifier)
    };
    (path, key)
}

pub fn library_key(name: &str) -> String {
    maven_coordinate(name).1
}

pub fn library_classifier(name: &str) -> Option<String> {
    let (coord, _) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coord.split(':').collect();
    parts.get(3).map(|s| s.to_string())
}

/// Resolves a library's main artifact, synthesising a Maven URL when the manifest only gives `url` + `name`.
pub fn library_artifact(lib: &Library) -> Option<DownloadInfo> {
    if let Some(downloads) = &lib.downloads {
        if let Some(art) = &downloads.artifact {
            if !art.url.is_empty() || art.path.as_deref().map(|p| !p.is_empty()).unwrap_or(false) {
                return Some(art.clone());
            }
        }
        // Old native-only libraries have classifiers but deliberately no main artifact.
        // Fabric/Quilt profiles, on the other hand, provide only `url` + `name`.
        if lib.url.is_none() {
            return None;
        }
    }
    let (rel_path, _) = maven_coordinate(&lib.name);
    if rel_path.contains(':') || rel_path.is_empty() {
        return None;
    }
    let base = lib
        .url
        .clone()
        .unwrap_or_else(|| "https://libraries.minecraft.net/".to_string());
    let url = format!("{}/{}", base.trim_end_matches('/'), rel_path);
    Some(DownloadInfo {
        path: Some(rel_path),
        sha1: lib.sha1.clone().unwrap_or_default(),
        size: lib.size.unwrap_or(0),
        url,
    })
}

/// Finds the native archive classifier and download for a library, if any.
pub fn library_native_archive(lib: &Library) -> Option<DownloadInfo> {
    if let Some(natives) = &lib.natives {
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "64" };
        let template = natives.get("windows")?;
        let classifier = template.replace("${arch}", arch);
        let fallback_classifier = if arch != "64" {
            Some(template.replace("${arch}", "64"))
        } else {
            None
        };
        if let Some(classifiers) = lib.downloads.as_ref().and_then(|d| d.classifiers.as_ref()) {
            if let Some(art) = classifiers
                .get(&classifier)
                .or_else(|| fallback_classifier.as_deref().and_then(|c| classifiers.get(c)))
            {
                if !art.url.is_empty() {
                    return Some(art.clone());
                }
            }
        }
        // Very old libraries occasionally only expose the classifier via Maven coordinates.
        let (rel_path, _) = maven_coordinate(&format!("{}:{}", lib.name, classifier));
        if !rel_path.contains(':') {
            let base = lib
                .url
                .clone()
                .unwrap_or_else(|| "https://libraries.minecraft.net/".to_string());
            return Some(DownloadInfo {
                path: Some(rel_path.clone()),
                sha1: String::new(),
                size: 0,
                url: format!("{}/{}", base.trim_end_matches('/'), rel_path),
            });
        }
        return None;
    }
    if let Some(classifier) = library_classifier(&lib.name) {
        if classifier == "natives-windows" {
            return library_artifact(lib);
        }
    }
    None
}

pub async fn fetch_asset_index(paths: &Paths, index: &AssetIndexRef) -> AppResult<AssetIndex> {
    let id = crate::core::paths::safe_id(&index.id)?;
    let file = paths.asset_index_file(&id);
    let hash = if index.sha1.trim().is_empty() {
        None
    } else {
        Some((index.sha1.as_str(), HashKind::Sha1))
    };
    let size = if index.size > 0 { Some(index.size) } else { None };
    if !crate::core::http::file_is_valid(&file, size, hash).await {
        download_verified(&index.url, &file, size, hash).await?;
    }
    let text = tokio::fs::read_to_string(&file).await?;
    Ok(serde_json::from_str(&text)?)
}

pub fn ensure_version_dir(paths: &Paths, version_id: &str) -> AppResult<std::path::PathBuf> {
    let dir = paths.version_dir(version_id);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn write_installed_version(paths: &Paths, version_id: &str, json: &DetailedVersion) -> AppResult<()> {
    let version_id = crate::core::paths::safe_id(version_id)?;
    ensure_version_dir(paths, &version_id)?;
    let file = paths.version_json(&version_id);
    crate::core::paths::atomic_write_bytes(&file, &serde_json::to_vec_pretty(json)?)
}

#[allow(dead_code)]
pub fn path_exists(path: &Path) -> bool {
    path.exists()
}
