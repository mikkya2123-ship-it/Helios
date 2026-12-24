use crate::core::error::{AppError, AppResult};
use crate::core::http::{extract_xml_values, get_json, get_text};
use crate::core::paths::{atomic_write_bytes, safe_id, Paths};
use crate::core::progress::Progress;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
pub const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

pub fn is_prerelease(version: &str) -> bool {
    let lower = version.to_ascii_lowercase();
    ["alpha", "beta", "snapshot", "rc", "pre", "nightly"]
        .iter()
        .any(|needle| lower.contains(needle))
}

fn numeric_parts(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

fn sort_loader_versions(list: &mut Vec<LoaderVersion>) {
    list.sort_by(|a, b| {
        b.stable
            .cmp(&a.stable)
            .then_with(|| numeric_parts(&b.version).cmp(&numeric_parts(&a.version)))
            .then_with(|| b.version.cmp(&a.version))
    });
    let mut seen = HashSet::new();
    list.retain(|v| seen.insert(v.version.clone()));
}

pub async fn fabric_versions(mc_version: &str) -> AppResult<Vec<LoaderVersion>> {
    let url = format!("{FABRIC_META}/versions/loader/{mc_version}");
    let data: Value = get_json(&url).await.map_err(|e| {
        AppError::msg(format!("Fabric не отдал список загрузчиков для {mc_version}: {e}"))
    })?;
    let mut result = Vec::new();
    if let Some(arr) = data.as_array() {
        for item in arr {
            let loader = item.get("loader");
            let version = loader
                .and_then(|l| l.get("version"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if version.is_empty() {
                continue;
            }
            let stable = loader
                .and_then(|l| l.get("stable"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            result.push(LoaderVersion { version, stable });
        }
    }
    sort_loader_versions(&mut result);
    Ok(result)
}

pub async fn quilt_versions(mc_version: &str) -> AppResult<Vec<LoaderVersion>> {
    let url = format!("{QUILT_META}/versions/loader/{mc_version}");
    let data: Value = get_json(&url).await.map_err(|e| {
        AppError::msg(format!("Quilt не отдал список загрузчиков для {mc_version}: {e}"))
    })?;
    let mut result = Vec::new();
    if let Some(arr) = data.as_array() {
        for item in arr {
            let version = item
                .get("loader")
                .and_then(|l| l.get("version"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if version.is_empty() {
                continue;
            }
            let stable = !is_prerelease(&version);
            result.push(LoaderVersion { version, stable });
        }
    }
    sort_loader_versions(&mut result);
    Ok(result)
}

async fn forge_xml_versions(mc_version: &str) -> AppResult<Vec<LoaderVersion>> {
    let xml = get_text(&format!("{FORGE_MAVEN}/net/minecraftforge/forge/maven-metadata.xml")).await?;
    let prefix = format!("{mc_version}-");
    let mut result = Vec::new();
    for full in extract_xml_values(&xml, "version") {
        if let Some(rest) = full.strip_prefix(&prefix) {
            if !rest.is_empty() {
                result.push(LoaderVersion {
                    version: rest.to_string(),
                    stable: !is_prerelease(rest),
                });
            }
        }
    }
    sort_loader_versions(&mut result);
    Ok(result)
}

async fn neoforge_xml_versions(mc_version: &str) -> AppResult<Vec<LoaderVersion>> {
    // NeoForge for 1.20.1 lives under net.neoforged:forge with versions like 1.20.1-47.1.106.
    if mc_version == "1.20.1" {
        let xml = get_text(&format!("{NEOFORGE_MAVEN}/net/neoforged/forge/maven-metadata.xml")).await?;
        let mut result = Vec::new();
        for full in extract_xml_values(&xml, "version") {
            if full.starts_with("1.20.1-") {
                result.push(LoaderVersion {
                    version: full.clone(),
                    stable: !is_prerelease(&full),
                });
            }
        }
        sort_loader_versions(&mut result);
        return Ok(result);
    }

    let prefix = if let Some(rest) = mc_version.strip_prefix("1.") {
        let mut parts = rest.split('.');
        let major = parts.next().unwrap_or("0");
        let minor = parts.next().unwrap_or("0");
        format!("{major}.{minor}.")
    } else {
        format!("{mc_version}.")
    };

    let xml = get_text(&format!("{NEOFORGE_MAVEN}/net/neoforged/neoforge/maven-metadata.xml")).await?;
    let mut result = Vec::new();
    for version in extract_xml_values(&xml, "version") {
        if version.starts_with(&prefix) {
            result.push(LoaderVersion {
                stable: !is_prerelease(&version),
                version,
            });
        }
    }
    sort_loader_versions(&mut result);
    Ok(result)
}

pub async fn get_loader_versions(
    _paths: &Paths,
    mc_version: &str,
    loader: &str,
) -> AppResult<Vec<LoaderVersion>> {
    match loader {
        "vanilla" => Ok(Vec::new()),
        "fabric" => fabric_versions(mc_version).await,
        "quilt" => quilt_versions(mc_version).await,
        "forge" => forge_xml_versions(mc_version).await,
        "neoforge" => neoforge_xml_versions(mc_version).await,
        other => Err(AppError::msg(format!("Неизвестный загрузчик: {other}"))),
    }
}

pub fn forge_installer_url(mc_version: &str, loader_version: &str) -> String {
    let full = format!("{mc_version}-{loader_version}");
    format!(
        "{FORGE_MAVEN}/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"
    )
}

pub fn neoforge_installer_url(loader_version: &str) -> String {
    let normalized = if loader_version.starts_with("47.1.") {
        format!("1.20.1-{loader_version}")
    } else {
        loader_version.to_string()
    };
    if normalized.starts_with("1.20.1-") {
        format!(
            "{NEOFORGE_MAVEN}/net/neoforged/forge/{normalized}/forge-{normalized}-installer.jar"
        )
    } else {
        format!(
            "{NEOFORGE_MAVEN}/net/neoforged/neoforge/{normalized}/neoforge-{normalized}-installer.jar"
        )
    }
}

fn write_profile_json(paths: &Paths, id: &str, profile: &Value) -> AppResult<()> {
    let id = safe_id(id)?;
    let file = paths.version_json(&id);
    let text = serde_json::to_string_pretty(profile)?;
    atomic_write_bytes(&file, text.as_bytes())
}

/// Creates the version profile for Fabric or Quilt inside shared/versions and returns its version id.
pub async fn install_fabric_like_profile(
    paths: &Paths,
    mc_version: &str,
    loader: &str,
    loader_version: &str,
    progress: &Progress,
) -> AppResult<String> {
    let mc_version = safe_id(mc_version)?;
    let loader_version = safe_id(loader_version)?;
    let (base_url, default_prefix) = match loader {
        "fabric" => (FABRIC_META, "fabric-loader"),
        "quilt" => (QUILT_META, "quilt-loader"),
        _ => return Err(AppError::msg("Профиль поддерживается только для Fabric и Quilt")),
    };
    let label = if loader == "fabric" { "Fabric" } else { "Quilt" };
    progress.stage(
        "loader",
        &format!("Подготовка {label} {loader_version} для {mc_version}…"),
        0,
    );
    let url = format!("{base_url}/versions/loader/{mc_version}/{loader_version}/profile/json");
    let mut profile: Value = get_json(&url).await.map_err(|e| {
        AppError::msg(format!(
            "{label} {loader_version} недоступен для Minecraft {mc_version}: {e}"
        ))
    })?;
    let id = safe_id(
        profile
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&format!("{default_prefix}-{loader_version}-{mc_version}")),
    )?;
    if profile.get("id").is_none() {
        profile["id"] = Value::String(id.clone());
    }
    if profile.get("inheritsFrom").is_none() {
        profile["inheritsFrom"] = Value::String(mc_version.clone());
    }
    if profile.get("type").is_none() {
        profile["type"] = Value::String("release".to_string());
    }
    write_profile_json(paths, &id, &profile)?;
    Ok(id)
}

/// Searches shared/versions for an installed loader profile created by a Forge/NeoForge installer.
pub fn find_installed_loader_version(
    paths: &Paths,
    mc_version: &str,
    loader: &str,
    loader_version: &str,
) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    if loader == "forge" {
        candidates.push(format!("{mc_version}-forge-{loader_version}"));
    } else {
        candidates.push(format!("neoforge-{loader_version}"));
        candidates.push(format!("{mc_version}-neoforge-{loader_version}"));
        if mc_version == "1.20.1" {
            let short = loader_version.strip_prefix("1.20.1-").unwrap_or(loader_version);
            candidates.push(format!("1.20.1-forge-{short}"));
            candidates.push(format!("1.20.1-forge-{loader_version}"));
        }
    }
    for id in &candidates {
        if paths.version_json(id).exists() {
            return Some(id.clone());
        }
    }
    // Installers pick their own folder naming across versions; scan for the matching profile.
    let versions_dir = paths.versions_dir();
    let mut best: Option<(std::time::SystemTime, String)> = None;
    if let Ok(entries) = std::fs::read_dir(&versions_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let file = path.join(format!("{name}.json"));
            let Ok(meta) = std::fs::metadata(&file) else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Ok(json) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let id = json.get("id").and_then(|v| v.as_str()).unwrap_or(name);
            let inherits = json.get("inheritsFrom").and_then(|v| v.as_str()).unwrap_or("");
            let lower = id.to_ascii_lowercase();
            let matches_loader = if loader == "neoforge" {
                (lower.contains("neoforge") && !lower.contains("forge-loader"))
                    || (mc_version == "1.20.1" && lower.starts_with("1.20.1-forge-"))
            } else {
                lower.contains("forge") && !lower.contains("neoforge")
            };
            if !matches_loader || (!inherits.is_empty() && inherits != mc_version) {
                continue;
            }
            if !loader_version.is_empty() {
                let normalized = loader_version.to_ascii_lowercase();
                let id_lower = id.to_ascii_lowercase();
                if !id_lower.contains(&normalized) {
                    // Fall back to checking if the loader version is a suffix of the folder id.
                    let short = normalized.rsplit('-').next().unwrap_or(&normalized);
                    if !id_lower.ends_with(short) {
                        continue;
                    }
                }
            }
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                best = Some((modified, id.to_string()));
            }
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(windows)]
fn hide_console(cmd: &mut tokio::process::Command) {
    cmd.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut tokio::process::Command) {}

#[derive(Clone, Debug)]
pub struct InstallerLibJob {
    pub url: String,
    pub dest: PathBuf,
    pub size: Option<u64>,
    pub sha1: Option<String>,
    pub label: String,
}

fn collect_lib_jobs_from_json(
    paths: &Paths,
    json: &Value,
    jobs: &mut Vec<InstallerLibJob>,
    seen: &mut HashSet<PathBuf>,
) {
    let arrays = [
        json.get("libraries").and_then(|v| v.as_array()),
        json.get("versionInfo")
            .and_then(|v| v.get("libraries"))
            .and_then(|v| v.as_array()),
    ];
    let lib_root = paths.libraries_dir();
    for arr in arrays.into_iter().flatten() {
        for lib in arr {
            let name = lib.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let Some(art) = lib.get("downloads").and_then(|d| d.get("artifact")) else {
                continue;
            };
            let raw_url = art.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw_url.is_empty() || !raw_url.starts_with("https://") {
                continue;
            }
            let raw_path = art.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw_path.is_empty() || raw_path.contains(':') {
                continue;
            }
            let Ok(dest) = paths.safe_relative(&lib_root, &raw_path.replace('\\', "/")) else {
                continue;
            };
            if !seen.insert(dest.clone()) {
                continue;
            }
            let size = art.get("size").and_then(|v| v.as_u64()).filter(|&s| s > 0);
            let sha1 = art
                .get("sha1")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(|s| s.to_string());
            jobs.push(InstallerLibJob {
                url: raw_url.to_string(),
                dest,
                size,
                sha1,
                label: if name.is_empty() {
                    raw_path.to_string()
                } else {
                    name.to_string()
                },
            });
        }
    }
}

/// Extracts downloadable library metadata from a Forge/NeoForge installer JAR so Helios can
/// pre-fetch them with modern TLS and retries before invoking ancient Java 8 runtimes.
pub fn extract_installer_library_jobs(paths: &Paths, installer_jar: &Path) -> Vec<InstallerLibJob> {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(installer_jar) else {
        return Vec::new();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return Vec::new();
    };
    let mut jobs = Vec::new();
    let mut seen = HashSet::new();
    for entry_name in ["install_profile.json", "version.json"] {
        let Ok(entry) = archive.by_name(entry_name) else {
            continue;
        };
        let mut text = String::new();
        if entry.take(8 * 1024 * 1024).read_to_string(&mut text).is_err() {
            continue;
        }
        if let Ok(json) = serde_json::from_str::<Value>(&text) {
            collect_lib_jobs_from_json(paths, &json, &mut jobs, &mut seen);
        }
    }
    jobs
}

/// Runs a Forge/NeoForge installer in headless client mode into the shared directory.
pub async fn run_installer(
    java_exe: &Path,
    installer_jar: &Path,
    shared_dir: &Path,
    label: &str,
    progress: &Progress,
) -> AppResult<()> {
    std::fs::create_dir_all(shared_dir)?;
    let profiles = shared_dir.join("launcher_profiles.json");
    if !profiles.exists() {
        std::fs::write(&profiles, "{\"profiles\":{},\"selectedProfile\":\"\",\"version\":3}")?;
    }
    let mut last_err = String::new();
    for attempt in 1..=2 {
        progress.stage(
            "loader",
            &if attempt == 1 {
                format!("Установка {label} (это может занять пару минут)…")
            } else {
                format!("Повторная попытка установки {label}…")
            },
            0,
        );
        let mut cmd = tokio::process::Command::new(java_exe);
        cmd.arg("-Djava.awt.headless=true")
            .arg("-Djava.net.preferIPv4Stack=true")
            .arg("-Dsun.net.client.defaultConnectTimeout=15000")
            .arg("-Dsun.net.client.defaultReadTimeout=30000")
            .arg("-jar")
            .arg(installer_jar)
            .arg("--installClient")
            .arg(shared_dir)
            .current_dir(shared_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        hide_console(&mut cmd);
        let output = tokio::time::timeout(std::time::Duration::from_secs(600), cmd.output())
            .await
            .map_err(|_| AppError::msg(format!("Установщик {label} превысил лимит ожидания (10 мин)")))?
            .map_err(|e| AppError::msg(format!("Не удалось запустить установщик {label}: {e}")))?;
        if output.status.success() {
            return Ok(());
        }
        let mut text = String::from_utf8_lossy(&output.stdout).to_string();
        text.push('\n');
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        let lower = text.to_ascii_lowercase();
        let transient_net = lower.contains("sockettimeoutexception")
            || lower.contains("read timed out")
            || lower.contains("failed to establish connection")
            || lower.contains("failed to download");
        let tail: String = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .rev()
            .take(14)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        last_err = format!(
            "Установщик {label} завершился с ошибкой (код {:?}).\n{}",
            output.status.code(),
            tail
        );
        if !transient_net || attempt == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    Err(AppError::msg(last_err))
}

pub fn installer_jar_path(paths: &Paths, filename: &str) -> PathBuf {
    paths.installer_cache_dir().join(filename)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_installer_libraries_from_json() {
        let base = std::env::temp_dir().join(format!("helios-forge-lib-{}", uuid::Uuid::new_v4()));
        let paths = Paths::new(base.clone());
        let json: Value = serde_json::from_str(
            r#"{
              "libraries": [
                {
                  "name": "net.minecraft:launchwrapper:1.12",
                  "downloads": {
                    "artifact": {
                      "path": "net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar",
                      "url": "https://libraries.minecraft.net/net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar",
                      "sha1": "111e7bea9c968cdb3d06ef4632bf7ff0824d0f36",
                      "size": 32999
                    }
                  }
                },
                {
                  "name": "net.minecraftforge:forge:1.12.2-14.23.5.2864",
                  "downloads": {
                    "artifact": {
                      "path": "net/minecraftforge/forge/1.12.2-14.23.5.2864/forge-1.12.2-14.23.5.2864.jar",
                      "url": ""
                    }
                  }
                }
              ]
            }"#,
        )
        .unwrap();
        let mut jobs = Vec::new();
        let mut seen = HashSet::new();
        collect_lib_jobs_from_json(&paths, &json, &mut jobs, &mut seen);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].label, "net.minecraft:launchwrapper:1.12");
        assert_eq!(jobs[0].size, Some(32999));
        let _ = std::fs::remove_dir_all(&base);
    }
}
