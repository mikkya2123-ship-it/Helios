use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, read_response_bytes_limited};
use crate::core::models::LAUNCHER_VERSION;
use crate::core::paths::{sanitize_filename, Paths};
use crate::core::progress::Progress;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

pub const DEFAULT_UPDATE_REPO: &str = "mikkya2123-ship-it/Helios-Releases";
const MAX_RELEASE_JSON_BYTES: usize = 2 * 1024 * 1024;
const MAX_INSTALLER_BYTES: u64 = 250 * 1024 * 1024;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub configured: bool,
    pub is_default_repo: bool,
    pub repo: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub release_name: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub html_url: Option<String>,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub asset_sha256: Option<String>,
}

pub fn validate_repo(raw: &str) -> AppResult<String> {
    let trimmed = raw
        .trim()
        .strip_prefix("https://github.com/")
        .unwrap_or(raw.trim())
        .trim_end_matches('/')
        .trim_end_matches(".git");
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let Some((owner, name)) = trimmed.split_once('/') else {
        return Err(AppError::msg(
            "Укажите репозиторий в формате owner/repo (например, mikkya2123-ship-it/Helios-Releases)",
        ));
    };
    let ok_seg = |s: &str| {
        !s.is_empty()
            && s.len() <= 80
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    if !ok_seg(owner) || !ok_seg(name) || name.contains('/') {
        return Err(AppError::msg("Некорректное имя GitHub-репозитория"));
    }
    Ok(format!("{owner}/{name}"))
}

pub fn effective_repo(configured_repo: &str) -> AppResult<(String, bool)> {
    if !configured_repo.trim().is_empty() {
        let cleaned = validate_repo(configured_repo)?;
        if !cleaned.is_empty() {
            return Ok((cleaned, false));
        }
    }
    if let Ok(env_repo) = std::env::var("HELIOS_UPDATE_REPO") {
        let cleaned = validate_repo(&env_repo)?;
        if !cleaned.is_empty() {
            return Ok((cleaned, false));
        }
    }
    Ok((DEFAULT_UPDATE_REPO.to_string(), true))
}

fn parse_version_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let s = raw.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_version_tuple(current), parse_version_tuple(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn is_github_https_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    matches!(
        host.as_str(),
        "github.com" | "objects.githubusercontent.com" | "release-assets.githubusercontent.com"
    )
}

fn parse_sha256_digest(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    let hex_part = s
        .strip_prefix("sha256:")
        .or_else(|| s.strip_prefix("SHA256:"))
        .unwrap_or(s);
    if hex_part.len() == 64 && hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex_part.to_ascii_lowercase())
    } else {
        None
    }
}

pub async fn check_for_updates(configured_repo: &str) -> AppResult<UpdateCheckResult> {
    let (repo, is_default_repo) = effective_repo(configured_repo)?;

    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| AppError::msg("Не удалось проверить обновления: нет связи с GitHub"))?;

    if resp.status().as_u16() == 404 {
        return Err(AppError::msg(format!(
            "В репозитории {repo} пока нет опубликованных релизов (или он приватный)"
        )));
    }
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "GitHub вернул ошибку HTTP {} при проверке обновлений",
            resp.status().as_u16()
        )));
    }
    let bytes = read_response_bytes_limited(resp, MAX_RELEASE_JSON_BYTES).await?;
    let json: Value = serde_json::from_slice(&bytes)
        .map_err(|_| AppError::msg("Некорректный ответ GitHub Releases"))?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let latest_clean = tag.trim_start_matches(['v', 'V']).to_string();
    let has_update = !latest_clean.is_empty() && is_newer_version(LAUNCHER_VERSION, &latest_clean);
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| is_github_https_url(u))
        .map(|s| s.to_string());

    let mut asset_url = None;
    let mut asset_name = None;
    let mut asset_size = None;
    let mut asset_sha256 = None;
    if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
        let picked = assets
            .iter()
            .find(|a| {
                a.get("name")
                    .and_then(|n| n.as_str())
                    .map(|n| n.to_ascii_lowercase().ends_with("-setup.exe"))
                    .unwrap_or(false)
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    a.get("name")
                        .and_then(|n| n.as_str())
                        .map(|n| n.to_ascii_lowercase().ends_with(".exe"))
                        .unwrap_or(false)
                })
            });
        if let Some(a) = picked {
            let dl = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if is_github_https_url(dl) {
                asset_url = Some(dl.to_string());
                asset_name = a.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
                asset_size = a.get("size").and_then(|v| v.as_u64());
                asset_sha256 = parse_sha256_digest(a.get("digest").and_then(|v| v.as_str()));
            }
        }
    }

    Ok(UpdateCheckResult {
        configured: true,
        is_default_repo,
        repo,
        current_version: LAUNCHER_VERSION.to_string(),
        latest_version: if latest_clean.is_empty() {
            None
        } else {
            Some(latest_clean)
        },
        has_update,
        release_name: json
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        release_notes: json
            .get("body")
            .and_then(|v| v.as_str())
            .map(|s| s.chars().take(4000).collect()),
        published_at: json
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        html_url,
        asset_url,
        asset_name,
        asset_size,
        asset_sha256,
    })
}

