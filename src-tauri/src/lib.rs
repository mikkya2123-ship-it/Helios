pub mod core;

use crate::core::auth::{self, DeviceStartView, PollOutcome};
use crate::core::crash::{self, CrashAnalysis};
use crate::core::error::{AppError, AppResult};
use crate::core::launch::{self, QuickPlay};
use crate::core::loaders::{self, LoaderVersion};
use crate::core::models::{
    ActiveSkin, BootstrapData, FavoriteServer, Instance, PendingDevice, ProgressEvent, Resolution,
    RunningGame, LAUNCHER_VERSION,
};
use crate::core::modrinth::{
    self, InstalledMod, ModBackupInfo, ModUpdateCandidate, ModUpdateOutcome, ModpackMeta,
    ModrinthProject, ModrinthSearchResult, ModrinthVersion, PresetOutcome,
};
use crate::core::paths::Paths;
use crate::core::prepare;
use crate::core::progress::Progress;
use crate::core::servers::{self, ServerPingResult};
use crate::core::skins::{self, ApplySkinOutcome, SavedSkin, SkinSearchResult, SkinTag};
use crate::core::state::AppState;
use crate::core::system;
use crate::core::updates::{self, UpdateCheckResult};
use crate::core::versions::{self, VersionCatalog};
use crate::core::worlds::{self, ScreenshotInfo, WorldBackup, WorldInfo};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use uuid::Uuid;

fn to_err<T>(result: AppResult<T>) -> Result<T, String> {
    result.map_err(|e| e.to_string())
}

fn lock_err() -> AppError {
    AppError::msg("Внутреннее состояние лаунчера временно недоступно")
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProgressPayload {
    task_id: String,
    #[serde(flatten)]
    event: ProgressEvent,
}

fn progress_for(app: &AppHandle, task_id: &str) -> Progress {
    let app = app.clone();
    let task_id = task_id.to_string();
    Progress::new(move |event| {
        let _ = app.emit(
            "download-progress",
            ProgressPayload {
                task_id: task_id.clone(),
                event,
            },
        );
    })
}

// ------------------------------ Bootstrap & window ------------------------------

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapData, String> {
    to_err(state.bootstrap())
}

#[tauri::command]
fn window_control(window: tauri::WebviewWindow, action: String) -> Result<(), String> {
    let result = match action.as_str() {
        "minimize" => window.minimize(),
        "maximize" => window.maximize(),
        "unmaximize" => window.unmaximize(),
        "toggleMaximize" => {
            let maximized = window.is_maximized().map_err(|e| e.to_string())?;
            if maximized {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "close" => window.close(),
        _ => return Err("Неизвестное действие окна".into()),
    };
    result.map_err(|e| e.to_string())
}

#[cfg(windows)]
fn system_exe(name: &str) -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    if name.eq_ignore_ascii_case("explorer.exe") {
        root.join(name)
    } else {
        root.join("System32").join(name)
    }
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let url = url.trim().to_string();
    if url.len() > 2000 || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\') {
        return Err("Разрешены только корректные HTTPS-ссылки".into());
    }
    let parsed = reqwest::Url::parse(&url).map_err(|_| "Некорректная ссылка".to_string())?;
    if parsed.scheme() != "https"
        || parsed.host_str().map(|h| h.is_empty()).unwrap_or(true)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Разрешены только HTTPS-ссылки".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new(system_exe("rundll32.exe"))
            .args(["url.dll,FileProtocolHandler", parsed.as_str()])
            .spawn()
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = parsed;
        Err("Открытие ссылок поддерживается только в Windows-сборке".into())
    }
}

#[tauri::command]
fn open_instance_folder(state: State<'_, AppState>, instance_id: String) -> Result<(), String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    let dir = state.paths.instance_dir(&instance_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        std::process::Command::new(system_exe("explorer.exe"))
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть папку: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err("Открытие папки поддерживается только в Windows-сборке".into())
    }
}

// ------------------------------ Instances ------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInstanceInput {
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    pub version_id: String,
    #[serde(default)]
    pub loader: Option<String>,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub resolution: Option<Resolution>,
}

fn valid_loader(loader: &str) -> bool {
    matches!(loader, "vanilla" | "fabric" | "quilt" | "forge" | "neoforge")
}

fn valid_avatar(avatar: &str) -> bool {
    if avatar == "default" {
        return true;
    }
    let Some(rest) = avatar.strip_prefix("data:image/") else {
        return false;
    };
    let Some((kind, payload)) = rest.split_once(";base64,") else {
        return false;
    };
    matches!(kind, "jpeg" | "png" | "webp")
        && !payload.is_empty()
        && payload.len() <= 600_000
        && payload
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

fn validate_resolution(res: &Resolution) -> AppResult<()> {
    if res.width < 320 || res.height < 240 || res.width > 7680 || res.height > 4320 {
        return Err(AppError::msg(
            "Разрешение должно быть в пределах 320×240 … 7680×4320",
        ));
    }
    Ok(())
}

#[tauri::command]
fn create_instance(state: State<'_, AppState>, input: CreateInstanceInput) -> Result<BootstrapData, String> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("Название инстанса должно быть от 1 до 60 символов".into());
    }
    let version_id = crate::core::paths::safe_id(&input.version_id)
        .map_err(|_| "Выберите корректную версию Minecraft".to_string())?;
    let loader = input
        .loader
        .unwrap_or_else(|| "vanilla".into())
        .trim()
        .to_lowercase();
    let is_vanilla = loader == "vanilla";
    if !valid_loader(&loader) {
        return Err("Неизвестный загрузчик".into());
    }
    let loader_version = match input
        .loader_version
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(v) => Some(
            crate::core::paths::safe_id(&v)
                .map_err(|_| "Выберите корректную версию загрузчика".to_string())?,
        ),
        None => None,
    };
    if !is_vanilla && loader_version.is_none() {
        return Err("Выберите версию загрузчика".into());
    }
    let avatar = input
        .avatar
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
        .to_string();
    if !valid_avatar(&avatar) {
        return Err("Неизвестная аватарка инстанса".into());
    }
    if let Some(res) = &input.resolution {
        to_err(validate_resolution(res))?;
    }

    let (instance, store_snapshot) = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let settings = guard.store.settings.clone();
        let instance = Instance {
            id: Uuid::new_v4().to_string(),
            name,
            avatar,
            version_id,
            loader: if is_vanilla { "vanilla".into() } else { loader },
            loader_version: if is_vanilla { None } else { loader_version },
            resolved_version_id: None,
            memory_mb: input
                .memory_mb
                .unwrap_or(settings.default_memory_mb)
                .clamp(512, 65536),
            created_at: Utc::now().to_rfc3339(),
            last_played: None,
            playtime_secs: 0,
            launch_count: 0,
            skin_id: None,
            optimize_jvm: settings.optimize_jvm,
            custom_jvm_args: Vec::new(),
            resolution: input.resolution,
            notes: String::new(),
        };
        guard.store.instances.push(instance.clone());
        guard.store.settings.active_instance = Some(instance.id.clone());
        (instance, guard.store.clone())
    };
    let _ = instance;
    to_err(state.write_store(&store_snapshot))?;
    to_err(state.bootstrap())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstanceInput {
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    pub memory_mb: u32,
    #[serde(default)]
    pub resolution: Option<Resolution>,
    pub optimize_jvm: bool,
    #[serde(default)]
    pub custom_jvm_args: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub skin_id: Option<String>,
}

