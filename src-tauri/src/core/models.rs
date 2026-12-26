use serde::{Deserialize, Serialize};

pub const LAUNCHER_VERSION: &str = "1.0.4";

fn default_true() -> bool {
    true
}

fn default_memory() -> u32 {
    4096
}

fn default_loader() -> String {
    "vanilla".to_string()
}

fn default_avatar() -> String {
    "default".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    #[serde(default = "default_avatar")]
    pub avatar: String,
    pub version_id: String,
    #[serde(default = "default_loader")]
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub resolved_version_id: Option<String>,
    #[serde(default = "default_memory")]
    pub memory_mb: u32,
    pub created_at: String,
    #[serde(default)]
    pub last_played: Option<String>,
    #[serde(default)]
    pub playtime_secs: u64,
    #[serde(default)]
    pub launch_count: u64,
    #[serde(default)]
    pub skin_id: Option<String>,
    #[serde(default = "default_true")]
    pub optimize_jvm: bool,
    #[serde(default)]
    pub custom_jvm_args: Vec<String>,
    #[serde(default)]
    pub resolution: Option<Resolution>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct StoredProfile {
    /// "offline" or "microsoft". Tokens are never written to disk.
    pub kind: String,
    pub name: String,
    pub uuid: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSkin {
    pub id: String,
    pub name: String,
    pub hash: String,
    pub variant: String,
    pub source: String,
    pub applied_at: String,
    #[serde(default)]
    pub applied_online: bool,
}

fn default_server_kind() -> String {
    "companion".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteServer {
    pub id: String,
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub instance_id: Option<String>,
    /// "companion" (Aternos / any MC server) | "exaroton" | "pterodactyl" | "sftp" | "folder" | "local"
    #[serde(default = "default_server_kind")]
    pub kind: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub remote_id: Option<String>,
    #[serde(default)]
    pub panel_url: Option<String>,
    #[serde(default)]
    pub remote_dir: Option<String>,
    #[serde(default)]
    pub local_mods_dir: Option<String>,
    #[serde(default)]
    pub sftp_host: Option<String>,
    #[serde(default)]
    pub sftp_port: Option<u16>,
    #[serde(default)]
    pub sftp_user: Option<String>,
    #[serde(default)]
    pub sftp_key_path: Option<String>,
    #[serde(default)]
    pub local_software: Option<String>,
    #[serde(default)]
    pub local_mc_version: Option<String>,
    #[serde(default)]
    pub local_loader_version: Option<String>,
    #[serde(default)]
    pub local_memory_mb: Option<u32>,
    /// Computed runtime flag — raw tokens are stored encrypted via DPAPI in server_secrets.bin.
    #[serde(default)]
    pub has_token: bool,
    #[serde(default)]
    pub cached_manifest_at: Option<String>,
}

fn default_theme() -> String {
    "observatory".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_memory")]
    pub default_memory_mb: u32,
    #[serde(default)]
    pub java_path: Option<String>,
    #[serde(default)]
    pub ms_client_id: String,
    #[serde(default = "default_true")]
    pub optimize_jvm: bool,
    #[serde(default = "default_true")]
    pub liquid_glass: bool,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default = "default_true")]
    pub show_cosmos: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub active_instance: Option<String>,
    #[serde(default)]
    pub stored_profile: Option<StoredProfile>,
    #[serde(default)]
    pub offline_license_confirmed: bool,
    #[serde(default)]
    pub active_skin: Option<ActiveSkin>,
    #[serde(default)]
    pub update_repo: String,
    #[serde(default = "default_true")]
    pub auto_backup_worlds: bool,
    #[serde(default)]
    pub servers: Vec<FavoriteServer>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_memory_mb: 4096,
            java_path: None,
            ms_client_id: String::new(),
            optimize_jvm: true,
            liquid_glass: true,
            reduce_motion: false,
            show_cosmos: true,
            theme: default_theme(),
            active_instance: None,
            stored_profile: None,
            offline_license_confirmed: false,
            active_skin: None,
            update_repo: String::new(),
            auto_backup_worlds: true,
            servers: Vec::new(),
        }
    }
}

impl Settings {
    pub fn effective_client_id(&self) -> String {
        if !self.ms_client_id.trim().is_empty() {
            return self.ms_client_id.trim().to_string();
        }
        std::env::var("HELIOS_MS_CLIENT_ID")
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct StoreFile {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub instances: Vec<Instance>,
}

/// Runtime session. Secrets live in memory only and are never serialized to the webview.
#[derive(Clone, Debug)]
pub struct Session {
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
    pub xuid: Option<String>,
    pub expires_at: Option<i64>,
    pub refresh_token: Option<String>,
    pub owns_license: bool,
    pub client_id: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub logged_in: bool,
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub offline: bool,
    pub owns_license: bool,
    pub session_expires_at: Option<i64>,
    pub remembered_name: Option<String>,
    pub remembered_kind: Option<String>,
}

impl Session {
    pub fn offline(name: &str, uuid: &str) -> Self {
        Self {
            kind: "offline".into(),
            name: name.into(),
            uuid: uuid.into(),
            access_token: "0".into(),
            user_type: "legacy".into(),
            xuid: None,
            expires_at: None,
            refresh_token: None,
            owns_license: true,
            client_id: None,
        }
    }

    pub fn view(&self) -> AccountView {
        AccountView {
            logged_in: true,
            kind: self.kind.clone(),
            name: self.name.clone(),
            uuid: self.uuid.clone(),
            offline: self.kind == "offline",
            owns_license: self.owns_license,
            session_expires_at: self.expires_at,
            remembered_name: None,
            remembered_kind: None,
        }
    }
}

impl AccountView {
    pub fn logged_out(remembered: Option<&StoredProfile>) -> Self {
        Self {
            logged_in: false,
            kind: String::new(),
            name: String::new(),
            uuid: String::new(),
            offline: false,
            owns_license: false,
            session_expires_at: None,
            remembered_name: remembered.map(|p| p.name.clone()),
            remembered_kind: remembered.map(|p| p.kind.clone()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingDevice {
    pub device_code: String,
    pub interval: u64,
    pub expires_at: i64,
    pub client_id: String,
}

#[derive(Clone, Debug)]
pub struct RunningGame {
    pub pid: u32,
    pub started_at: i64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RunningView {
    pub instance_id: String,
    pub pid: u32,
    pub started_at: i64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapData {
    pub instances: Vec<Instance>,
    pub settings: Settings,
    pub account: AccountView,
    pub running: Vec<RunningView>,
    pub launcher_version: String,
    pub shared_dir: String,
    pub base_dir: String,
    pub platform: String,
    pub system_memory: crate::core::system::SystemMemoryInfo,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub stage: String,
    pub label: String,
    pub current: u64,
    pub total: u64,
    pub percent: f64,
    pub indeterminate: bool,
    pub done: bool,
    pub error: Option<String>,
}
