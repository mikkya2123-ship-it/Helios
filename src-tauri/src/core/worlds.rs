use crate::core::error::{AppError, AppResult};
use crate::core::paths::{atomic_write_bytes, is_symlink_or_reparse, sanitize_filename, Paths};
use crate::core::skins::base64_encode;
use chrono::{DateTime, Utc};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_WORLD_BACKUP_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB
const MAX_WORLD_BACKUP_ENTRIES: usize = 25_000;
const MAX_SCREENSHOT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_LEVEL_DAT_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfo {
    pub folder: String,
    pub name: String,
    pub game_mode: String,
    pub hardcore: bool,
    pub seed: Option<String>,
    pub mc_version: String,
    pub last_played: Option<String>,
    pub size_bytes: u64,
    pub icon_data_url: Option<String>,
    pub backup_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorldBackup {
    pub id: String,
    pub world_folder: String,
    pub world_name: String,
    pub filename: String,
    pub created_at: String,
    pub size_bytes: u64,
    pub reason: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotInfo {
    pub filename: String,
    pub size_bytes: u64,
    pub taken_at: String,
}

// --------------------------- Minimal safe NBT reader ---------------------------

struct NbtReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> NbtReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let s = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_be_bytes([s[0], s[1]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let s = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_i64(&mut self) -> Option<i64> {
        let s = self.data.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(i64::from_be_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    fn skip(&mut self, len: usize) -> Option<()> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        self.pos = end;
        Some(())
    }

    fn read_string(&mut self) -> Option<String> {
        let len = self.read_u16()? as usize;
        if len > 4096 {
            return None;
        }
        let s = self.data.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(String::from_utf8_lossy(s).into_owned())
    }
}

#[derive(Default, Debug)]
struct LevelMeta {
    name: Option<String>,
    game_mode: Option<i32>,
    hardcore: bool,
    seed: Option<i64>,
    mc_version: Option<String>,
    last_played_ms: Option<i64>,
}

fn skip_payload(r: &mut NbtReader<'_>, tag: u8, depth: usize) -> Option<()> {
    if depth > 32 {
        return None;
    }
    match tag {
        0 => Some(()),
        1 => r.skip(1),
        2 => r.skip(2),
        3 => r.skip(4),
        4 => r.skip(8),
        5 => r.skip(4),
        6 => r.skip(8),
        7 => {
            let n = r.read_i32()?;
            if !(0..=1_000_000).contains(&n) {
                return None;
            }
            r.skip(n as usize)
        }
        8 => {
            let n = r.read_u16()? as usize;
            r.skip(n)
        }
        9 => {
            let elem_tag = r.read_u8()?;
            let n = r.read_i32()?;
            if !(0..=100_000).contains(&n) {
                return None;
            }
            for _ in 0..n {
                skip_payload(r, elem_tag, depth + 1)?;
            }
            Some(())
        }
        10 => {
            loop {
                let t = r.read_u8()?;
                if t == 0 {
                    break;
                }
                let _name = r.read_string()?;
                skip_payload(r, t, depth + 1)?;
            }
            Some(())
        }
        11 => {
            let n = r.read_i32()?;
            if !(0..=1_000_000).contains(&n) {
                return None;
            }
            r.skip((n as usize).checked_mul(4)?)
        }
        12 => {
            let n = r.read_i32()?;
            if !(0..=1_000_000).contains(&n) {
                return None;
            }
            r.skip((n as usize).checked_mul(8)?)
        }
        _ => None,
    }
}

fn parse_data_compound(r: &mut NbtReader<'_>, meta: &mut LevelMeta) -> Option<()> {
    loop {
        let tag = r.read_u8()?;
        if tag == 0 {
            break;
        }
        let name = r.read_string()?;
        match (name.as_str(), tag) {
            ("LevelName", 8) => meta.name = r.read_string(),
            ("GameType", 3) => meta.game_mode = r.read_i32(),
            ("hardcore", 1) => meta.hardcore = r.read_u8()? != 0,
            ("RandomSeed", 4) => meta.seed = r.read_i64(),
            ("LastPlayed", 4) => meta.last_played_ms = r.read_i64(),
            ("Version", 10) => loop {
                let vt = r.read_u8()?;
                if vt == 0 {
                    break;
                }
                let vn = r.read_string()?;
                if vn == "Name" && vt == 8 {
                    meta.mc_version = r.read_string();
                } else {
                    skip_payload(r, vt, 2)?;
                }
            },
            ("WorldGenSettings", 10) => loop {
                let wt = r.read_u8()?;
                if wt == 0 {
                    break;
                }
                let wn = r.read_string()?;
                if wn == "seed" && wt == 4 {
                    meta.seed = r.read_i64();
                } else {
                    skip_payload(r, wt, 2)?;
                }
            },
            _ => skip_payload(r, tag, 1)?,
        }
    }
    Some(())
}

fn parse_level_dat(path: &Path) -> Option<LevelMeta> {
    let file = std::fs::File::open(path).ok()?;
    let decoder = GzDecoder::new(file);
    let mut bytes = Vec::new();
    decoder.take(MAX_LEVEL_DAT_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_LEVEL_DAT_BYTES {
        return None;
    }
    let mut r = NbtReader::new(&bytes);
    if r.read_u8()? != 10 {
        return None;
    }
    let _root_name = r.read_string()?;
    let mut meta = LevelMeta::default();
    loop {
        let tag = r.read_u8()?;
        if tag == 0 {
            break;
        }
        let name = r.read_string()?;
        if name == "Data" && tag == 10 {
            parse_data_compound(&mut r, &mut meta)?;
            break;
        } else {
            skip_payload(&mut r, tag, 1)?;
        }
    }
    Some(meta)
}

fn dir_size_bounded(dir: &Path, max_entries: usize) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > max_entries {
                return total;
            }
            let p = entry.path();
            if is_symlink_or_reparse(&p) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(p);
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

fn game_mode_name(code: Option<i32>) -> &'static str {
    match code {
        Some(1) => "creative",
        Some(2) => "adventure",
        Some(3) => "spectator",
        _ => "survival",
    }
}

fn read_world_icon(world_dir: &Path) -> Option<String> {
    let icon_path = world_dir.join("icon.png");
    if is_symlink_or_reparse(&icon_path) {
        return None;
    }
    let meta = std::fs::metadata(&icon_path).ok()?;
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return None;
    }
    let bytes = std::fs::read(&icon_path).ok()?;
    if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some(format!("data:image/png;base64,{}", base64_encode(&bytes)))
}

fn backups_dir(paths: &Paths, instance_id: &str) -> PathBuf {
    paths.instance_dir(instance_id).join(".helios").join("world_backups")
}

fn backups_index_file(paths: &Paths, instance_id: &str) -> PathBuf {
    backups_dir(paths, instance_id).join("index.json")
}

fn read_backup_index(paths: &Paths, instance_id: &str) -> Vec<WorldBackup> {
    let file = backups_index_file(paths, instance_id);
    let bdir = backups_dir(paths, instance_id);
    std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<WorldBackup>>(&s).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|b| {
            sanitize_filename(&b.filename)
                .map(|f| bdir.join(f).is_file())
                .unwrap_or(false)
        })
        .collect()
}

fn save_backup_index(paths: &Paths, instance_id: &str, list: &[WorldBackup]) -> AppResult<()> {
    let bytes = serde_json::to_vec_pretty(list)?;
    atomic_write_bytes(&backups_index_file(paths, instance_id), &bytes)
}

pub fn list_worlds(paths: &Paths, instance_id: &str) -> Vec<WorldInfo> {
    let saves = paths.instance_dir(instance_id).join("saves");
    if is_symlink_or_reparse(&saves) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&saves) else {
        return Vec::new();
    };
    let backups = read_backup_index(paths, instance_id);
    let mut backup_counts: HashMap<String, usize> = HashMap::new();
    for b in &backups {
        *backup_counts.entry(b.world_folder.clone()).or_insert(0) += 1;
    }

    let mut worlds = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if is_symlink_or_reparse(&dir) || !dir.is_dir() {
            continue;
        }
        let folder = entry.file_name().to_string_lossy().to_string();
        if sanitize_filename(&folder).is_err() {
            continue;
        }
        let level_dat = dir.join("level.dat");
        if !level_dat.is_file() {
            continue;
        }
        let parsed = parse_level_dat(&level_dat).unwrap_or_default();
        let last_played = parsed
            .last_played_ms
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .map(|d| d.to_rfc3339())
            .or_else(|| {
                std::fs::metadata(&level_dat)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
            });
        let name = parsed
            .name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| folder.clone());
        let backup_count = backup_counts.get(&folder).copied().unwrap_or(0);
        worlds.push(WorldInfo {
            folder,
            name,
            game_mode: game_mode_name(parsed.game_mode).to_string(),
            hardcore: parsed.hardcore,
            seed: parsed.seed.map(|s| s.to_string()),
            mc_version: parsed.mc_version.unwrap_or_default(),
            last_played,
            size_bytes: dir_size_bounded(&dir, 8_000),
            icon_data_url: read_world_icon(&dir),
            backup_count,
        });
    }
    worlds.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.name.cmp(&b.name)));
    worlds
}

