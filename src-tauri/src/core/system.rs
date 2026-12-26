use crate::core::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemMemoryInfo {
    pub total_mb: u64,
    pub available_mb: u64,
    pub recommended_mb: u64,
    pub safe_max_mb: u64,
}

impl Default for SystemMemoryInfo {
    fn default() -> Self {
        Self::from_totals(16384, 8192)
    }
}

impl SystemMemoryInfo {
    pub fn from_totals(total_mb: u64, available_mb: u64) -> Self {
        let total = total_mb.max(2048);
        let available = available_mb.min(total);
        let recommended = if total <= 4096 {
            2048
        } else if total <= 8192 {
            4096
        } else if total <= 16384 {
            6144
        } else {
            8192
        };
        let reserve = if total <= 4096 {
            1024
        } else if total <= 8192 {
            2048
        } else if total <= 16384 {
            4096
        } else if total <= 32768 {
            6144
        } else {
            8192
        };
        let safe_max = total
            .saturating_sub(reserve)
            .clamp(1024, 32768);
        let safe_max_rounded = (safe_max / 256) * 256;
        let recommended_clamped = recommended.min(safe_max_rounded).max(512);
        Self {
            total_mb: total,
            available_mb: available,
            recommended_mb: recommended_clamped,
            safe_max_mb: safe_max_rounded.max(512),
        }
    }
}

#[cfg(windows)]
pub fn detect_system_memory() -> SystemMemoryInfo {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }

    let mut status = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };

    // SAFETY: `status` is properly initialized with its exact byte size and lives for the call.
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 || status.ull_total_phys == 0 {
        return SystemMemoryInfo::default();
    }
    let total_mb = status.ull_total_phys / (1024 * 1024);
    let avail_mb = status.ull_avail_phys / (1024 * 1024);
    SystemMemoryInfo::from_totals(total_mb, avail_mb)
}

#[cfg(not(windows))]
pub fn detect_system_memory() -> SystemMemoryInfo {
    SystemMemoryInfo::default()
}

#[cfg(windows)]
fn powershell_exe() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    root.join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

