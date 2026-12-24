use crate::core::error::{AppError, AppResult};
use crate::core::http::{download_verified, get_text, HashKind};
use crate::core::java::{resolve_java, JavaRuntime};
use crate::core::launch::{needs_java_native_subdir, rules_allow};
use crate::core::loaders::{
    extract_installer_library_jobs, find_installed_loader_version, forge_installer_url,
    get_loader_versions, install_fabric_like_profile, installer_jar_path, neoforge_installer_url,
    run_installer,
};
use crate::core::models::Instance;
use crate::core::paths::{sanitize_filename, Paths};
use crate::core::progress::Progress;
use crate::core::versions::{
    fetch_asset_index, fetch_base_version, library_artifact, library_native_archive,
    maven_coordinate, resolve_version, write_installed_version, DetailedVersion, ResolvedVersion,
};
use futures_util::stream::{self, StreamExt};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct PreparedInstance {
    pub resolved: ResolvedVersion,
    pub base_version_id: String,
    pub java: JavaRuntime,
}

struct DownloadJob {
    url: String,
    dest: PathBuf,
    size: Option<u64>,
    sha1: Option<String>,
    label: String,
}

struct NativeArchive {
    path: PathBuf,
    exclude: Vec<String>,
}

fn opt_size(size: u64) -> Option<u64> {
    if size > 0 {
        Some(size)
    } else {
        None
    }
}

fn opt_hash(hash: &str) -> Option<String> {
    let trimmed = hash.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

async fn download_many(
    stage: &str,
    label: &str,
    mut jobs: Vec<DownloadJob>,
    concurrency: usize,
    progress: &Progress,
) -> AppResult<()> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    jobs.retain(|job| seen.insert(job.dest.clone()));
    let total: u64 = jobs.iter().fold(0u64, |acc, j| acc.saturating_add(j.size.unwrap_or(1)));
    progress.stage(stage, label, total);
    if jobs.is_empty() {
        return Ok(());
    }
    let mut stream = stream::iter(jobs)
        .map(|job| {
            async move {
                let hash = job.sha1.as_deref().map(|h| (h, HashKind::Sha1));
                let result = download_verified(&job.url, &job.dest, job.size, hash)
                    .await
                    .map_err(|e| AppError::msg(format!("{}: {e}", job.label)));
                (job.size.unwrap_or(1), result)
            }
        })
        .buffer_unordered(concurrency.max(1));
    while let Some((amount, result)) = stream.next().await {
        result?;
        progress.advance(amount);
    }
    Ok(())
}