fn zip_directory(src: &Path, zip_path: &Path) -> AppResult<(u64, usize)> {
    if let Some(parent) = zip_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = zip_path.with_extension(format!("zip.{}.tmp", Uuid::new_v4().simple()));
    let result = (|| -> AppResult<usize> {
        let out = std::fs::File::create(&tmp)?;
        let mut zip = ZipWriter::new(out);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut stack: Vec<(PathBuf, String)> = vec![(src.to_path_buf(), String::new())];
        let mut count = 0usize;
        let mut total_bytes = 0u64;

        while let Some((cur_dir, prefix)) = stack.pop() {
            for entry in std::fs::read_dir(&cur_dir)? {
                let entry = entry?;
                let path = entry.path();
                if is_symlink_or_reparse(&path) {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case("session.lock") || name.ends_with(".part") {
                    continue;
                }
                let rel = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                let ft = entry.file_type()?;
                if ft.is_dir() {
                    stack.push((path, rel));
                } else if ft.is_file() {
                    count += 1;
                    if count > MAX_WORLD_BACKUP_ENTRIES {
                        return Err(AppError::msg("В мире слишком много файлов для копии"));
                    }
                    let mut f = std::fs::File::open(&path)?;
                    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                    total_bytes = total_bytes.saturating_add(len);
                    if total_bytes > MAX_WORLD_BACKUP_BYTES {
                        return Err(AppError::msg("Мир превышает 1 ГБ — сделайте копию вручную через папку сборки"));
                    }
                    zip.start_file(&rel, opts)
                        .map_err(|e| AppError::msg(format!("Ошибка упаковки файла мира: {e}")))?;
                    std::io::copy(&mut f, &mut zip)?;
                }
            }
        }
        zip.finish()
            .map_err(|e| AppError::msg(format!("Не удалось завершить архив копии: {e}")))?;
        Ok(count)
    })();

    let count = match result {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    if let Err(e) = std::fs::rename(&tmp, zip_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    let size = std::fs::metadata(zip_path).map(|m| m.len()).unwrap_or(0);
    Ok((size, count))
}

pub fn backup_world(
    paths: &Paths,
    instance_id: &str,
    world_folder: &str,
    reason: &str,
) -> AppResult<WorldBackup> {
    let safe_folder = sanitize_filename(world_folder)?;
    let saves = paths.instance_dir(instance_id).join("saves");
    let world_dir = paths.safe_relative(&saves, &safe_folder)?;
    if !world_dir.is_dir() {
        return Err(AppError::msg("Папка мира не найдена"));
    }
    let world_name = parse_level_dat(&world_dir.join("level.dat"))
        .and_then(|m| m.name)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| safe_folder.clone());

    let id = Uuid::new_v4().simple().to_string()[..12].to_string();
    let ts = Utc::now().format("%Y%m%d-%H%M%S");
    let slug: String = safe_folder
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(28)
        .collect();
    let filename = sanitize_filename(&format!("{slug}-{ts}-{id}.zip"))?;
    let dest = backups_dir(paths, instance_id).join(&filename);
    let (size_bytes, _) = zip_directory(&world_dir, &dest)?;

    let record = WorldBackup {
        id,
        world_folder: safe_folder,
        world_name,
        filename,
        created_at: Utc::now().to_rfc3339(),
        size_bytes,
        reason: if reason == "auto-mod-update" {
            "auto-mod-update".to_string()
        } else {
            "manual".to_string()
        },
    };
    let mut index = read_backup_index(paths, instance_id);
    index.insert(0, record.clone());
    // Keep at most 30 backups per instance index, pruning oldest auto backups cleanly.
    while index.len() > 30 {
        if let Some(old_pos) = index.iter().rposition(|b| b.reason == "auto-mod-update") {
            let old = index.remove(old_pos);
            if let Ok(f) = sanitize_filename(&old.filename) {
                let _ = std::fs::remove_file(backups_dir(paths, instance_id).join(f));
            }
        } else {
            break;
        }
    }
    save_backup_index(paths, instance_id, &index)?;
    Ok(record)
}

pub fn auto_backup_all_worlds(paths: &Paths, instance_id: &str, reason: &str) -> usize {
    let worlds = list_worlds(paths, instance_id);
    let mut count = 0usize;
    for world in worlds.into_iter().take(10) {
        if world.size_bytes <= 512 * 1024 * 1024
            && backup_world(paths, instance_id, &world.folder, reason).is_ok()
        {
            count += 1;
        }
    }
    count
}

pub fn list_world_backups(paths: &Paths, instance_id: &str) -> Vec<WorldBackup> {
    read_backup_index(paths, instance_id)
}

pub fn restore_world_backup(paths: &Paths, instance_id: &str, backup_id: &str) -> AppResult<WorldInfo> {
    let index = read_backup_index(paths, instance_id);
    let backup = index
        .iter()
        .find(|b| b.id == backup_id)
        .ok_or_else(|| AppError::msg("Копия мира не найдена"))?;
    let safe_zip = sanitize_filename(&backup.filename)?;
    let zip_path = backups_dir(paths, instance_id).join(safe_zip);
    if !zip_path.is_file() {
        return Err(AppError::msg("Файл архива копии отсутствует на диске"));
    }
    let safe_folder = sanitize_filename(&backup.world_folder)?;
    let saves = paths.instance_dir(instance_id).join("saves");
    std::fs::create_dir_all(&saves)?;
    let target_dir = paths.safe_relative(&saves, &safe_folder)?;
    let staging = saves.join(format!(".helios-restore-{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&staging)?;

    let extract_res = (|| -> AppResult<()> {
        let f = std::fs::File::open(&zip_path)?;
        let mut archive = ZipArchive::new(f)?;
        if archive.len() > MAX_WORLD_BACKUP_ENTRIES {
            return Err(AppError::msg("В архиве копии слишком много файлов"));
        }
        let mut total_written = 0u64;
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if entry.is_dir() || entry.is_symlink() {
                continue;
            }
            let rel = entry.name().replace('\\', "/");
            let dest = paths.safe_relative(&staging, &rel)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&dest)?;
            let mut limited = entry.take(128 * 1024 * 1024 + 1);
            let copied = std::io::copy(&mut limited, &mut out)?;
            if copied > 128 * 1024 * 1024 {
                return Err(AppError::msg("Файл внутри копии мира превышает лимит 128 МБ"));
            }
            total_written = total_written.saturating_add(copied);
            if total_written > MAX_WORLD_BACKUP_BYTES {
                return Err(AppError::msg("Копия мира превышает допустимый размер"));
            }
        }
        Ok(())
    })();

    if let Err(e) = extract_res {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    let swap_old = saves.join(format!(".helios-prev-{}", Uuid::new_v4().simple()));
    let had_old = target_dir.exists();
    if had_old {
        if let Err(e) = std::fs::rename(&target_dir, &swap_old) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(AppError::msg(format!("Не удалось заменить текущий мир (закройте игру): {e}")));
        }
    }
    if let Err(e) = std::fs::rename(&staging, &target_dir) {
        if had_old {
            let _ = std::fs::rename(&swap_old, &target_dir);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(AppError::msg(format!("Не удалось восстановить мир: {e}")));
    }
    if had_old {
        let _ = std::fs::remove_dir_all(&swap_old);
    }

    list_worlds(paths, instance_id)
        .into_iter()
        .find(|w| w.folder == safe_folder)
        .ok_or_else(|| AppError::msg("Мир восстановлен, но не найден в списке saves"))
}

pub fn delete_world_backup(paths: &Paths, instance_id: &str, backup_id: &str) -> AppResult<Vec<WorldBackup>> {
    let mut index = read_backup_index(paths, instance_id);
    let pos = index
        .iter()
        .position(|b| b.id == backup_id)
        .ok_or_else(|| AppError::msg("Копия мира не найдена"))?;
    let removed = index.remove(pos);
    if let Ok(f) = sanitize_filename(&removed.filename) {
        let target = backups_dir(paths, instance_id).join(f);
        if target.is_file() {
            let _ = std::fs::remove_file(&target);
        }
    }
    save_backup_index(paths, instance_id, &index)?;
    Ok(index)
}

// --------------------------- Screenshots ---------------------------

pub fn list_screenshots(paths: &Paths, instance_id: &str) -> Vec<ScreenshotInfo> {
    let dir = paths.instance_dir(instance_id).join("screenshots");
    if is_symlink_or_reparse(&dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items: Vec<(std::time::SystemTime, ScreenshotInfo)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if is_symlink_or_reparse(&path) || !path.is_file() {
            continue;
        }
        let filename = entry.file_name().to_string_lossy().to_string();
        if sanitize_filename(&filename).is_err() {
            continue;
        }
        let lower = filename.to_ascii_lowercase();
        if !(lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        let taken_at = DateTime::<Utc>::from(mtime).to_rfc3339();
        items.push((
            mtime,
            ScreenshotInfo {
                filename,
                size_bytes: meta.len(),
                taken_at,
            },
        ));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items.into_iter().take(120).map(|(_, i)| i).collect()
}

pub fn screenshot_path(paths: &Paths, instance_id: &str, filename: &str) -> AppResult<PathBuf> {
    let safe = sanitize_filename(filename)?;
    let lower = safe.to_ascii_lowercase();
    if !(lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
        return Err(AppError::msg("Неподдерживаемый формат изображения"));
    }
    let dir = paths.instance_dir(instance_id).join("screenshots");
    let target = paths.safe_relative(&dir, &safe)?;
    if !target.is_file() {
        return Err(AppError::msg("Скриншот не найден"));
    }
    Ok(target)
}

pub fn read_screenshot_data_url(paths: &Paths, instance_id: &str, filename: &str) -> AppResult<String> {
    let path = screenshot_path(paths, instance_id, filename)?;
    let meta = std::fs::metadata(&path)?;
    if meta.len() > MAX_SCREENSHOT_BYTES {
        return Err(AppError::msg("Файл скриншота превышает 16 МБ"));
    }
    let bytes = std::fs::read(&path)?;
    let mime = if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        "image/png"
    } else if bytes.len() >= 3 && &bytes[0..3] == b"\xff\xd8\xff" {
        "image/jpeg"
    } else {
        return Err(AppError::msg("Повреждённый файл изображения"));
    };
    Ok(format!("data:{mime};base64,{}", base64_encode(&bytes)))
}

pub fn delete_screenshot(paths: &Paths, instance_id: &str, filename: &str) -> AppResult<Vec<ScreenshotInfo>> {
    let path = screenshot_path(paths, instance_id, filename)?;
    std::fs::remove_file(&path)?;
    Ok(list_screenshots(paths, instance_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn parses_minimal_gzipped_level_dat() {
        let mut nbt = Vec::new();
        // Root TAG_Compound ""
        nbt.push(10);
        nbt.extend_from_slice(&0u16.to_be_bytes());
        // TAG_Compound "Data"
        nbt.push(10);
        nbt.extend_from_slice(&4u16.to_be_bytes());
        nbt.extend_from_slice(b"Data");
        // TAG_String "LevelName" = "Мой мир"
        let name_bytes = "Мой мир".as_bytes();
        nbt.push(8);
        nbt.extend_from_slice(&9u16.to_be_bytes());
        nbt.extend_from_slice(b"LevelName");
        nbt.extend_from_slice(&(name_bytes.len() as u16).to_be_bytes());
        nbt.extend_from_slice(name_bytes);
        // TAG_Int "GameType" = 1 (creative)
        nbt.push(3);
        nbt.extend_from_slice(&8u16.to_be_bytes());
        nbt.extend_from_slice(b"GameType");
        nbt.extend_from_slice(&1i32.to_be_bytes());
        // TAG_Long "RandomSeed" = -123456789
        nbt.push(4);
        nbt.extend_from_slice(&10u16.to_be_bytes());
        nbt.extend_from_slice(b"RandomSeed");
        nbt.extend_from_slice(&(-123456789i64).to_be_bytes());
        // TAG_End Data, TAG_End root
        nbt.push(0);
        nbt.push(0);

        let dir = std::env::temp_dir().join(format!("helios-nbt-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("level.dat");
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&nbt).unwrap();
        let gz = enc.finish().unwrap();
        std::fs::write(&file_path, gz).unwrap();

        let meta = parse_level_dat(&file_path).expect("level.dat should parse");
        assert_eq!(meta.name.as_deref(), Some("Мой мир"));
        assert_eq!(meta.game_mode, Some(1));
        assert_eq!(meta.seed, Some(-123456789));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