#[tauri::command]
fn update_instance(
    state: State<'_, AppState>,
    instance_id: String,
    input: UpdateInstanceInput,
) -> Result<BootstrapData, String> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("Название инстанса должно быть от 1 до 60 символов".into());
    }
    if let Some(res) = &input.resolution {
        to_err(validate_resolution(res))?;
    }
    if input.notes.chars().count() > 600 {
        return Err("Заметка слишком длинная (максимум 600 символов)".into());
    }
    if input.custom_jvm_args.chars().count() > 800 {
        return Err("Список JVM-аргументов слишком длинный".into());
    }
    let avatar = match input.avatar.as_deref() {
        Some(value) => {
            let value = value.trim().to_string();
            if !valid_avatar(&value) {
                return Err("Неизвестная аватарка инстанса".into());
            }
            Some(value)
        }
        None => None,
    };
    let args: Vec<String> = input
        .custom_jvm_args
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let snapshot = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let slot = guard
            .store
            .instances
            .iter_mut()
            .find(|i| i.id == instance_id)
            .ok_or_else(|| "Инстанс не найден".to_string())?;
        slot.name = name;
        if let Some(avatar) = avatar {
            slot.avatar = avatar;
        }
        slot.memory_mb = input.memory_mb.clamp(512, 65536);
        slot.resolution = input.resolution;
        slot.optimize_jvm = input.optimize_jvm;
        slot.custom_jvm_args = args;
        slot.notes = input.notes.trim().to_string();
        if let Some(sid) = &input.skin_id {
            let trimmed = sid.trim();
            if trimmed.is_empty() {
                slot.skin_id = None;
            } else {
                slot.skin_id = Some(crate::core::paths::safe_id(trimmed).map_err(|e| e.to_string())?);
            }
        }
        guard.store.clone()
    };
    to_err(state.write_store(&snapshot))?;
    to_err(state.bootstrap())
}

#[tauri::command]
fn delete_instance(
    state: State<'_, AppState>,
    instance_id: String,
    delete_files: bool,
) -> Result<BootstrapData, String> {
    let snapshot = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        if guard.running.contains_key(&instance_id) {
            return Err("Нельзя удалить инстанс, пока игра запущена".into());
        }
        if guard.launching.contains(&instance_id) {
            return Err("Нельзя удалить инстанс, пока он запускается".into());
        }
        if guard.busy.contains(&instance_id) {
            return Err("Подождите завершения текущей операции с инстансом".into());
        }
        let before = guard.store.instances.len();
        guard.store.instances.retain(|i| i.id != instance_id);
        if guard.store.instances.len() == before {
            return Err("Инстанс не найден".into());
        }
        if guard.store.settings.active_instance.as_deref() == Some(instance_id.as_str()) {
            guard.store.settings.active_instance = guard.store.instances.first().map(|i| i.id.clone());
        }
        guard.store.clone()
    };
    to_err(state.write_store(&snapshot))?;
    if delete_files {
        let dir = state.paths.instance_dir(&instance_id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("Не удалось удалить папку инстанса: {e}"))?;
        }
    }
    to_err(state.bootstrap())
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> AppResult<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.eq_ignore_ascii_case("session.lock") || name_str.ends_with(".part") {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn duplicate_instance(state: State<'_, AppState>, instance_id: String) -> Result<BootstrapData, String> {
    let source = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        if guard.running.contains_key(&instance_id) {
            return Err("Закройте игру перед дублированием инстанса".into());
        }
        if guard.launching.contains(&instance_id) || guard.busy.contains(&instance_id) {
            return Err("Подождите завершения текущей операции с инстансом".into());
        }
        let src = guard
            .store
            .instances
            .iter()
            .find(|i| i.id == instance_id)
            .cloned()
            .ok_or_else(|| "Инстанс не найден".to_string())?;
        guard.busy.insert(instance_id.clone());
        src
    };
    struct BusyGuard<'a> {
        state: &'a AppState,
        id: String,
    }
    impl Drop for BusyGuard<'_> {
        fn drop(&mut self) {
            if let Ok(mut guard) = self.state.runtime.lock() {
                guard.busy.remove(&self.id);
            }
        }
    }
    let _busy_guard = BusyGuard {
        state: &state,
        id: instance_id.clone(),
    };
    let mut copy = source.clone();
    copy.id = Uuid::new_v4().to_string();
    let suffix = " (копия)";
    let base: String = copy.name.chars().take(60 - suffix.chars().count()).collect();
    copy.name = format!("{base}{suffix}");
    copy.created_at = Utc::now().to_rfc3339();
    copy.last_played = None;
    copy.playtime_secs = 0;
    copy.launch_count = 0;

    let src_dir = state.paths.instance_dir(&source.id);
    let dst_dir = state.paths.instance_dir(&copy.id);
    if src_dir.exists() {
        let src_clone = src_dir.clone();
        let dst_clone = dst_dir.clone();
        let copied = tokio::task::spawn_blocking(move || copy_dir_recursive(&src_clone, &dst_clone))
            .await
            .map_err(|e| format!("Не удалось скопировать файлы инстанса: {e}"))?;
        if let Err(e) = copied {
            let _ = std::fs::remove_dir_all(&dst_dir);
            return Err(format!("Не удалось скопировать файлы инстанса: {e}"));
        }
    }

    let snapshot = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store.instances.push(copy.clone());
        guard.store.settings.active_instance = Some(copy.id);
        guard.store.clone()
    };
    if let Err(e) = state.write_store(&snapshot) {
        let _ = std::fs::remove_dir_all(&dst_dir);
        return Err(e.to_string());
    }
    to_err(state.bootstrap())
}

#[tauri::command]
fn set_active_instance(state: State<'_, AppState>, instance_id: String) -> Result<(), String> {
    let snapshot = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        if !guard.store.instances.iter().any(|i| i.id == instance_id) {
            return Err("Инстанс не найден".into());
        }
        guard.store.settings.active_instance = Some(instance_id);
        guard.store.clone()
    };
    to_err(state.write_store(&snapshot))
}

// ------------------------------ Versions & loaders ------------------------------