pub async fn download_update_installer(
    paths: &Paths,
    configured_repo: &str,
    progress: &Progress,
) -> AppResult<PathBuf> {
    progress.stage("update", "Проверяем последний релиз…", 0);
    let info = check_for_updates(configured_repo).await?;
    if !info.has_update {
        return Err(AppError::msg("У вас уже установлена последняя версия Helios"));
    }
    let asset_url = info
        .asset_url
        .ok_or_else(|| AppError::msg("В последнем релизе не найден установщик (.exe)"))?;
    if !is_github_https_url(&asset_url) {
        return Err(AppError::msg("Недопустимый адрес загрузки обновления"));
    }
    let raw_name = info
        .asset_name
        .ok_or_else(|| AppError::msg("У файла обновления отсутствует имя"))?;
    let safe_name = sanitize_filename(&raw_name)?;
    if !safe_name.to_ascii_lowercase().ends_with(".exe") {
        return Err(AppError::msg("Файл обновления должен иметь расширение .exe"));
    }
    if let Some(sz) = info.asset_size {
        if sz == 0 || sz > MAX_INSTALLER_BYTES {
            return Err(AppError::msg("Размер установщика вне допустимых границ"));
        }
    }

    let updates_dir = paths.download_cache_dir().join("updates");
    tokio::fs::create_dir_all(&updates_dir).await?;
    let dest = updates_dir.join(&safe_name);
    let tmp = updates_dir.join(format!("{safe_name}.{}.part", Uuid::new_v4().simple()));

    progress.stage(
        "update",
        &format!(
            "Скачиваем Helios {}…",
            info.latest_version.as_deref().unwrap_or("")
        ),
        info.asset_size.unwrap_or(0),
    );

    let resp = client()
        .get(&asset_url)
        .send()
        .await
        .map_err(|_| AppError::msg("Не удалось скачать установщик обновления"))?;
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "Ошибка скачивания установщика (HTTP {})",
            resp.status().as_u16()
        )));
    }
    if !is_github_https_url(resp.url().as_str()) {
        return Err(AppError::msg("Перенаправление на неразрешённый домен заблокировано"));
    }
    let expected_total = info.asset_size.or_else(|| resp.content_length()).unwrap_or(0);
    if expected_total > MAX_INSTALLER_BYTES {
        return Err(AppError::msg("Файл обновления превышает 250 МБ"));
    }
    progress.set_total(expected_total);

    let download_res = async {
        let mut file = tokio::fs::File::create(&tmp).await?;
        let mut hasher = Sha256::new();
        let mut written: u64 = 0;
        let mut magic = [0u8; 2];
        let mut magic_len = 0usize;
        let mut stream = resp.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| AppError::msg(format!("Обрыв загрузки: {e}")))?;
            written = written.saturating_add(bytes.len() as u64);
            if written > MAX_INSTALLER_BYTES {
                return Err(AppError::msg("Файл обновления превышает 250 МБ"));
            }
            if magic_len < 2 {
                let take = (2 - magic_len).min(bytes.len());
                magic[magic_len..magic_len + take].copy_from_slice(&bytes[..take]);
                magic_len += take;
            }
            hasher.update(&bytes);
            file.write_all(&bytes).await?;
            progress.set_current(written);
        }
        file.flush().await?;
        drop(file);

        if magic_len < 2 || &magic != b"MZ" {
            return Err(AppError::msg("Скачанный файл не является установщиком Windows"));
        }
        if let Some(expected_sz) = info.asset_size {
            if expected_sz > 0 && written != expected_sz {
                return Err(AppError::msg("Размер скачанного установщика не совпал с релизом"));
            }
        }
        if let Some(expected_sha) = &info.asset_sha256 {
            let actual_sha = hex::encode(hasher.finalize());
            if !actual_sha.eq_ignore_ascii_case(expected_sha) {
                return Err(AppError::msg("Контрольная сумма SHA-256 установщика не совпала"));
            }
        }
        Ok::<(), AppError>(())
    }
    .await;

    if let Err(e) = download_res {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e);
    }

    tokio::fs::rename(&tmp, &dest)
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            AppError::msg(format!("Не удалось сохранить установщик: {e}"))
        })?;

    progress.done("Установщик скачан, запускаем…");
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_github_repos() {
        assert_eq!(validate_repo("").unwrap(), "");
        assert_eq!(validate_repo("owner/helios").unwrap(), "owner/helios");
        assert_eq!(
            validate_repo("https://github.com/mikkya2123-ship-it/Helios-Releases.git").unwrap(),
            "mikkya2123-ship-it/Helios-Releases"
        );
        assert!(validate_repo("onlyowner").is_err());
        assert!(validate_repo("../evil").is_err());
        assert!(validate_repo("a/b/c").is_err());
    }

    #[test]
    fn falls_back_to_default_releases_repo() {
        let (repo, is_def) = effective_repo("").unwrap();
        assert_eq!(repo, DEFAULT_UPDATE_REPO);
        assert!(is_def);

        let (custom, is_def2) = effective_repo("someone/fork").unwrap();
        assert_eq!(custom, "someone/fork");
        assert!(!is_def2);
    }

    #[test]
    fn compares_semver_cleanly() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.0", "1.0.1"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
    }

    #[test]
    fn validates_sha256_digest_format() {
        let d = "a".repeat(64);
        assert_eq!(
            parse_sha256_digest(Some(&format!("sha256:{d}"))),
            Some(d.clone())
        );
        assert_eq!(parse_sha256_digest(Some("sha256:short")), None);
        assert_eq!(parse_sha256_digest(None), None);
    }
}