fn extract_natives(
    paths: &Paths,
    version_id: &str,
    archives: &[NativeArchive],
    new_layout: bool,
    progress: &Progress,
) -> AppResult<()> {
    let root = paths.natives_dir(version_id);
    let marker = root.join(".helios-natives");
    let mut sig = String::new();
    for a in archives {
        let len = std::fs::metadata(&a.path).map(|m| m.len()).unwrap_or(0);
        sig.push_str(&format!(
            "{}|{len}|{new_layout}\n",
            a.path.file_name().and_then(|s| s.to_str()).unwrap_or("")
        ));
    }
    if marker.exists() {
        if let Ok(existing) = std::fs::read_to_string(&marker) {
            if existing == sig {
                return Ok(());
            }
        }
    }
    if root.exists() {
        if std::fs::remove_dir_all(&root).is_err() && marker.exists() {
            return Ok(());
        }
    }
    let target = if new_layout {
        let java_dir = root.join("java");
        std::fs::create_dir_all(&java_dir)?;
        std::fs::create_dir_all(root.join("jna"))?;
        std::fs::create_dir_all(root.join("lwjgl"))?;
        std::fs::create_dir_all(root.join("netty"))?;
        java_dir
    } else {
        std::fs::create_dir_all(&root)?;
        root.clone()
    };

    const MAX_NATIVE_ENTRIES: usize = 4096;
    const MAX_NATIVE_FILE_BYTES: u64 = 128 * 1024 * 1024;
    const MAX_NATIVE_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
    let mut total_written: u64 = 0;

    progress.stage("natives", "Распаковка нативных библиотек…", 0);
    for archive_info in archives {
        if !archive_info.path.exists() {
            return Err(AppError::msg(format!(
                "Нативный архив не найден: {}",
                archive_info.path.display()
            )));
        }
        let file = std::fs::File::open(&archive_info.path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        if archive.len() > MAX_NATIVE_ENTRIES {
            return Err(AppError::msg("Нативный архив содержит слишком много файлов"));
        }
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if entry.is_dir() || entry.is_symlink() {
                continue;
            }
            let raw_name = entry.name().replace('\\', "/");
            if raw_name.starts_with("META-INF/") || raw_name == "META-INF" {
                continue;
            }
            if archive_info
                .exclude
                .iter()
                .any(|prefix| raw_name.starts_with(prefix))
            {
                continue;
            }
            let Some(enclosed) = entry.enclosed_name() else {
                continue;
            };
            let dest = paths.safe_relative(&target, &enclosed.to_string_lossy())?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&dest)?;
            let mut limited = std::io::Read::take(entry, MAX_NATIVE_FILE_BYTES + 1);
            let copied = std::io::copy(&mut limited, &mut out)?;
            if copied > MAX_NATIVE_FILE_BYTES {
                drop(out);
                let _ = std::fs::remove_file(&dest);
                return Err(AppError::msg("Файл внутри нативного архива превышает допустимый размер"));
            }
            total_written = total_written.saturating_add(copied);
            if total_written > MAX_NATIVE_TOTAL_BYTES {
                return Err(AppError::msg("Нативные библиотеки превышают допустимый общий размер"));
            }
        }
    }
    let _ = std::fs::write(&marker, sig);
    Ok(())
}

async fn ensure_assets(
    paths: &Paths,
    resolved: &ResolvedVersion,
    game_dir: &Path,
    progress: &Progress,
) -> AppResult<()> {
    let Some(index_ref) = &resolved.asset_index else {
        return Ok(());
    };
    let index = fetch_asset_index(paths, index_ref).await?;
    let objects_dir = paths.asset_objects_dir();
    let mut jobs = Vec::with_capacity(index.objects.len());
    for obj in index.objects.values() {
        if obj.hash.len() != 40 || !obj.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let prefix = &obj.hash[..2];
        jobs.push(DownloadJob {
            url: format!("https://resources.download.minecraft.net/{prefix}/{}", obj.hash),
            dest: objects_dir.join(prefix).join(&obj.hash),
            size: opt_size(obj.size),
            sha1: Some(obj.hash.clone()),
            label: format!("Ресурс {}", &obj.hash[..8]),
        });
    }
    download_many(
        "assets",
        &format!("Проверка ресурсов Minecraft («{}»)…", index_ref.id),
        jobs,
        32,
        progress,
    )
    .await?;

    progress.stage("assets", "Подготовка виртуальных ресурсов…", 0);
    for (key, obj) in &index.objects {
        if obj.hash.len() != 40 || !obj.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let prefix = &obj.hash[..2];
        let source = objects_dir.join(prefix).join(&obj.hash);
        if index.is_virtual {
            let dest = paths.safe_relative(
                &paths.assets_dir().join("virtual").join(&index_ref.id),
                key,
            )?;
            copy_if_missing(&source, &dest).await?;
        }
        if index.map_to_resources {
            let dest = paths.safe_relative(&game_dir.join("resources"), key)?;
            copy_if_missing(&source, &dest).await?;
        }
    }
    Ok(())
}