#[tauri::command]
async fn get_versions(state: State<'_, AppState>, refresh: Option<bool>) -> Result<VersionCatalog, String> {
    let paths = state.paths.clone();
    versions::get_catalog(&paths, refresh.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_loader_versions(
    state: State<'_, AppState>,
    mc_version: String,
    loader: String,
) -> Result<Vec<LoaderVersion>, String> {
    let paths = state.paths.clone();
    loaders::get_loader_versions(&paths, &mc_version, &loader)
        .await
        .map_err(|e| e.to_string())
}

// ------------------------------ Authentication ------------------------------

#[tauri::command]
async fn auth_start_device(state: State<'_, AppState>) -> Result<DeviceStartView, String> {
    let client_id = state.settings_snapshot().effective_client_id();
    let start = auth::start_device_code(&client_id).await.map_err(|e| e.to_string())?;
    let view = DeviceStartView {
        user_code: start.user_code.clone(),
        verification_uri: start.verification_uri.clone(),
        expires_in: start.expires_in,
        interval: start.interval,
        message: if start.message.is_empty() {
            format!("Откройте {} и введите код.", start.verification_uri)
        } else {
            start.message.clone()
        },
    };
    let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
    guard.pending_device = Some(PendingDevice {
        device_code: start.device_code,
        interval: start.interval,
        expires_at: start.created_at + start.expires_in as i64,
        client_id,
    });
    Ok(view)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PollView {
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<crate::core::models::AccountView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interval: Option<u64>,
}

#[tauri::command]
async fn auth_poll_device(state: State<'_, AppState>) -> Result<PollView, String> {
    let pending = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard
            .pending_device
            .clone()
            .ok_or_else(|| "Нет активного входа. Запросите новый код.".to_string())?
    };
    if Utc::now().timestamp() >= pending.expires_at {
        if let Ok(mut guard) = state.runtime.lock() {
            guard.pending_device = None;
        }
        return Ok(PollView {
            status: "expired".into(),
            message: Some("Код истёк. Запросите новый.".into()),
            account: None,
            interval: None,
        });
    }
    match auth::poll_device_code(&pending.client_id, &pending.device_code).await {
        Ok(PollOutcome::Pending) => Ok(PollView {
            status: "pending".into(),
            message: None,
            account: None,
            interval: None,
        }),
        Ok(PollOutcome::SlowDown) => {
            let mut new_interval = pending.interval.saturating_add(5);
            if new_interval == 0 {
                new_interval = 5;
            }
            if let Ok(mut guard) = state.runtime.lock() {
                if let Some(p) = guard.pending_device.as_mut() {
                    if p.device_code == pending.device_code {
                        p.interval = new_interval;
                    }
                }
            }
            Ok(PollView {
                status: "slow_down".into(),
                message: None,
                account: None,
                interval: Some(new_interval),
            })
        }
        Ok(PollOutcome::Expired) => {
            if let Ok(mut guard) = state.runtime.lock() {
                if guard
                    .pending_device
                    .as_ref()
                    .map(|p| p.device_code == pending.device_code)
                    .unwrap_or(false)
                {
                    guard.pending_device = None;
                }
            }
            Ok(PollView {
                status: "expired".into(),
                message: Some("Код истёк. Запросите новый.".into()),
                account: None,
                interval: None,
            })
        }
        Ok(PollOutcome::Success(session, stored)) => {
            let snapshot = {
                let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
                if guard
                    .pending_device
                    .as_ref()
                    .map(|p| p.device_code != pending.device_code)
                    .unwrap_or(true)
                {
                    return Err("Вход был отменён или заменён новым запросом.".into());
                }
                let mut next = guard.store.clone();
                next.settings.stored_profile = Some(stored.clone());
                next.settings.offline_license_confirmed = false;
                next
            };
            to_err(state.write_store(&snapshot))?;
            {
                let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
                guard.session = Some(session.clone());
                guard.session_gen = guard.session_gen.wrapping_add(1);
                guard.pending_device = None;
                guard.store = snapshot;
            }
            Ok(PollView {
                status: "success".into(),
                message: None,
                account: Some(session.view()),
                interval: None,
            })
        }
        Ok(PollOutcome::Failed(message)) => {
            if let Ok(mut guard) = state.runtime.lock() {
                if guard
                    .pending_device
                    .as_ref()
                    .map(|p| p.device_code == pending.device_code)
                    .unwrap_or(false)
                {
                    guard.pending_device = None;
                }
            }
            Ok(PollView {
                status: "error".into(),
                message: Some(message),
                account: None,
                interval: None,
            })
        }
        Err(e) => Ok(PollView {
            status: "pending".into(),
            message: Some(e.to_string()),
            account: None,
            interval: Some(pending.interval.max(5)),
        }),
    }
}

#[tauri::command]
fn auth_offline(
    state: State<'_, AppState>,
    username: String,
    license_confirmed: bool,
) -> Result<crate::core::models::AccountView, String> {
    let (session, stored) = auth::offline_profile(&username, license_confirmed).map_err(|e| e.to_string())?;
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        next.settings.stored_profile = Some(stored);
        next.settings.offline_license_confirmed = true;
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.session = Some(session.clone());
        guard.session_gen = guard.session_gen.wrapping_add(1);
        guard.pending_device = None;
        guard.store = snapshot;
    }
    Ok(session.view())
}

#[tauri::command]
fn auth_logout(state: State<'_, AppState>) -> Result<BootstrapData, String> {
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        next.settings.stored_profile = None;
        next.settings.offline_license_confirmed = false;
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.session = None;
        guard.session_gen = guard.session_gen.wrapping_add(1);
        guard.pending_device = None;
        guard.store = snapshot;
    }
    to_err(state.bootstrap())
}

// ------------------------------ Settings ------------------------------

fn default_theme() -> String {
    "observatory".to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub default_memory_mb: u32,
    #[serde(default)]
    pub java_path: Option<String>,
    #[serde(default)]
    pub ms_client_id: String,
    pub optimize_jvm: bool,
    pub liquid_glass: bool,
    pub reduce_motion: bool,
    #[serde(default)]
    pub show_cosmos: Option<bool>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub auto_backup_worlds: Option<bool>,
    #[serde(default)]
    pub update_repo: Option<String>,
}

#[cfg(test)]
mod settings_patch_tests {
    use super::SettingsPatch;

    #[test]
    fn accepts_settings_payload_without_show_cosmos() {
        let patch: SettingsPatch = serde_json::from_str(
            r#"{"defaultMemoryMb":4096,"javaPath":null,"msClientId":"","optimizeJvm":true,"liquidGlass":true,"reduceMotion":false,"theme":"minecraft"}"#,
        )
        .expect("settings patch without showCosmos should deserialize");
        assert_eq!(patch.default_memory_mb, 4096);
        assert_eq!(patch.theme, "minecraft");
        assert!(patch.show_cosmos.is_none());
    }

    #[test]
    fn accepts_show_cosmos_when_present() {
        let patch: SettingsPatch = serde_json::from_str(
            r#"{"defaultMemoryMb":8192,"javaPath":null,"msClientId":"","optimizeJvm":false,"liquidGlass":false,"reduceMotion":true,"showCosmos":true,"theme":"observatory"}"#,
        )
        .expect("settings patch with showCosmos should deserialize");
        assert_eq!(patch.show_cosmos, Some(true));
        assert_eq!(patch.theme, "observatory");
    }

    #[test]
    fn accepts_newyear_theme() {
        let patch: SettingsPatch = serde_json::from_str(
            r#"{"defaultMemoryMb":4096,"javaPath":null,"msClientId":"","optimizeJvm":true,"liquidGlass":true,"reduceMotion":false,"theme":"newyear"}"#,
        )
        .expect("settings patch with newyear theme should deserialize");
        assert_eq!(patch.theme, "newyear");
    }
}

#[cfg(test)]
mod avatar_tests {
    use super::valid_avatar;

    #[test]
    fn validates_default_and_image_data_urls() {
        assert!(valid_avatar("default"));
        assert!(valid_avatar("data:image/jpeg;base64,/9j/4AAQSkZJRg=="));
        assert!(valid_avatar("data:image/png;base64,iVBORw0KGgo="));
        assert!(valid_avatar("data:image/webp;base64,UklGRg=="));
        assert!(!valid_avatar("aero"));
        assert!(!valid_avatar(""));
        assert!(!valid_avatar("data:image/svg+xml;base64,PHN2Zz4="));
        assert!(!valid_avatar("data:image/jpeg;base64,abc\""));
        assert!(!valid_avatar(&format!("data:image/jpeg;base64,{}", "A".repeat(600_001))));
    }
}

#[tauri::command]
fn save_ms_client_id(state: State<'_, AppState>, ms_client_id: String) -> Result<BootstrapData, String> {
    let client_id = ms_client_id.trim().to_string();
    if client_id.len() > 80
        || !client_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Azure Client ID выглядит некорректно (ожидается GUID)".into());
    }
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        next.settings.ms_client_id = client_id;
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store = snapshot;
    }
    to_err(state.bootstrap())
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, patch: SettingsPatch) -> Result<BootstrapData, String> {
    let java_path = patch
        .java_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let prev_java = state.settings_snapshot().java_path;
    if java_path != prev_java {
        if let Some(path) = &java_path {
            if !std::path::Path::new(path).exists() {
                return Err("Указанный путь к Java не найден. Очистите поле, чтобы использовать Java от Mojang.".into());
            }
        }
    }
    let client_id = patch.ms_client_id.trim().to_string();
    if client_id.len() > 80
        || !client_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Azure Client ID выглядит некорректно (ожидается GUID)".into());
    }
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        let settings = &mut next.settings;
        settings.default_memory_mb = patch.default_memory_mb.clamp(512, 65536);
        settings.java_path = java_path;
        settings.ms_client_id = client_id;
        settings.optimize_jvm = patch.optimize_jvm;
        settings.liquid_glass = patch.liquid_glass;
        settings.reduce_motion = patch.reduce_motion;
        if let Some(show_cosmos) = patch.show_cosmos {
            settings.show_cosmos = show_cosmos;
        }
        settings.theme = match patch.theme.as_str() {
            "minecraft" => "minecraft".to_string(),
            "newyear" => "newyear".to_string(),
            _ => "observatory".to_string(),
        };
        if let Some(auto_backup) = patch.auto_backup_worlds {
            settings.auto_backup_worlds = auto_backup;
        }
        if let Some(repo_raw) = &patch.update_repo {
            settings.update_repo = to_err(updates::validate_repo(repo_raw))?;
        }
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store = snapshot;
    }
    to_err(state.bootstrap())
}

