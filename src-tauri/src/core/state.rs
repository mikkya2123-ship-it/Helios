use crate::core::error::AppResult;
use crate::core::models::{
    AccountView, BootstrapData, Instance, PendingDevice, RunningGame, RunningView, Session,
    Settings, StoreFile, LAUNCHER_VERSION,
};
use crate::core::paths::Paths;
use crate::core::paths::{atomic_write_bytes, safe_id};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

pub struct RunningLocalServer {
    pub pid: u32,
    pub started_at: i64,
    pub stdin: Option<std::sync::Arc<tokio::sync::Mutex<tokio::process::ChildStdin>>>,
    pub logs: std::sync::Arc<Mutex<Vec<String>>>,
}

pub struct Runtime {
    pub store: StoreFile,
    pub session: Option<Session>,
    pub pending_device: Option<PendingDevice>,
    pub running: HashMap<String, RunningGame>,
    pub launching: HashSet<String>,
    pub busy: HashSet<String>,
    pub session_gen: u64,
    pub local_servers: HashMap<String, RunningLocalServer>,
}

pub struct AppState {
    pub paths: Paths,
    pub runtime: Mutex<Runtime>,
    pub save_lock: Mutex<()>,
}

impl AppState {
    pub fn load(base: std::path::PathBuf) -> AppResult<Self> {
        let paths = Paths::new(base);
        let store_file = paths.settings_file();
        let mut had_corrupt = false;
        let mut store = if store_file.exists() {
            match std::fs::read_to_string(&store_file) {
                Ok(text) => match serde_json::from_str::<StoreFile>(&text) {
                    Ok(parsed) => parsed,
                    Err(err) => {
                        had_corrupt = true;
                        let backup = store_file.with_extension(format!(
                            "json.corrupt-{}",
                            chrono::Utc::now().timestamp()
                        ));
                        let _ = std::fs::copy(&store_file, &backup);
                        eprintln!("[helios] failed to parse helios.json ({err}); backed up to {}", backup.display());
                        StoreFile::default()
                    }
                },
                Err(err) => {
                    had_corrupt = true;
                    eprintln!("[helios] failed to read helios.json ({err}); using defaults without overwriting");
                    StoreFile::default()
                }
            }
        } else {
            StoreFile::default()
        };
        store.instances.retain(|i| safe_id(&i.id).is_ok());
        // Keep the active instance pointer consistent after manual edits or deletions.
        let active_ok = store
            .settings
            .active_instance
            .as_ref()
            .map(|id| store.instances.iter().any(|i| &i.id == id))
            .unwrap_or(false);
        if !active_ok {
            store.settings.active_instance = store.instances.first().map(|i| i.id.clone());
        }
        let session = store
            .settings
            .stored_profile
            .as_ref()
            .filter(|p| p.kind == "offline")
            .map(|p| Session::offline(&p.name, &p.uuid));
        let state = Self {
            paths,
            runtime: Mutex::new(Runtime {
                store,
                session,
                pending_device: None,
                running: HashMap::new(),
                launching: HashSet::new(),
                busy: HashSet::new(),
                session_gen: 0,
                local_servers: HashMap::new(),
            }),
            save_lock: Mutex::new(()),
        };
        if !had_corrupt {
            state.save_store()?;
        }
        Ok(state)
    }

    pub fn save_store(&self) -> AppResult<()> {
        let store = {
            let guard = self
                .runtime
                .lock()
                .map_err(|_| crate::core::error::AppError::msg("Внутренняя блокировка состояния повреждена"))?;
            guard.store.clone()
        };
        self.write_store(&store)
    }

    pub fn write_store(&self, store: &StoreFile) -> AppResult<()> {
        let _save_guard = self
            .save_lock
            .lock()
            .map_err(|_| crate::core::error::AppError::msg("Внутренняя блокировка сохранения повреждена"))?;
        let file = self.paths.settings_file();
        let bytes = serde_json::to_vec_pretty(store)?;
        atomic_write_bytes(&file, &bytes)
    }

    pub fn account_view(&self, session: Option<&Session>, store: &StoreFile) -> AccountView {
        match session {
            Some(s) => s.view(),
            None => AccountView::logged_out(store.settings.stored_profile.as_ref()),
        }
    }

    pub fn bootstrap(&self) -> AppResult<BootstrapData> {
        let guard = self
            .runtime
            .lock()
            .map_err(|_| crate::core::error::AppError::msg("Внутренняя блокировка состояния повреждена"))?;
        let mut instances = guard.store.instances.clone();
        let active = guard.store.settings.active_instance.clone();
        instances.sort_by(|a, b| {
            let a_active = active.as_deref() == Some(a.id.as_str());
            let b_active = active.as_deref() == Some(b.id.as_str());
            b_active
                .cmp(&a_active)
                .then_with(|| b.last_played.cmp(&a.last_played))
                .then_with(|| a.created_at.cmp(&b.created_at))
        });
        let running = guard
            .running
            .iter()
            .map(|(id, game)| RunningView {
                instance_id: id.clone(),
                pid: game.pid,
                started_at: game.started_at,
            })
            .collect();
        let mut settings = guard.store.settings.clone();
        for srv in &mut settings.servers {
            srv.has_token = crate::core::secrets::has_server_token(&self.paths, &srv.id);
        }
        Ok(BootstrapData {
            instances,
            settings,
            account: self.account_view(guard.session.as_ref(), &guard.store),
            running,
            launcher_version: LAUNCHER_VERSION.to_string(),
            shared_dir: self.paths.shared_dir().to_string_lossy().to_string(),
            base_dir: self.paths.base.to_string_lossy().to_string(),
            platform: format!("windows-{}", if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }),
            system_memory: crate::core::system::detect_system_memory(),
        })
    }

    pub fn find_instance(&self, id: &str) -> Option<Instance> {
        self.runtime
            .lock()
            .ok()
            .and_then(|g| g.store.instances.iter().find(|i| i.id == id).cloned())
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.runtime
            .lock()
            .map(|g| g.running.contains_key(id))
            .unwrap_or(false)
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.runtime
            .lock()
            .map(|g| g.store.settings.clone())
            .unwrap_or_default()
    }
}