async fn copy_if_missing(source: &Path, dest: &Path) -> AppResult<()> {
    if let (Ok(src_meta), Ok(dst_meta)) = (tokio::fs::metadata(source).await, tokio::fs::metadata(dest).await) {
        if src_meta.len() == dst_meta.len() {
            return Ok(());
        }
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::copy(source, dest).await?;
    Ok(())
}

async fn ensure_resolved_files(
    paths: &Paths,
    resolved: &ResolvedVersion,
    _java: &JavaRuntime,
    progress: &Progress,
    game_dir: &Path,
    skip_client_id: Option<&str>,
    skip_assets_id: Option<&str>,
) -> AppResult<()> {
    // Client jar
    let client = resolved
        .client
        .as_ref()
        .filter(|c| !c.url.is_empty())
        .ok_or_else(|| {
            AppError::msg(format!(
                "В описании версии {} нет ссылки на клиент Minecraft",
                resolved.id
            ))
        })?;
    if skip_client_id != Some(resolved.jar_version_id.as_str()) {
        let client_path = paths.client_jar(&resolved.jar_version_id);
        let client_size = opt_size(client.size);
        let client_sha1 = opt_hash(&client.sha1);
        progress.stage(
            "client",
            &format!("Скачивание клиента Minecraft {}…", resolved.jar_version_id),
            client.size,
        );
        download_verified(
            &client.url,
            &client_path,
            client_size,
            client_sha1.as_deref().map(|h| (h, HashKind::Sha1)),
        )
        .await
        .map_err(|e| AppError::msg(format!("Не удалось скачать клиент Minecraft: {e}")))?;
        progress.advance(client.size);
    }

    // Libraries and native archives
    let features: HashMap<String, bool> = HashMap::new();
    let mut jobs: Vec<DownloadJob> = Vec::new();
    let mut native_archives: Vec<NativeArchive> = Vec::new();
    for lib in &resolved.libraries {
        if !rules_allow(&lib.rules, &features) {
            continue;
        }
        if let Some(artifact) = library_artifact(lib) {
            let rel = artifact
                .path
                .clone()
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| maven_coordinate(&lib.name).0);
            if !rel.contains(':') && !artifact.url.is_empty() {
                let dest = paths.safe_relative(&paths.libraries_dir(), &rel.replace('\\', "/"))?;
                jobs.push(DownloadJob {
                    url: artifact.url.clone(),
                    dest,
                    size: opt_size(artifact.size),
                    sha1: opt_hash(&artifact.sha1),
                    label: format!("Библиотека {}", lib.name),
                });
            }
        }
        if let Some(native) = library_native_archive(lib) {
            let rel = native
                .path
                .clone()
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| maven_coordinate(&lib.name).0);
            if !rel.contains(':') && !native.url.is_empty() {
                let dest = paths.safe_relative(&paths.libraries_dir(), &rel.replace('\\', "/"))?;
                jobs.push(DownloadJob {
                    url: native.url.clone(),
                    dest: dest.clone(),
                    size: opt_size(native.size),
                    sha1: opt_hash(&native.sha1),
                    label: format!("Нативная библиотека {}", lib.name),
                });
                native_archives.push(NativeArchive {
                    path: dest,
                    exclude: lib
                        .extract
                        .as_ref()
                        .map(|e| e.exclude.clone())
                        .unwrap_or_default(),
                });
            }
        }
    }
    download_many(
        "libraries",
        "Проверка библиотек и нативных модулей…",
        jobs,
        24,
        progress,
    )
    .await?;
    extract_natives(
        paths,
        &resolved.id,
        &native_archives,
        needs_java_native_subdir(resolved),
        progress,
    )?;

    // Assets
    let current_asset_id = resolved.asset_index.as_ref().map(|i| i.id.as_str());
    if skip_assets_id.is_none() || current_asset_id != skip_assets_id {
        ensure_assets(paths, resolved, game_dir, progress).await?;
    }

    // Logging configuration
    if let Some(logging) = &resolved.logging {
        if let Some(client_log) = &logging.client {
            if !client_log.file.url.is_empty() {
                let raw_name = client_log
                    .file
                    .url
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty() && !s.contains('?'))
                    .unwrap_or("client-logging.xml");
                let filename = sanitize_filename(raw_name)?;
                let dest = paths.assets_dir().join("log_configs").join(&filename);
                let size = opt_size(client_log.file.size);
                let sha1 = opt_hash(&client_log.file.sha1);
                download_verified(
                    &client_log.file.url,
                    &dest,
                    size,
                    sha1.as_deref().map(|h| (h, HashKind::Sha1)),
                )
                .await
                .map_err(|e| AppError::msg(format!("Не удалось скачать конфигурацию логирования: {e}")))?;
            }
        }
    }

    Ok(())
}