// ------------------------------ Launch & running games ------------------------------

async fn append_log(file: &tokio::sync::Mutex<tokio::fs::File>, line: &str) {
    let mut handle = file.lock().await;
    let _ = handle.write_all(line.as_bytes()).await;
    let _ = handle.write_all(b"\n").await;
}

struct LaunchGuard<'a> {
    state: &'a AppState,
    instance_id: String,
}

impl Drop for LaunchGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.runtime.lock() {
            guard.launching.remove(&self.instance_id);
        }
    }
}

async fn launch_inner(
    app: &AppHandle,
    state: &AppState,
    instance_id: &str,
    quick_play: Option<QuickPlay>,
    progress: &Progress,
) -> AppResult<()> {
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err())?;
        if guard.running.contains_key(instance_id) {
            return Err(AppError::msg("Этот инстанс уже запущен"));
        }
        if !guard.launching.insert(instance_id.to_string()) {
            return Err(AppError::msg("Этот инстанс уже запускается"));
        }
    }
    let _launch_guard = LaunchGuard {
        state,
        instance_id: instance_id.to_string(),
    };
    let mut instance = state
        .find_instance(instance_id)
        .ok_or_else(|| AppError::msg("Инстанс не найден"))?;
    let (session, settings) = {
        let guard = state.runtime.lock().map_err(|_| lock_err())?;
        let session = guard
            .session
            .clone()
            .ok_or_else(|| AppError::msg("Сначала войдите в профиль: Microsoft-аккаунт или локальный профиль"))?;
        (session, guard.store.settings.clone())
    };
    let session_gen = {
        let guard = state.runtime.lock().map_err(|_| lock_err())?;
        guard.session_gen
    };
    let fresh_session = auth::ensure_fresh_session(session, &settings).await?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err())?;
        if guard.session_gen == session_gen {
            guard.session = Some(fresh_session.clone());
        }
    }

    let java_path = settings.java_path.clone();
    let prepared = prepare::prepare_instance(&state.paths, &mut instance, java_path.as_deref(), progress).await?;

    // Persist loader decisions made during preparation before spawning.
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err())?;
        if let Some(slot) = guard.store.instances.iter_mut().find(|i| i.id == instance.id) {
            slot.loader_version = instance.loader_version.clone();
            slot.resolved_version_id = instance.resolved_version_id.clone();
        }
    }

    let game_dir = state.paths.instance_dir(&instance.id);
    if let Err(err) = skins::sync_local_skin_for_launch(
        &state.paths,
        &game_dir,
        &instance.version_id,
        &fresh_session.kind,
        &fresh_session.name,
        instance.skin_id.as_deref(),
    ) {
        eprintln!("[helios] local skin sync failed: {err}");
    }

    let plan = launch::build_launch_plan(
        &state.paths,
        &instance,
        &prepared.resolved,
        &prepared.java,
        &fresh_session,
        &[],
        quick_play.as_ref(),
    )?;

    let mut child = launch::spawn_game(&plan)?;
    let Some(pid) = child.id() else {
        let _ = child.start_kill();
        return Err(AppError::msg("Не удалось получить PID процесса Minecraft"));
    };
    let started_at = Utc::now().timestamp();
    let redact_token = if fresh_session.kind == "microsoft" && fresh_session.access_token.len() > 8 {
        Some(fresh_session.access_token.clone())
    } else {
        None
    };

    // Update store before reading output so a crash still leaves consistent state.
    let snapshot = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err())?;
        if guard.session_gen == session_gen {
            guard.session = Some(fresh_session);
        }
        guard.running.insert(
            instance.id.clone(),
            RunningGame {
                pid,
                started_at,
            },
        );
        guard.store.settings.active_instance = Some(instance.id.clone());
        if let Some(slot) = guard.store.instances.iter_mut().find(|i| i.id == instance.id) {
            slot.last_played = Some(Utc::now().to_rfc3339());
            slot.launch_count = slot.launch_count.saturating_add(1);
            slot.loader_version = instance.loader_version.clone();
            slot.resolved_version_id = instance.resolved_version_id.clone();
        }
        guard.store.clone()
    };
    let _ = state.write_store(&snapshot);

    let log_dir = state.paths.instance_dir(&instance.id).join("logs");
    let log_file = if tokio::fs::create_dir_all(&log_dir).await.is_ok() {
        let log_path = log_dir.join(format!("helios-{}-{pid}.log", Utc::now().format("%Y%m%d-%H%M%S")));
        let header = format!(
            "Helios {LAUNCHER_VERSION}\nИнстанс: {}\nВерсия: {}\nJava: {}\n\n",
            instance.name,
            prepared.resolved.id,
            prepared.java.java_exe.display()
        );
        let _ = tokio::fs::write(&log_path, header).await;
        tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .await
            .ok()
            .map(|f| std::sync::Arc::new(tokio::sync::Mutex::new(f)))
    } else {
        None
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    const MAX_LOG_BYTES: usize = 32 * 1024 * 1024;
    let written_bytes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));

    if let Some(out) = stdout {
        let app_out = app.clone();
        let iid = instance.id.clone();
        let log_writer = log_file.clone();
        let tok = redact_token.clone();
        let counter = written_bytes.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(mut line)) = lines.next_line().await {
                if let Some(t) = &tok {
                    if line.contains(t.as_str()) {
                        line = line.replace(t.as_str(), "[REDACTED]");
                    }
                }
                if let Some(writer) = &log_writer {
                    if counter.fetch_add(line.len() + 1, std::sync::atomic::Ordering::Relaxed) < MAX_LOG_BYTES {
                        append_log(writer, &line).await;
                    }
                }
                let _ = app_out.emit("game-log", json!({ "instanceId": iid, "line": line }));
            }
        });
    }
    if let Some(err) = stderr {
        let app_err = app.clone();
        let iid = instance.id.clone();
        let log_writer = log_file.clone();
        let tok = redact_token;
        let counter = written_bytes;
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(mut line)) = lines.next_line().await {
                if let Some(t) = &tok {
                    if line.contains(t.as_str()) {
                        line = line.replace(t.as_str(), "[REDACTED]");
                    }
                }
                if let Some(writer) = &log_writer {
                    if counter.fetch_add(line.len() + 1, std::sync::atomic::Ordering::Relaxed) < MAX_LOG_BYTES {
                        append_log(writer, &line).await;
                    }
                }
                let _ = app_err.emit("game-log", json!({ "instanceId": iid, "line": line }));
            }
        });
    }

    let app_exit = app.clone();
    let exit_instance_id = instance.id.clone();
    tokio::spawn(async move {
        let status = child.wait().await;
        let code = status.as_ref().ok().and_then(|s| s.code());
        let error = status.err().map(|e| e.to_string());
        let ended = Utc::now().timestamp();
        let elapsed = (ended - started_at).max(0) as u64;
        let state_handle = app_exit.state::<AppState>();
        let mut total_playtime = elapsed;
        if let Ok(mut guard) = state_handle.runtime.lock() {
            guard.running.remove(&exit_instance_id);
            if let Some(slot) = guard
                .store
                .instances
                .iter_mut()
                .find(|i| i.id == exit_instance_id)
            {
                slot.playtime_secs = slot.playtime_secs.saturating_add(elapsed);
                total_playtime = slot.playtime_secs;
            }
            let snapshot = guard.store.clone();
            drop(guard);
            let _ = state_handle.write_store(&snapshot);
        }
        let _ = app_exit.emit(
            "game-exit",
            json!({
                "instanceId": exit_instance_id,
                "code": code,
                "error": error,
                "playtimeSecs": total_playtime
            }),
        );
    });

    progress.done("Игра запущена");
    let _ = app.emit(
        "game-started",
        json!({ "instanceId": instance.id, "pid": pid, "startedAt": started_at }),
    );
    Ok(())
}

