use crate::core::error::{AppError, AppResult};
use crate::core::http::{download_verified, get_json, HashKind};
use crate::core::paths::{safe_id, Paths};
use crate::core::progress::Progress;
use futures_util::stream::{self, StreamExt};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const RUNTIME_INDEX_URL: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Clone, Debug)]
pub struct JavaRuntime {
    pub home: PathBuf,
    pub java_exe: PathBuf,
    pub component: String,
    pub major: u32,
}

fn platform_key() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "windows-arm64"
    } else {
        "windows-x64"
    }
}

pub fn runtime_java_exe(paths: &Paths, component: &str) -> PathBuf {
    paths.runtime_dir(component).join("bin").join("java.exe")
}

pub fn runtime_ready(paths: &Paths, component: &str) -> bool {
    paths.runtime_dir(component).join(".ready").exists()
        && runtime_java_exe(paths, component).exists()
}

/// Downloads the official Mojang Java runtime for the required component, verifying every file by SHA1.
pub async fn ensure_java(paths: &Paths, component: &str, major: u32, progress: &Progress) -> AppResult<JavaRuntime> {
    let component = safe_id(component)?;
    let component = component.as_str();
    let runtime_dir = paths.runtime_dir(component);
    if runtime_ready(paths, component) {
        return Ok(JavaRuntime {
            home: runtime_dir.clone(),
            java_exe: runtime_java_exe(paths, component),
            component: component.to_string(),
            major,
        });
    }

    progress.stage("java", &format!("Поиск Java {major} в каталоге Mojang…"), 0);
    let index: Value = get_json(RUNTIME_INDEX_URL).await.map_err(|e| {
        AppError::msg(format!("Не удалось получить каталог Java runtime: {e}"))
    })?;
    let platform = index
        .get(platform_key())
        .ok_or_else(|| AppError::msg(format!("В каталоге Java нет платформы {}", platform_key())))?;
    let entry = platform
        .get(component)
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| AppError::msg(format!("Компонент Java «{component}» недоступен для Windows x64")))?;
    let manifest_url = entry
        .get("manifest")
        .and_then(|m| m.get("url"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| AppError::msg("В каталоге Java нет ссылки на манифест компонента"))?;
    let version_name = entry
        .get("version")
        .and_then(|v| v.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or(component);

    let manifest: Value = get_json(manifest_url).await?;
    let files = manifest
        .get("files")
        .and_then(|f| f.as_object())
        .ok_or_else(|| AppError::msg("Пустой манифест Java runtime"))?;

    struct Task {
        rel: String,
        url: String,
        sha1: String,
        size: u64,
    }
    let mut tasks = Vec::new();
    let mut total: u64 = 0;
    for (rel, meta) in files {
        let kind = meta.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if kind != "file" {
            continue;
        }
        if let Some(raw) = meta.get("downloads").and_then(|d| d.get("raw")) {
            let url = raw.get("url").and_then(|u| u.as_str()).unwrap_or("");
            if url.is_empty() {
                continue;
            }
            let size = raw.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
            let sha1 = raw.get("sha1").and_then(|s| s.as_str()).unwrap_or("").to_string();
            tasks.push(Task {
                rel: rel.clone(),
                url: url.to_string(),
                sha1,
                size,
            });
            total = total.saturating_add(size);
        }
    }
    if tasks.is_empty() {
        return Err(AppError::msg("В манифесте Java runtime не найдено файлов"));
    }

    progress.stage(
        "java",
        &format!("Скачивание Java {major} ({version_name})…"),
        total,
    );
    tokio::fs::create_dir_all(&runtime_dir).await?;
    let first_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let root = runtime_dir.clone();
    stream::iter(tasks.into_iter())
        .for_each_concurrent(24, |task| {
            let progress = progress.clone();
            let first_error = first_error.clone();
            let root = root.clone();
            async move {
                let dest = match paths.safe_relative(&root, &task.rel) {
                    Ok(p) => p,
                    Err(e) => {
                        if let Ok(mut slot) = first_error.lock() {
                            if slot.is_none() {
                                *slot = Some(format!("{}: {e}", task.rel));
                            }
                        }
                        return;
                    }
                };
                let hash = if task.sha1.is_empty() { None } else { Some((task.sha1.as_str(), HashKind::Sha1)) };
                let size = if task.size > 0 { Some(task.size) } else { None };
                match download_verified(&task.url, &dest, size, hash).await {
                    Ok(()) => progress.advance(task.size),
                    Err(e) => {
                        if let Ok(mut slot) = first_error.lock() {
                            if slot.is_none() {
                                *slot = Some(format!("{}: {e}", dest.display()));
                            }
                        }
                    }
                }
            }
        })
        .await;

    if let Some(err) = first_error.lock().ok().and_then(|g| g.clone()) {
        return Err(AppError::msg(format!("Не удалось скачать Java runtime: {err}")));
    }
    let java_exe = runtime_java_exe(paths, component);
    if !java_exe.exists() {
        return Err(AppError::msg("Java runtime скачан, но bin/java.exe не найден"));
    }
    tokio::fs::write(runtime_dir.join(".ready"), format!("{component} {version_name}")).await?;
    Ok(JavaRuntime {
        home: runtime_dir,
        java_exe,
        component: component.to_string(),
        major,
    })
}

/// Uses the user's Java when configured, otherwise the official Mojang runtime.
pub async fn resolve_java(
    paths: &Paths,
    custom_java: Option<&str>,
    component: &str,
    major: u32,
    progress: &Progress,
) -> AppResult<JavaRuntime> {
    if let Some(custom) = custom_java.map(str::trim).filter(|s| !s.is_empty()) {
        let mut path = PathBuf::from(custom);
        if path.is_dir() {
            path = path.join("bin").join("java.exe");
        }
        if path.exists() {
            let home = path
                .parent()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| paths.runtime_dir(component));
            return Ok(JavaRuntime {
                home,
                java_exe: path,
                component: component.to_string(),
                major,
            });
        }
    }
    ensure_java(paths, component, major, progress).await
}