fn loader_label(loader: &str) -> &'static str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "Vanilla",
    }
}

async fn fetch_sha1_text(url: &str) -> Option<String> {
    let text = get_text(&format!("{url}.sha1")).await.ok()?;
    let value = text.split_whitespace().next()?.trim().to_string();
    if value.len() == 40 && value.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(value)
    } else {
        None
    }
}

async fn ensure_loader_profile(
    paths: &Paths,
    instance: &mut Instance,
    java: &JavaRuntime,
    progress: &Progress,
) -> AppResult<()> {
    let loader = instance.loader.clone();
    if loader == "vanilla" {
        instance.resolved_version_id = None;
        return Ok(());
    }
    let mc = instance.version_id.clone();

    if instance
        .loader_version
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        let versions = get_loader_versions(paths, &mc, &loader).await?;
        let first = versions.first().ok_or_else(|| {
            AppError::msg(format!(
                "Для Minecraft {mc} пока нет доступных сборок {}",
                loader_label(&loader)
            ))
        })?;
        instance.loader_version = Some(first.version.clone());
    }
    let loader_version = instance.loader_version.clone().unwrap_or_default();
    let label = loader_label(&loader);

    // Already installed?
    if let Some(id) = instance.resolved_version_id.clone() {
        if paths.version_json(&id).exists() {
            return Ok(());
        }
    }
    match loader.as_str() {
        "fabric" => {
            let expected = format!("fabric-loader-{loader_version}-{mc}");
            if paths.version_json(&expected).exists() {
                instance.resolved_version_id = Some(expected);
                return Ok(());
            }
        }
        "quilt" => {
            let expected = format!("quilt-loader-{loader_version}-{mc}");
            if paths.version_json(&expected).exists() {
                instance.resolved_version_id = Some(expected);
                return Ok(());
            }
        }
        _ => {
            if let Some(found) = find_installed_loader_version(paths, &mc, &loader, &loader_version) {
                instance.resolved_version_id = Some(found);
                return Ok(());
            }
        }
    }

    match loader.as_str() {
        "fabric" | "quilt" => {
            let id = install_fabric_like_profile(paths, &mc, &loader, &loader_version, progress).await?;
            instance.resolved_version_id = Some(id);
        }
        "forge" | "neoforge" => {
            let (url, raw_filename) = if loader == "forge" {
                (
                    forge_installer_url(&mc, &loader_version),
                    format!("forge-{mc}-{loader_version}-installer.jar"),
                )
            } else {
                let url = neoforge_installer_url(&loader_version);
                let filename = url
                    .rsplit('/')
                    .next()
                    .unwrap_or("neoforge-installer.jar")
                    .to_string();
                (url, filename)
            };
            let filename = sanitize_filename(&raw_filename)?;
            let jar = installer_jar_path(paths, &filename);
            progress.stage("loader", &format!("Скачивание установщика {label}…"), 0);
            let sha1 = fetch_sha1_text(&url).await;
            let Some(sha1_val) = sha1.filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())) else {
                return Err(AppError::msg(format!(
                    "Не удалось получить SHA-1 установщика {label} {loader_version}. Повторите попытку позже."
                )));
            };
            download_verified(&url, &jar, None, Some((&sha1_val, HashKind::Sha1))).await.map_err(|e| {
                AppError::msg(format!(
                    "Не удалось скачать установщик {label} {loader_version}: {e}"
                ))
            })?;
            // Pre-fetch installer libraries with reqwest (modern TLS + retries) so legacy Java 8
            // inside Forge 1.12.2 doesn't time out during SSL handshakes.
            let jar_clone = jar.clone();
            let paths_clone = paths.clone();
            let lib_jobs = tokio::task::spawn_blocking(move || {
                extract_installer_library_jobs(&paths_clone, &jar_clone)
            })
            .await
            .unwrap_or_default();
            if !lib_jobs.is_empty() {
                let total_bytes: u64 = lib_jobs.iter().fold(0u64, |acc, j| acc.saturating_add(j.size.unwrap_or(1)));
                progress.stage(
                    "loader",
                    &format!("Предзагрузка библиотек {label} ({})…", lib_jobs.len()),
                    total_bytes,
                );
                let mut prefetch = stream::iter(lib_jobs)
                    .map(|job| async move {
                        let hash = job.sha1.as_deref().map(|h| (h, HashKind::Sha1));
                        let _ = download_verified(&job.url, &job.dest, job.size, hash).await;
                        job.size.unwrap_or(1)
                    })
                    .buffer_unordered(12);
                while let Some(amount) = prefetch.next().await {
                    progress.advance(amount);
                }
            }
            run_installer(
                &java.java_exe,
                &jar,
                &paths.shared_dir(),
                &format!("{label} {loader_version}"),
                progress,
            )
            .await?;
            let found = find_installed_loader_version(paths, &mc, &loader, &loader_version);
            let id = found.ok_or_else(|| {
                AppError::msg(format!(
                    "Установщик {label} завершился, но профиль версии не найден в {}",
                    paths.versions_dir().display()
                ))
            })?;
            instance.resolved_version_id = Some(id);
        }
        other => return Err(AppError::msg(format!("Неизвестный загрузчик: {other}"))),
    }
    Ok(())
}