#[tauri::command]
async fn launch_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    task_id: String,
    quick_play_world: Option<String>,
    quick_play_server: Option<String>,
) -> Result<(), String> {
    let quick_play = if let Some(w) = quick_play_world.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(QuickPlay::Singleplayer(w))
    } else if let Some(s) = quick_play_server.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(QuickPlay::Multiplayer(s))
    } else {
        None
    };
    let progress = progress_for(&app, &task_id);
    match launch_inner(&app, &state, &instance_id, quick_play, &progress).await {
        Ok(()) => Ok(()),
        Err(e) => {
            let message = e.to_string();
            progress.fail("Запуск не удался", &message);
            Err(message)
        }
    }
}

#[tauri::command]
async fn stop_game(state: State<'_, AppState>, instance_id: String) -> Result<(), String> {
    let pid = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard
            .running
            .get(&instance_id)
            .map(|g| g.pid)
            .ok_or_else(|| "Этот инстанс сейчас не запущен".to_string())?
    };
    #[cfg(windows)]
    {
        let output = tokio::process::Command::new(system_exe("taskkill.exe"))
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .output()
            .await
            .map_err(|e| format!("Не удалось остановить игру: {e}"))?;
        if !output.status.success() {
            return Err("Не удалось завершить процесс игры (возможно, он уже закрыт)".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err("Остановка игры поддерживается только в Windows-сборке".into())
    }
}

#[tauri::command]
fn read_game_log(state: State<'_, AppState>, instance_id: String, lines: Option<usize>) -> Result<Vec<String>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    let dir = state.paths.instance_dir(&instance_id).join("logs");
    let mut logs: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .map_err(|e| format!("Логи пока недоступны: {e}"))?
        .flatten()
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("log"))
        .filter_map(|e| e.metadata().ok().and_then(|m| m.modified().ok()).map(|t| (t, e.path())))
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0));
    let Some((_, latest)) = logs.first() else {
        return Ok(Vec::new());
    };
    let limit = lines.unwrap_or(200).clamp(1, 2000);
    let mut file = std::fs::File::open(latest).map_err(|e| format!("Не удалось прочитать лог: {e}"))?;
    let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);
    const MAX_TAIL_BYTES: u64 = 2 * 1024 * 1024;
    use std::io::{Read, Seek, SeekFrom};
    let offset = file_len.saturating_sub(MAX_TAIL_BYTES);
    let _ = file.seek(SeekFrom::Start(offset));
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).map_err(|e| format!("Не удалось прочитать лог: {e}"))?;
    let text = String::from_utf8_lossy(&buf);
    let mut all: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if offset > 0 && !all.is_empty() {
        all.remove(0);
    }
    let start = all.len().saturating_sub(limit);
    Ok(all[start..].to_vec())
}

// ------------------------------ SolsticeMods ------------------------------

#[tauri::command]
async fn modrinth_search(
    query: String,
    project_type: Option<String>,
    loader: Option<String>,
    game_version: Option<String>,
    index: Option<String>,
    offset: Option<u32>,
    limit: Option<u32>,
) -> Result<ModrinthSearchResult, String> {
    modrinth::search(
        &query,
        project_type.as_deref().unwrap_or("mod"),
        loader.as_deref().unwrap_or(""),
        game_version.as_deref().unwrap_or(""),
        index.as_deref().unwrap_or("relevance"),
        offset.unwrap_or(0),
        limit.unwrap_or(20),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn modrinth_project(project_id: String) -> Result<ModrinthProject, String> {
    modrinth::project(&project_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn modrinth_versions(
    project_id: String,
    project_type: String,
    game_version: Option<String>,
    loader: Option<String>,
) -> Result<Vec<ModrinthVersion>, String> {
    modrinth::project_versions(
        &project_id,
        game_version.as_deref().unwrap_or(""),
        loader.as_deref().unwrap_or(""),
        &project_type,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    project_id: String,
    version_id: String,
    task_id: String,
) -> Result<Vec<InstalledMod>, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Сначала выберите инстанс, в который установить мод".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед установкой модов в этот инстанс".into());
    }
    if state.runtime.lock().map(|g| g.launching.contains(&instance_id) || g.busy.contains(&instance_id)).unwrap_or(false) {
        return Err("Подождите завершения текущей операции с инстансом".into());
    }
    let progress = progress_for(&app, &task_id);
    match modrinth::install_mod_with_deps(&state.paths, &inst, &project_id, &version_id, &progress).await {
        Ok(_) => Ok(modrinth::read_installed_mods(&state.paths, &instance_id)),
        Err(e) => {
            let message = e.to_string();
            progress.fail("Установка не удалась", &message);
            Err(message)
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AutoFixModOutcome {
    installed: Vec<String>,
    mods: Vec<InstalledMod>,
}

#[tauri::command]
async fn auto_install_missing_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    slug: String,
    task_id: String,
) -> Result<AutoFixModOutcome, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед установкой недостающего мода".into());
    }
    if state.runtime.lock().map(|g| g.launching.contains(&instance_id) || g.busy.contains(&instance_id)).unwrap_or(false) {
        return Err("Подождите завершения текущей операции с инстансом".into());
    }
    let progress = progress_for(&app, &task_id);
    match modrinth::resolve_and_install_missing_mod(&state.paths, &inst, &slug, &progress).await {
        Ok(installed) => Ok(AutoFixModOutcome {
            installed,
            mods: modrinth::read_installed_mods(&state.paths, &instance_id),
        }),
        Err(e) => {
            let message = e.to_string();
            progress.fail("Автоисправление не удалось", &message);
            Err(message)
        }
    }
}

#[tauri::command]
fn list_instance_mods(state: State<'_, AppState>, instance_id: String) -> Result<Vec<InstalledMod>, String> {
    if state.find_instance(&instance_id).is_none() {
        return Err("Инстанс не найден".into());
    }
    Ok(modrinth::read_installed_mods(&state.paths, &instance_id))
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct DisableModOutcome {
    moved_to: String,
    mods: Vec<InstalledMod>,
}

#[tauri::command]
async fn disable_mod(
    state: State<'_, AppState>,
    instance_id: String,
    filename: String,
) -> Result<DisableModOutcome, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед отключением мода".into());
    }
    if state.runtime.lock().map(|g| g.launching.contains(&instance_id) || g.busy.contains(&instance_id)).unwrap_or(false) {
        return Err("Подождите завершения текущей операции с инстансом".into());
    }
    let (moved_to, mods) = modrinth::disable_mod(&state.paths, &instance_id, &filename)
        .await
        .map_err(|e| e.to_string())?;
    Ok(DisableModOutcome { moved_to, mods })
}

#[tauri::command]
async fn remove_mod(
    state: State<'_, AppState>,
    instance_id: String,
    project_type: String,
    filename: String,
) -> Result<Vec<InstalledMod>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед удалением модов".into());
    }
    if state.runtime.lock().map(|g| g.launching.contains(&instance_id) || g.busy.contains(&instance_id)).unwrap_or(false) {
        return Err("Подождите завершения текущей операции с инстансом".into());
    }
    modrinth::remove_mod(&state.paths, &instance_id, &project_type, &filename)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_modpack_meta(state: State<'_, AppState>, instance_id: String) -> Option<ModpackMeta> {
    state.find_instance(&instance_id)?;
    modrinth::read_modpack_meta(&state.paths, &instance_id)
}

