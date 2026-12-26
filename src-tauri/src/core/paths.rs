use crate::core::error::{AppError, AppResult};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

pub fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

pub fn has_invalid_windows_chars(s: &str) -> bool {
    s.chars().any(|c| {
        c.is_control()
            || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    })
}

pub fn safe_id(id: &str) -> AppResult<String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || trimmed.contains("..")
        || trimmed.ends_with('.')
        || trimmed.ends_with(' ')
        || trimmed.starts_with('.')
        || is_windows_reserved_name(trimmed)
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
    {
        return Err(AppError::msg(format!("Некорректный идентификатор: {id}")));
    }
    Ok(trimmed.to_string())
}

pub fn is_symlink_or_reparse(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!("{stem}.{}.{ext}.tmp", Uuid::new_v4().simple()));
    if let Err(err) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
    let mut last_err = None;
    for attempt in 0..5 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(25 * (attempt + 1)));
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last_err
        .map(AppError::from)
        .unwrap_or_else(|| AppError::msg("Не удалось атомарно сохранить файл")))
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub base: PathBuf,
}

impl Paths {
    pub fn new(base: PathBuf) -> Self {
        let paths = Self { base };
        let _ = paths.ensure();
        paths
    }

    pub fn default_base() -> PathBuf {
        if let Ok(home) = std::env::var("HELIOS_HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home);
            }
        }
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Helios")
    }

    pub fn ensure(&self) -> AppResult<()> {
        for dir in [
            self.base.clone(),
            self.cache_dir(),
            self.meta_dir(),
            self.shared_dir(),
            self.versions_dir(),
            self.libraries_dir(),
            self.assets_dir(),
            self.runtimes_dir(),
            self.instances_dir(),
            self.skins_dir(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn settings_file(&self) -> PathBuf {
        self.base.join("helios.json")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.base.join("cache")
    }

    pub fn meta_dir(&self) -> PathBuf {
        self.base.join("meta")
    }

    pub fn version_json_cache(&self, version_id: &str) -> PathBuf {
        self.meta_dir().join("versions").join(format!("{version_id}.json"))
    }

    pub fn shared_dir(&self) -> PathBuf {
        self.base.join("shared")
    }

    pub fn shared_file(&self, name: &str) -> PathBuf {
        self.shared_dir().join(name)
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.shared_dir().join("versions")
    }

    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions_dir().join(id)
    }

    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }

    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }

    pub fn libraries_dir(&self) -> PathBuf {
        self.shared_dir().join("libraries")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.shared_dir().join("assets")
    }

    pub fn asset_indexes_dir(&self) -> PathBuf {
        self.assets_dir().join("indexes")
    }

    pub fn asset_objects_dir(&self) -> PathBuf {
        self.assets_dir().join("objects")
    }

    pub fn asset_index_file(&self, id: &str) -> PathBuf {
        self.asset_indexes_dir().join(format!("{id}.json"))
    }

    pub fn runtimes_dir(&self) -> PathBuf {
        self.shared_dir().join("runtimes")
    }

    pub fn runtime_dir(&self, component: &str) -> PathBuf {
        self.runtimes_dir().join(component)
    }

    pub fn natives_dir(&self, version_id: &str) -> PathBuf {
        self.shared_dir().join("natives").join(version_id)
    }

    pub fn instances_dir(&self) -> PathBuf {
        self.base.join("instances")
    }

    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances_dir().join(id)
    }

    pub fn installer_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("installers")
    }

    pub fn download_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("downloads")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.base.join("logs")
    }

    pub fn skins_dir(&self) -> PathBuf {
        self.base.join("skins")
    }

    pub fn skins_index_file(&self) -> PathBuf {
        self.skins_dir().join("skins.json")
    }

    pub fn local_servers_dir(&self) -> PathBuf {
        self.base.join("local_servers")
    }

    pub fn local_server_dir(&self, server_id: &str) -> PathBuf {
        self.local_servers_dir().join(server_id)
    }

    pub fn server_manifests_dir(&self) -> PathBuf {
        self.base.join("server_manifests")
    }

    pub fn safe_relative(&self, root: &Path, relative: &str) -> AppResult<PathBuf> {
        if relative.is_empty() || relative.contains('\0') {
            return Err(AppError::msg("Некорректный относительный путь"));
        }
        let rel = Path::new(relative);
        if rel.is_absolute() {
            return Err(AppError::msg("Абсолютный путь запрещён"));
        }
        let mut norm = PathBuf::new();
        let mut has_normal = false;
        for component in rel.components() {
            match component {
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(AppError::msg("Путь выходит за пределы каталога"));
                }
                Component::CurDir => continue,
                Component::Normal(seg) => {
                    let s = seg
                        .to_str()
                        .ok_or_else(|| AppError::msg("Некорректное имя пути"))?;
                    if s.is_empty()
                        || s.ends_with('.')
                        || s.ends_with(' ')
                        || has_invalid_windows_chars(s)
                        || is_windows_reserved_name(s)
                    {
                        return Err(AppError::msg("Недопустимый сегмент пути"));
                    }
                    has_normal = true;
                    norm.push(s);
                }
            }
        }
        if !has_normal {
            return Err(AppError::msg("Путь не должен указывать на корень каталога"));
        }
        let mut cursor = root.to_path_buf();
        if is_symlink_or_reparse(&cursor) {
            return Err(AppError::msg("Корневой каталог является ссылкой"));
        }
        for comp in norm.components() {
            cursor.push(comp);
            if is_symlink_or_reparse(&cursor) {
                return Err(AppError::msg("Обнаружена символическая ссылка в пути"));
            }
        }
        if let Ok(canon_root) = std::fs::canonicalize(root) {
            let mut probe = cursor.clone();
            while !probe.exists() {
                if let Some(parent) = probe.parent() {
                    probe = parent.to_path_buf();
                } else {
                    break;
                }
            }
            if let Ok(canon_probe) = std::fs::canonicalize(&probe) {
                if !canon_probe.starts_with(&canon_root) {
                    return Err(AppError::msg("Путь выходит за пределы каталога"));
                }
            }
        }
        Ok(root.join(norm))
    }
}

pub fn sanitize_filename(name: &str) -> AppResult<String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || has_invalid_windows_chars(name)
        || is_windows_reserved_name(name)
    {
        return Err(AppError::msg("Некорректное имя файла"));
    }
    Ok(name.to_string())
}