fn ensure_base_json(paths: &Paths, base: &DetailedVersion) -> AppResult<()> {
    if !paths.version_json(&base.id).exists() {
        write_installed_version(paths, &base.id, base)?;
    }
    Ok(())
}

/// Resolves metadata, installs the selected loader, downloads every missing verified file and Java runtime.
pub async fn prepare_instance(
    paths: &Paths,
    instance: &mut Instance,
    java_path: Option<&str>,
    progress: &Progress,
) -> AppResult<PreparedInstance> {
    progress.stage("manifest", "Получение описания версии…", 0);
    let base_json = fetch_base_version(paths, &instance.version_id).await?;
    ensure_base_json(paths, &base_json)?;
    let base_resolved = resolve_version(paths, &instance.version_id).await?;
    let mut java = resolve_java(
        paths,
        java_path,
        &base_resolved.runtime_component(),
        base_resolved.jvm_major(),
        progress,
    )
    .await?;
    let game_dir = paths.instance_dir(&instance.id);
    tokio::fs::create_dir_all(&game_dir).await?;
    ensure_resolved_files(paths, &base_resolved, &java, progress, &game_dir, None, None).await?;
    let base_jar_id = base_resolved.jar_version_id.clone();
    let base_asset_id = base_resolved.asset_index.as_ref().map(|i| i.id.clone());

    let mut final_resolved = base_resolved;
    if instance.loader != "vanilla" {
        ensure_loader_profile(paths, instance, &java, progress).await?;
        let target_id = instance
            .resolved_version_id
            .clone()
            .unwrap_or_else(|| instance.version_id.clone());
        if target_id != instance.version_id {
            final_resolved = resolve_version(paths, &target_id).await?;
            java = resolve_java(
                paths,
                java_path,
                &final_resolved.runtime_component(),
                final_resolved.jvm_major(),
                progress,
            )
            .await?;
            ensure_resolved_files(
                paths,
                &final_resolved,
                &java,
                progress,
                &game_dir,
                Some(base_jar_id.as_str()),
                base_asset_id.as_deref(),
            )
            .await?;
        }
    }

    progress.done("Файлы готовы к запуску");
    Ok(PreparedInstance {
        resolved: final_resolved,
        base_version_id: instance.version_id.clone(),
        java,
    })
}