#[tauri::command]
async fn install_modpack(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    task_id: String,
) -> Result<BootstrapData, String> {
    let progress = progress_for(&app, &task_id);
    let result: AppResult<BootstrapData> = async {
        let plan = modrinth::resolve_modpack(&state.paths, &version_id, &progress).await?;
        let instance = {
            let guard = state.runtime.lock().map_err(|_| lock_err())?;
            let mut name = plan.name.clone();
            let mut counter = 2;
            while guard.store.instances.iter().any(|i| i.name == name) {
                let suffix = format!(" ({counter})");
                let base: String = plan.name.chars().take(60 - suffix.chars().count()).collect();
                name = format!("{base}{suffix}");
                counter += 1;
            }
            let settings = guard.store.settings.clone();
            Instance {
                id: Uuid::new_v4().to_string(),
                name,
                avatar: "default".into(),
                version_id: plan.mc_version.clone(),
                loader: plan.loader.clone(),
                loader_version: plan.loader_version.clone(),
                resolved_version_id: None,
                memory_mb: settings.default_memory_mb,
                created_at: Utc::now().to_rfc3339(),
                last_played: None,
                playtime_secs: 0,
                launch_count: 0,
                skin_id: None,
                optimize_jvm: settings.optimize_jvm,
                custom_jvm_args: Vec::new(),
                resolution: None,
                notes: format!("Модпак «{}» · {}", plan.project_title, plan.version_number),
            }
        };
        let store_snapshot = {
            let guard = state.runtime.lock().map_err(|_| lock_err())?;
            let mut next = guard.store.clone();
            next.instances.push(instance.clone());
            next.settings.active_instance = Some(instance.id.clone());
            next
        };
        state.write_store(&store_snapshot)?;
        {
            let mut guard = state.runtime.lock().map_err(|_| lock_err())?;
            guard.store = store_snapshot;
        }
        if let Err(e) = modrinth::apply_modpack(&state.paths, &instance, &plan, &progress).await {
            if let Ok(mut guard) = state.runtime.lock() {
                guard.store.instances.retain(|i| i.id != instance.id);
                if guard.store.settings.active_instance.as_deref() == Some(instance.id.as_str()) {
                    guard.store.settings.active_instance = guard.store.instances.first().map(|i| i.id.clone());
                }
                let snapshot = guard.store.clone();
                drop(guard);
                let _ = state.write_store(&snapshot);
            }
            let _ = tokio::fs::remove_dir_all(state.paths.instance_dir(&instance.id)).await;
            return Err(e);
        }
        state.bootstrap()
    }
    .await;

    match result {
        Ok(data) => Ok(data),
        Err(e) => {
            let message = e.to_string();
            progress.fail("Установка модпака не удалась", &message);
            Err(message)
        }
    }
}

// ------------------------------ Skins ------------------------------

#[tauri::command]
async fn skins_search(
    state: State<'_, AppState>,
    mode: Option<String>,
    query: Option<String>,
    page: Option<u32>,
    limit: Option<u32>,
) -> Result<SkinSearchResult, String> {
    let paths = state.paths.clone();
    let active_hash = state
        .settings_snapshot()
        .active_skin
        .map(|s| s.hash);
    skins::search_skins(
        &paths,
        mode.as_deref().unwrap_or("trending7"),
        query.as_deref().unwrap_or(""),
        page.unwrap_or(1),
        limit.unwrap_or(24),
        active_hash.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn skins_tags() -> Result<Vec<SkinTag>, String> {
    skins::fetch_skin_tags().await.map_err(|e| e.to_string())
}

#[tauri::command]
fn skins_list_saved(state: State<'_, AppState>) -> Vec<SavedSkin> {
    skins::read_saved_skins(&state.paths)
}

#[tauri::command]
async fn skins_read_data(state: State<'_, AppState>, id_or_hash: String) -> Result<String, String> {
    let paths = state.paths.clone();
    skins::read_skin_data_url(&paths, &id_or_hash)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn skins_save(
    state: State<'_, AppState>,
    hash: String,
    name: String,
    variant: Option<String>,
    source: Option<String>,
) -> Result<SavedSkin, String> {
    let paths = state.paths.clone();
    skins::save_skin_from_hash(
        &paths,
        &hash,
        &name,
        variant.as_deref().unwrap_or("classic"),
        source.as_deref().unwrap_or("crafty"),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn skins_import(
    state: State<'_, AppState>,
    name: String,
    variant: Option<String>,
    png_base64: String,
) -> Result<SavedSkin, String> {
    let paths = state.paths.clone();
    skins::import_local_skin(
        &paths,
        &name,
        variant.as_deref().unwrap_or("classic"),
        &png_base64,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn skins_delete(state: State<'_, AppState>, skin_id: String) -> Result<Vec<SavedSkin>, String> {
    let list = skins::delete_saved_skin(&state.paths, &skin_id).map_err(|e| e.to_string())?;
    let deleted_id = skin_id.trim().to_ascii_lowercase();
    let clear_active = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard
            .store
            .settings
            .active_skin
            .as_ref()
            .map(|a| a.id == deleted_id)
            .unwrap_or(false)
            || guard
                .store
                .instances
                .iter()
                .any(|i| i.skin_id.as_deref() == Some(deleted_id.as_str()))
    };
    if clear_active {
        let active_png = state.paths.skins_dir().join("active.png");
        let snapshot = {
            let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
            let mut next = guard.store.clone();
            if next.settings.active_skin.as_ref().map(|a| a.id == deleted_id).unwrap_or(false) {
                let _ = std::fs::remove_file(&active_png);
                next.settings.active_skin = None;
            }
            for inst in &mut next.instances {
                if inst.skin_id.as_deref() == Some(deleted_id.as_str()) {
                    inst.skin_id = None;
                }
            }
            next
        };
        if state.write_store(&snapshot).is_ok() {
            if let Ok(mut guard) = state.runtime.lock() {
                guard.store = snapshot;
            }
        }
    }
    Ok(list)
}

#[tauri::command]
async fn skins_export(
    state: State<'_, AppState>,
    hash_or_id: String,
    name: String,
) -> Result<String, String> {
    let paths = state.paths.clone();
    skins::export_skin_to_downloads(&paths, &hash_or_id, &name)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn skins_apply(
    state: State<'_, AppState>,
    hash_or_id: String,
    name: String,
    variant: Option<String>,
    source: Option<String>,
) -> Result<ApplySkinOutcome, String> {
    let paths = state.paths.clone();
    let variant_norm = skins::normalize_variant(variant.as_deref().unwrap_or("classic")).to_string();
    let bytes = skins::fetch_skin_png_bytes(&paths, &hash_or_id)
        .await
        .map_err(|e| e.to_string())?;

    let (session_opt, session_gen, settings) = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        (guard.session.clone(), guard.session_gen, guard.store.settings.clone())
    };

    let mut applied_online = false;
    if let Some(session) = session_opt {
        if session.kind == "microsoft" {
            let fresh = auth::ensure_fresh_session(session, &settings)
                .await
                .map_err(|e| e.to_string())?;
            skins::upload_skin_to_minecraft(&fresh.access_token, &variant_norm, &bytes)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok(mut guard) = state.runtime.lock() {
                if guard.session_gen == session_gen {
                    guard.session = Some(fresh);
                }
            }
            applied_online = true;
        }
    }

    let saved = skins::save_skin_from_hash(
        &paths,
        &hash_or_id,
        &name,
        &variant_norm,
        source.as_deref().unwrap_or(""),
    )
    .await
    .map_err(|e| e.to_string())?;

    skins::write_active_skin_copy(&paths, &bytes).map_err(|e| e.to_string())?;
    let active_skin = ActiveSkin {
        id: saved.id,
        name: saved.name,
        hash: saved.hash,
        variant: variant_norm,
        source: saved.source,
        applied_at: Utc::now().to_rfc3339(),
        applied_online,
    };
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        next.settings.active_skin = Some(active_skin.clone());
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store = snapshot;
    }
    let message = if applied_online {
        "Скин загружен и применён в вашем Microsoft-аккаунте Minecraft.".to_string()
    } else {
        "Скин сохранён локально и автоматически подключится в одиночном мире при запуске игры (через ресурспак Helios или CustomSkinLoader/OfflineSkins). Для отображения другим на онлайн-серверах нужен вход через Microsoft.".to_string()
    };
    Ok(ApplySkinOutcome {
        applied_online,
        active_skin,
        message,
    })
}

#[tauri::command]
fn skins_open_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.paths.skins_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        std::process::Command::new(system_exe("explorer.exe"))
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть папку скинов: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err("Открытие папки поддерживается только в Windows-сборке".into())
    }
}

// ------------------------------ New Helios features ------------------------------

#[tauri::command]
async fn check_updates(state: State<'_, AppState>) -> Result<UpdateCheckResult, String> {
    let repo = state.settings_snapshot().update_repo;
    updates::check_for_updates(&repo)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_and_run_update(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    let repo = state.settings_snapshot().update_repo;
    let progress = progress_for(&app, &task_id);
    let installer = match updates::download_update_installer(&state.paths, &repo, &progress).await {
        Ok(p) => p,
        Err(e) => {
            let msg = e.to_string();
            progress.fail("Обновление не удалось", &msg);
            return Err(msg);
        }
    };
    #[cfg(windows)]
    {
        std::process::Command::new(&installer)
            .spawn()
            .map_err(|e| format!("Не удалось запустить установщик: {e}"))?;
        let app_handle = app.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            app_handle.exit(0);
        });
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = installer;
        Err("Автоматический запуск установщика поддерживается только на Windows".into())
    }
}

#[tauri::command]
fn save_update_repo(state: State<'_, AppState>, repo: String) -> Result<BootstrapData, String> {
    let cleaned = to_err(updates::validate_repo(&repo))?;
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        next.settings.update_repo = cleaned;
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store = snapshot;
    }
    to_err(state.bootstrap())
}

#[tauri::command]
fn analyze_crash(state: State<'_, AppState>, instance_id: String) -> Result<CrashAnalysis, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    Ok(crash::analyze_instance_crash(&state.paths, &instance_id, &inst.loader))
}

#[tauri::command]
async fn check_mod_updates(state: State<'_, AppState>, instance_id: String) -> Result<Vec<ModUpdateCandidate>, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    modrinth::check_mod_updates(&state.paths, &inst)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_all_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    task_id: String,
) -> Result<ModUpdateOutcome, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед обновлением модов".into());
    }
    if state.runtime.lock().map(|g| g.launching.contains(&instance_id) || g.busy.contains(&instance_id)).unwrap_or(false) {
        return Err("Подождите завершения текущей операции с инстансом".into());
    }
    let auto_backup = state.settings_snapshot().auto_backup_worlds;
    let progress = progress_for(&app, &task_id);
    match modrinth::update_all_mods(&state.paths, &inst, auto_backup, &progress).await {
        Ok(out) => Ok(out),
        Err(e) => {
            let msg = e.to_string();
            progress.fail("Не удалось обновить моды", &msg);
            Err(msg)
        }
    }
}