#[cfg(windows)]
pub fn copy_image_to_clipboard(path: &Path) -> AppResult<()> {
    use std::os::windows::process::CommandExt;
    if !path.is_file() {
        return Err(AppError::msg("Файл скриншота не найден"));
    }
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$img = $null
try {
  $img = [System.Drawing.Image]::FromFile($env:HELIOS_CLIP_PATH)
  $bmp = New-Object System.Drawing.Bitmap($img)
  [System.Windows.Forms.Clipboard]::SetImage($bmp)
  $bmp.Dispose()
} finally {
  if ($img -ne $null) { $img.Dispose() }
}
"#;
    let output = std::process::Command::new(powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .env("HELIOS_CLIP_PATH", path)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| AppError::msg(format!("Не удалось скопировать изображение: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::msg(format!(
            "Буфер обмена недоступен: {}",
            stderr.trim().chars().take(180).collect::<String>()
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_image_to_clipboard(_path: &Path) -> AppResult<()> {
    Err(AppError::msg(
        "Копирование скриншотов в буфер обмена поддерживается только в Windows-сборке",
    ))
}

#[cfg(windows)]
pub fn pick_mrpack_open_dialog() -> AppResult<Option<String>> {
    use std::os::windows::process::CommandExt;
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = 'Импорт сборки (.mrpack)'
$dlg.Filter = 'Modrinth Modpack (*.mrpack;*.zip)|*.mrpack;*.zip|Все файлы (*.*)|*.*'
$dlg.CheckFileExists = $true
$dlg.Multiselect = $false
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  Write-Output $dlg.FileName
}
"#;
    let output = std::process::Command::new(powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| AppError::msg(format!("Не удалось открыть диалог выбора файла: {e}")))?;
    if !output.status.success() {
        return Err(AppError::msg("Не удалось открыть диалог выбора файла"));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        Ok(None)
    } else {
        Ok(Some(path))
    }
}

#[cfg(not(windows))]
pub fn pick_mrpack_open_dialog() -> AppResult<Option<String>> {
    Err(AppError::msg("Диалог выбора файла поддерживается только в Windows-сборке"))
}

#[cfg(windows)]
pub fn pick_mrpack_save_dialog(default_name: &str) -> AppResult<Option<String>> {
    use std::os::windows::process::CommandExt;
    let safe_default: String = default_name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .take(64)
        .collect();
    let initial_name = if safe_default.is_empty() {
        "helios-pack.mrpack".to_string()
    } else if safe_default.to_ascii_lowercase().ends_with(".mrpack") {
        safe_default
    } else {
        format!("{safe_default}.mrpack")
    };
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.SaveFileDialog
$dlg.Title = 'Экспорт сборки (.mrpack)'
$dlg.Filter = 'Modrinth Modpack (*.mrpack)|*.mrpack'
$dlg.DefaultExt = 'mrpack'
$dlg.AddExtension = $true
$dlg.OverwritePrompt = $true
$dlg.FileName = $env:HELIOS_SAVE_NAME
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  Write-Output $dlg.FileName
}
"#;
    let output = std::process::Command::new(powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .env("HELIOS_SAVE_NAME", initial_name)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| AppError::msg(format!("Не удалось открыть диалог сохранения: {e}")))?;
    if !output.status.success() {
        return Err(AppError::msg("Не удалось открыть диалог сохранения"));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        Ok(None)
    } else {
        Ok(Some(path))
    }
}

#[cfg(not(windows))]
pub fn pick_mrpack_save_dialog(_default_name: &str) -> AppResult<Option<String>> {
    Err(AppError::msg("Диалог сохранения поддерживается только в Windows-сборке"))
}

#[cfg(windows)]
pub fn pick_open_file_dialog(title: &str, filter: &str) -> AppResult<Option<String>> {
    use std::os::windows::process::CommandExt;
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = $env:HELIOS_DLG_TITLE
$dlg.Filter = $env:HELIOS_DLG_FILTER
$dlg.CheckFileExists = $true
$dlg.Multiselect = $false
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  Write-Output $dlg.FileName
}
"#;
    let output = std::process::Command::new(powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .env("HELIOS_DLG_TITLE", title)
        .env("HELIOS_DLG_FILTER", filter)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| AppError::msg(format!("Не удалось открыть диалог выбора файла: {e}")))?;
    if !output.status.success() {
        return Err(AppError::msg("Не удалось открыть диалог выбора файла"));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if path.is_empty() { None } else { Some(path) })
}

#[cfg(not(windows))]
pub fn pick_open_file_dialog(_title: &str, _filter: &str) -> AppResult<Option<String>> {
    Err(AppError::msg("Диалог выбора файла поддерживается только в Windows-сборке"))
}

#[cfg(windows)]
pub fn pick_save_file_dialog(title: &str, filter: &str, default_ext: &str, default_name: &str) -> AppResult<Option<String>> {
    use std::os::windows::process::CommandExt;
    let safe_default: String = default_name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .take(64)
        .collect();
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.SaveFileDialog
$dlg.Title = $env:HELIOS_DLG_TITLE
$dlg.Filter = $env:HELIOS_DLG_FILTER
$dlg.DefaultExt = $env:HELIOS_DLG_EXT
$dlg.AddExtension = $true
$dlg.OverwritePrompt = $true
$dlg.FileName = $env:HELIOS_SAVE_NAME
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  Write-Output $dlg.FileName
}
"#;
    let output = std::process::Command::new(powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .env("HELIOS_DLG_TITLE", title)
        .env("HELIOS_DLG_FILTER", filter)
        .env("HELIOS_DLG_EXT", default_ext)
        .env("HELIOS_SAVE_NAME", safe_default)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| AppError::msg(format!("Не удалось открыть диалог сохранения: {e}")))?;
    if !output.status.success() {
        return Err(AppError::msg("Не удалось открыть диалог сохранения"));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if path.is_empty() { None } else { Some(path) })
}

#[cfg(not(windows))]
pub fn pick_save_file_dialog(_title: &str, _filter: &str, _default_ext: &str, _default_name: &str) -> AppResult<Option<String>> {
    Err(AppError::msg("Диалог сохранения поддерживается только в Windows-сборке"))
}

#[cfg(windows)]
pub fn pick_folder_dialog(description: &str) -> AppResult<Option<String>> {
    use std::os::windows::process::CommandExt;
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = $env:HELIOS_DLG_TITLE
$dlg.ShowNewFolderButton = $true
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  Write-Output $dlg.SelectedPath
}
"#;
    let output = std::process::Command::new(powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .env("HELIOS_DLG_TITLE", description)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| AppError::msg(format!("Не удалось открыть выбор папки: {e}")))?;
    if !output.status.success() {
        return Err(AppError::msg("Не удалось открыть выбор папки"));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if path.is_empty() { None } else { Some(path) })
}

#[cfg(not(windows))]
pub fn pick_folder_dialog(_description: &str) -> AppResult<Option<String>> {
    Err(AppError::msg("Выбор папки поддерживается только в Windows-сборке"))
}

#[cfg(test)]
mod tests {
    use super::SystemMemoryInfo;

    #[test]
    fn memory_recommendation_scales_safely() {
        let low = SystemMemoryInfo::from_totals(4096, 2048);
        assert_eq!(low.recommended_mb, 2048);
        assert_eq!(low.safe_max_mb, 3072);

        let mid = SystemMemoryInfo::from_totals(16384, 9000);
        assert_eq!(mid.recommended_mb, 6144);
        assert_eq!(mid.safe_max_mb, 12288);

        let high = SystemMemoryInfo::from_totals(65536, 40000);
        assert_eq!(high.recommended_mb, 8192);
        assert_eq!(high.safe_max_mb, 32768);
    }
}