#[tauri::command]
fn list_mod_backups(state: State<'_, AppState>, instance_id: String) -> Result<Vec<ModBackupInfo>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    Ok(modrinth::list_mod_backups(&state.paths, &instance_id))
}

#[tauri::command]
fn rollback_mod_backup(
    state: State<'_, AppState>,
    instance_id: String,
    backup_id: String,
) -> Result<Vec<InstalledMod>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед откатом модов".into());
    }
    modrinth::rollback_mod_backup(&state.paths, &instance_id, &backup_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_preset_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    presets: Vec<String>,
    task_id: String,
) -> Result<PresetOutcome, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    let progress = progress_for(&app, &task_id);
    match modrinth::install_preset_mods(&state.paths, &inst, &presets, &progress).await {
        Ok(out) => Ok(out),
        Err(e) => {
            let msg = e.to_string();
            progress.fail("Установка пресетов не удалась", &msg);
            Err(msg)
        }
    }
}

#[tauri::command]
fn list_worlds(state: State<'_, AppState>, instance_id: String) -> Result<Vec<WorldInfo>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    Ok(worlds::list_worlds(&state.paths, &instance_id))
}

#[tauri::command]
async fn backup_world(
    state: State<'_, AppState>,
    instance_id: String,
    world_folder: String,
) -> Result<WorldBackup, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед созданием копии мира".into());
    }
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || worlds::backup_world(&paths, &instance_id, &world_folder, "manual"))
        .await
        .map_err(|e| format!("Ошибка резервного копирования: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_world_backups(state: State<'_, AppState>, instance_id: String) -> Result<Vec<WorldBackup>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    Ok(worlds::list_world_backups(&state.paths, &instance_id))
}

#[tauri::command]
async fn restore_world_backup(
    state: State<'_, AppState>,
    instance_id: String,
    backup_id: String,
) -> Result<WorldInfo, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед восстановлением мира".into());
    }
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || worlds::restore_world_backup(&paths, &instance_id, &backup_id))
        .await
        .map_err(|e| format!("Ошибка восстановления мира: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_world_backup(
    state: State<'_, AppState>,
    instance_id: String,
    backup_id: String,
) -> Result<Vec<WorldBackup>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    worlds::delete_world_backup(&state.paths, &instance_id, &backup_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_screenshots(state: State<'_, AppState>, instance_id: String) -> Result<Vec<ScreenshotInfo>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    Ok(worlds::list_screenshots(&state.paths, &instance_id))
}

#[tauri::command]
fn read_screenshot_data(
    state: State<'_, AppState>,
    instance_id: String,
    filename: String,
) -> Result<String, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    worlds::read_screenshot_data_url(&state.paths, &instance_id, &filename)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn copy_screenshot(
    state: State<'_, AppState>,
    instance_id: String,
    filename: String,
) -> Result<(), String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    let path = worlds::screenshot_path(&state.paths, &instance_id, &filename).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || system::copy_image_to_clipboard(&path))
        .await
        .map_err(|e| format!("Ошибка копирования: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_screenshot(
    state: State<'_, AppState>,
    instance_id: String,
    filename: String,
) -> Result<Vec<ScreenshotInfo>, String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    worlds::delete_screenshot(&state.paths, &instance_id, &filename)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_screenshots_folder(state: State<'_, AppState>, instance_id: String) -> Result<(), String> {
    state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    let dir = state.paths.instance_dir(&instance_id).join("screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        std::process::Command::new(system_exe("explorer.exe"))
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть папку скриншотов: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err("Открытие папки поддерживается только в Windows-сборке".into())
    }
}

#[tauri::command]
fn save_server(
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    address: String,
    instance_id: Option<String>,
) -> Result<BootstrapData, String> {
    let clean_name = name.trim().to_string();
    if clean_name.is_empty() || clean_name.chars().count() > 48 {
        return Err("Название сервера должно быть от 1 до 48 символов".into());
    }
    let (_, _, normalized) = servers::parse_server_address(&address).map_err(|e| e.to_string())?;
    let inst_ref = instance_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        if let Some(target_id) = id.as_deref().filter(|s| !s.is_empty()) {
            if let Some(existing) = next.settings.servers.iter_mut().find(|s| s.id == target_id) {
                existing.name = clean_name;
                existing.address = normalized;
                existing.instance_id = inst_ref;
            } else {
                return Err("Сервер не найден".into());
            }
        } else {
            if next.settings.servers.len() >= 40 {
                return Err("Можно сохранить не более 40 серверов".into());
            }
            next.settings.servers.push(FavoriteServer {
                id: Uuid::new_v4().to_string(),
                name: clean_name,
                address: normalized,
                instance_id: inst_ref,
            });
        }
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store = snapshot;
    }
    to_err(state.bootstrap())
}

#[tauri::command]
fn delete_server(state: State<'_, AppState>, id: String) -> Result<BootstrapData, String> {
    let snapshot = {
        let guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let mut next = guard.store.clone();
        next.settings.servers.retain(|s| s.id != id);
        next
    };
    to_err(state.write_store(&snapshot))?;
    {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        guard.store = snapshot;
    }
    to_err(state.bootstrap())
}

#[tauri::command]
async fn ping_server(address: String) -> ServerPingResult {
    servers::ping_server(address).await
}

#[tauri::command]
async fn export_instance_mrpack(
    state: State<'_, AppState>,
    instance_id: String,
    include_worlds: bool,
) -> Result<Option<String>, String> {
    let inst = state
        .find_instance(&instance_id)
        .ok_or_else(|| "Инстанс не найден".to_string())?;
    if state.is_running(&instance_id) {
        return Err("Закройте игру перед экспортом сборки".into());
    }
    let default_name = inst.name.clone();
    let chosen = tokio::task::spawn_blocking(move || system::pick_mrpack_save_dialog(&default_name))
        .await
        .map_err(|e| format!("Ошибка диалога сохранения: {e}"))?
        .map_err(|e| e.to_string())?;
    let Some(path_str) = chosen else {
        return Ok(None);
    };
    let out_path = std::path::PathBuf::from(&path_str);
    modrinth::export_instance_mrpack(&state.paths, &inst, out_path, include_worlds)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Some(path_str))
}

#[tauri::command]
async fn import_instance_mrpack(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Option<BootstrapData>, String> {
    let chosen = tokio::task::spawn_blocking(system::pick_mrpack_open_dialog)
        .await
        .map_err(|e| format!("Ошибка диалога выбора файла: {e}"))?
        .map_err(|e| e.to_string())?;
    let Some(path_str) = chosen else {
        return Ok(None);
    };
    let progress = progress_for(&app, &task_id);
    let result: AppResult<BootstrapData> = async {
        let plan = modrinth::resolve_local_mrpack(std::path::Path::new(&path_str))?;
        let instance = {
            let guard = state.runtime.lock().map_err(|_| lock_err())?;
            let mut name = plan.name.clone();
            let mut counter = 2;
            while guard.store.instances.iter().any(|i| i.name == name) {
                let suffix = format!(" ({counter})");
                let base: String = plan.name.chars().take(60 - suffix.chars().count()).collect();
                name = format!("{base}{suffix}");
                counter += 1;
            }
            let settings = guard.store.settings.clone();
            Instance {
                id: Uuid::new_v4().to_string(),
                name,
                avatar: "default".into(),
                version_id: plan.mc_version.clone(),
                loader: plan.loader.clone(),
                loader_version: plan.loader_version.clone(),
                resolved_version_id: None,
                memory_mb: settings.default_memory_mb,
                created_at: Utc::now().to_rfc3339(),
                last_played: None,
                playtime_secs: 0,
                launch_count: 0,
                skin_id: None,
                optimize_jvm: settings.optimize_jvm,
                custom_jvm_args: Vec::new(),
                resolution: None,
                notes: if plan.summary.trim().is_empty() {
                    "Импортировано из файла .mrpack".to_string()
                } else {
                    plan.summary.chars().take(600).collect()
                },
            }
        };
        let store_snapshot = {
            let guard = state.runtime.lock().map_err(|_| lock_err())?;
            let mut next = guard.store.clone();
            next.instances.push(instance.clone());
            next.settings.active_instance = Some(instance.id.clone());
            next
        };
        state.write_store(&store_snapshot)?;
        {
            let mut guard = state.runtime.lock().map_err(|_| lock_err())?;
            guard.store = store_snapshot;
        }
        if let Err(e) = modrinth::apply_modpack(&state.paths, &instance, &plan, &progress).await {
            if let Ok(mut guard) = state.runtime.lock() {
                guard.store.instances.retain(|i| i.id != instance.id);
                if guard.store.settings.active_instance.as_deref() == Some(instance.id.as_str()) {
                    guard.store.settings.active_instance = guard.store.instances.first().map(|i| i.id.clone());
                }
                let snapshot = guard.store.clone();
                drop(guard);
                let _ = state.write_store(&snapshot);
            }
            let _ = tokio::fs::remove_dir_all(state.paths.instance_dir(&instance.id)).await;
            return Err(e);
        }
        state.bootstrap()
    }
    .await;
    match result {
        Ok(data) => Ok(Some(data)),
        Err(e) => {
            let msg = e.to_string();
            progress.fail("Импорт сборки не удался", &msg);
            Err(msg)
        }
    }
}

#[tauri::command]
fn set_instance_skin(
    state: State<'_, AppState>,
    instance_id: String,
    skin_id: Option<String>,
) -> Result<BootstrapData, String> {
    let cleaned = match skin_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Some(crate::core::paths::safe_id(s).map_err(|e| e.to_string())?),
        None => None,
    };
    let snapshot = {
        let mut guard = state.runtime.lock().map_err(|_| lock_err().to_string())?;
        let slot = guard
            .store
            .instances
            .iter_mut()
            .find(|i| i.id == instance_id)
            .ok_or_else(|| "Инстанс не найден".to_string())?;
        slot.skin_id = cleaned;
        guard.store.clone()
    };
    to_err(state.write_store(&snapshot))?;
    to_err(state.bootstrap())
}

// ------------------------------ App entry ------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let base = Paths::default_base();
    let state = AppState::load(base).expect("не удалось инициализировать хранилище Helios");
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            window_control,
            open_external,
            open_instance_folder,
            create_instance,
            update_instance,
            delete_instance,
            duplicate_instance,
            set_active_instance,
            get_versions,
            get_loader_versions,
            auth_start_device,
            auth_poll_device,
            auth_offline,
            auth_logout,
            save_settings,
            save_ms_client_id,
            launch_instance,
            stop_game,
            read_game_log,
            modrinth_search,
            modrinth_project,
            modrinth_versions,
            install_mod,
            auto_install_missing_mod,
            list_instance_mods,
            disable_mod,
            remove_mod,
            get_modpack_meta,
            install_modpack,
            skins_search,
            skins_tags,
            skins_list_saved,
            skins_read_data,
            skins_save,
            skins_import,
            skins_delete,
            skins_export,
            skins_apply,
            skins_open_folder,
            check_updates,
            download_and_run_update,
            save_update_repo,
            analyze_crash,
            check_mod_updates,
            update_all_mods,
            list_mod_backups,
            rollback_mod_backup,
            install_preset_mods,
            list_worlds,
            backup_world,
            list_world_backups,
            restore_world_backup,
            delete_world_backup,
            list_screenshots,
            read_screenshot_data,
            copy_screenshot,
            delete_screenshot,
            open_screenshots_folder,
            save_server,
            delete_server,
            ping_server,
            export_instance_mrpack,
            import_instance_mrpack,
            set_instance_skin
        ])
        .run(tauri::generate_context!())
        .expect("критическая ошибка при запуске Helios");
}
