use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, download_verified, get_json, read_response_bytes_limited, HashKind};
use crate::core::java::{resolve_java, JavaRuntime};
use crate::core::paths::{atomic_write_bytes, safe_id, Paths};
use crate::core::progress::Progress;
use crate::core::versions::{fetch_base_version, infer_java_major, infer_runtime_component};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Duration;
use zip::write::SimpleFileOptions;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerProperties {
    pub motd: String,
    pub server_port: u16,
    pub max_players: u32,
    pub online_mode: bool,
    pub difficulty: String,
    pub gamemode: String,
    pub pvp: bool,
    pub white_list: bool,
    pub view_distance: u32,
    pub level_name: String,
}

impl Default for ServerProperties {
    fn default() -> Self {
        Self {
            motd: "Локальный сервер Helios".into(),
            server_port: 25565,
            max_players: 10,
            online_mode: true,
            difficulty: "normal".into(),
            gamemode: "survival".into(),
            pvp: true,
            white_list: false,
            view_distance: 10,
            level_name: "world".into(),
        }
    }
}

pub fn read_properties(paths: &Paths, server_id: &str) -> AppResult<ServerProperties> {
    let id = safe_id(server_id)?;
    let path = paths.local_server_dir(&id).join("server.properties");
    let mut props = ServerProperties::default();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Ok(props);
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "motd" => props.motd = val.to_string(),
            "server-port" => {
                if let Ok(p) = val.parse::<u16>() {
                    props.server_port = p;
                }
            }
            "max-players" => {
                if let Ok(n) = val.parse::<u32>() {
                    props.max_players = n;
                }
            }
            "online-mode" => props.online_mode = val.eq_ignore_ascii_case("true"),
            "difficulty" => props.difficulty = val.to_string(),
            "gamemode" => props.gamemode = val.to_string(),
            "pvp" => props.pvp = val.eq_ignore_ascii_case("true"),
            "white-list" => props.white_list = val.eq_ignore_ascii_case("true"),
            "view-distance" => {
                if let Ok(n) = val.parse::<u32>() {
                    props.view_distance = n;
                }
            }
            "level-name" => {
                if !val.is_empty() {
                    props.level_name = val.to_string();
                }
            }
            _ => {}
        }
    }
    Ok(props)
}

pub fn write_properties(paths: &Paths, server_id: &str, props: &ServerProperties) -> AppResult<()> {
    let id = safe_id(server_id)?;
    let dir = paths.local_server_dir(&id);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("server.properties");

    let mut kv: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(existing) = std::fs::read_to_string(&path) {
        for line in existing.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                kv.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    let clean_motd: String = props.motd.replace(['\n', '\r'], " ").chars().take(120).collect();
    let port = if props.server_port == 0 { 25565 } else { props.server_port };
    let diff = match props.difficulty.as_str() {
        "peaceful" | "easy" | "normal" | "hard" => props.difficulty.as_str(),
        _ => "normal",
    };
    let mode = match props.gamemode.as_str() {
        "survival" | "creative" | "adventure" | "spectator" => props.gamemode.as_str(),
        _ => "survival",
    };
    kv.insert("motd".into(), clean_motd);
    kv.insert("server-port".into(), port.to_string());
    kv.insert("max-players".into(), props.max_players.clamp(1, 500).to_string());
    kv.insert("online-mode".into(), props.online_mode.to_string());
    kv.insert("difficulty".into(), diff.into());
    kv.insert("gamemode".into(), mode.into());
    kv.insert("pvp".into(), props.pvp.to_string());
    kv.insert("white-list".into(), props.white_list.to_string());
    kv.insert("view-distance".into(), props.view_distance.clamp(2, 32).to_string());
    let lvl = safe_id(&props.level_name).unwrap_or_else(|_| "world".into());
    kv.insert("level-name".into(), lvl);

    let mut out = String::from("# Helios local Minecraft server properties\n");
    for (k, v) in kv {
        out.push_str(&format!("{k}={v}\n"));
    }
    atomic_write_bytes(&path, out.as_bytes())
}

pub fn write_eula(paths: &Paths, server_id: &str, accepted: bool) -> AppResult<()> {
    let id = safe_id(server_id)?;
    let dir = paths.local_server_dir(&id);
    std::fs::create_dir_all(&dir)?;
    let content = format!(
        "# Minecraft EULA (https://aka.ms/MinecraftEULA)\neula={}\n",
        if accepted { "true" } else { "false" }
    );
    atomic_write_bytes(&dir.join("eula.txt"), content.as_bytes())
}

pub fn is_eula_accepted(paths: &Paths, server_id: &str) -> bool {
    let Ok(id) = safe_id(server_id) else {
        return false;
    };
    let path = paths.local_server_dir(&id).join("eula.txt");
    std::fs::read_to_string(path)
        .map(|s| s.to_ascii_lowercase().contains("eula=true"))
        .unwrap_or(false)
}

pub async fn download_local_server_jar(
    paths: &Paths,
    server_id: &str,
    software: &str,
    mc_version: &str,
    loader_version: Option<&str>,
) -> AppResult<String> {
    let id = safe_id(server_id)?;
    let mc = safe_id(mc_version)?;
    let dir = paths.local_server_dir(&id);
    let sw_lower = software.trim().to_ascii_lowercase();
    tokio::fs::create_dir_all(&dir).await?;
    tokio::fs::create_dir_all(dir.join(if sw_lower == "paper" { "plugins" } else { "mods" })).await?;
    let dest = dir.join("server.jar");

    match sw_lower.as_str() {
        "vanilla" => {
            let meta = fetch_base_version(paths, &mc).await?;
            let dl = meta
                .downloads
                .and_then(|d| d.server)
                .filter(|s| !s.url.is_empty())
                .ok_or_else(|| AppError::msg(format!("У Mojang нет серверного jar для версии {mc}")))?;
            download_verified(
                &dl.url,
                &dest,
                if dl.size > 0 { Some(dl.size) } else { None },
                if dl.sha1.is_empty() { None } else { Some((dl.sha1.as_str(), HashKind::Sha1)) },
            )
            .await?;
            Ok(format!("Vanilla {mc}"))
        }
        "fabric" => {
            let loader = match loader_version.map(str::trim).filter(|s| !s.is_empty()) {
                Some(l) => safe_id(l)?,
                None => {
                    let loaders: Vec<Value> =
                        get_json(&format!("https://meta.fabricmc.net/v2/versions/loader/{mc}")).await?;
                    loaders
                        .iter()
                        .find(|x| x.get("loader").and_then(|l| l.get("stable")).and_then(|b| b.as_bool()) == Some(true))
                        .or_else(|| loaders.first())
                        .and_then(|x| x.get("loader"))
                        .and_then(|l| l.get("version"))
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| AppError::msg(format!("Для Fabric {mc} не найден загрузчик")))?
                        .to_string()
                }
            };
            let installers: Vec<Value> = get_json("https://meta.fabricmc.net/v2/versions/installer").await?;
            let inst_ver = installers
                .iter()
                .find(|x| x.get("stable").and_then(|b| b.as_bool()) == Some(true))
                .or_else(|| installers.first())
                .and_then(|x| x.get("version"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::msg("Не найден установщик Fabric Server"))?
                .to_string();
            let url = format!(
                "https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader}/{inst_ver}/server/jar"
            );
            download_verified(&url, &dest, None, None).await?;
            Ok(format!("Fabric {loader} · {mc}"))
        }
        "paper" => {
            let builds_url = format!("https://api.papermc.io/v2/projects/paper/versions/{mc}/builds");
            let resp = client()
                .get(&builds_url)
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .map_err(|e| AppError::msg(format!("Не удалось связаться с PaperMC: {e}")))?;
            if !resp.status().is_success() {
                return Err(AppError::msg(format!("PaperMC не поддерживает версию {mc} (HTTP {})", resp.status().as_u16())));
            }
            let bytes = read_response_bytes_limited(resp, 4 * 1024 * 1024).await?;
            let val: Value = serde_json::from_slice(&bytes)?;
            let last = val
                .get("builds")
                .and_then(|b| b.as_array())
                .and_then(|a| a.last())
                .ok_or_else(|| AppError::msg(format!("Нет сборок Paper для {mc}")))?;
            let build_num = last.get("build").and_then(|v| v.as_u64()).unwrap_or(0);
            let app = last
                .get("downloads")
                .and_then(|d| d.get("application"))
                .ok_or_else(|| AppError::msg("У сборки Paper нет server.jar"))?;
            let fname = app
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::msg("Отсутствует имя файла Paper"))?;
            let url = format!(
                "https://api.papermc.io/v2/projects/paper/versions/{mc}/builds/{build_num}/downloads/{fname}"
            );
            download_verified(&url, &dest, None, None).await?;
            Ok(format!("Paper #{build_num} · {mc}"))
        }
        other => Err(AppError::msg(format!(
            "Ядро «{other}» не поддерживается для встроенного локального сервера (доступны: vanilla, fabric, paper)"
        ))),
    }
}

pub async fn resolve_java_for_local_server(
    paths: &Paths,
    custom_java: Option<&str>,
    mc_version: &str,
    progress: &Progress,
) -> AppResult<JavaRuntime> {
    let required_major = infer_java_major(mc_version);
    let component = infer_runtime_component(mc_version);
    resolve_java(paths, custom_java, &component, required_major, progress).await
}

pub async fn backup_local_server_world(paths: &Paths, server_id: &str) -> AppResult<String> {
    let id = safe_id(server_id)?;
    let props = read_properties(paths, &id)?;
    let world_dir = paths.local_server_dir(&id).join(&props.level_name);
    if !world_dir.is_dir() {
        return Err(AppError::msg("Папка мира ещё не создана — сначала запустите сервер хотя бы один раз"));
    }
    let backup_dir = paths.local_server_dir(&id).join("backups");
    std::fs::create_dir_all(&backup_dir)?;
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let out_name = format!("{}-{stamp}.zip", props.level_name);
    let out_path = backup_dir.join(&out_name);

    tokio::task::spawn_blocking(move || -> AppResult<()> {
        let tmp = out_path.with_extension("zip.tmp");
        let res = (|| -> AppResult<()> {
            let f = std::fs::File::create(&tmp)?;
            let mut zip = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            let mut stack = vec![(world_dir.clone(), String::new())];
            while let Some((dir, prefix)) = stack.pop() {
                for entry in std::fs::read_dir(&dir)?.flatten() {
                    let p = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name == "session.lock" {
                        continue;
                    }
                    let rel = if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    };
                    if p.is_dir() {
                        stack.push((p, rel));
                    } else if p.is_file() {
                        zip.start_file(&rel, opts)
                            .map_err(|e| AppError::msg(format!("Ошибка упаковки {rel}: {e}")))?;
                        let mut src = std::fs::File::open(&p)?;
                        std::io::copy(&mut src, &mut zip)?;
                    }
                }
            }
            zip.finish()
                .map_err(|e| AppError::msg(format!("Ошибка завершения архива: {e}")))?;
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, &out_path)?;
        Ok(())
    })
    .await
    .map_err(|e| AppError::msg(format!("Ошибка бэкапа: {e}")))??;
    Ok(out_name)
}

pub fn local_server_mods_dir(paths: &Paths, server_id: &str) -> AppResult<std::path::PathBuf> {
    let id = safe_id(server_id)?;
    let p = paths.local_server_dir(&id).join("mods");
    std::fs::create_dir_all(&p)?;
    Ok(p)
}

pub fn local_server_jar_exists(paths: &Paths, server_id: &str) -> bool {
    let Ok(id) = safe_id(server_id) else {
        return false;
    };
    paths.local_server_dir(&id).join("server.jar").is_file()
}

pub fn local_server_logs_tail(paths: &Paths, server_id: &str, max_lines: usize) -> Vec<String> {
    let Ok(id) = safe_id(server_id) else {
        return Vec::new();
    };
    let path = paths.local_server_dir(&id).join("logs").join("latest.log");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<String> = raw.lines().map(|l| l.to_string()).collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn roundtrips_server_properties_preserving_custom_keys() {
        let base = std::env::temp_dir().join(format!("helios-lserv-{}", Uuid::new_v4()));
        let paths = Paths::new(base.clone());
        let id = "srv-local-test";
        let dir = paths.local_server_dir(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("server.properties"), "custom-flag=hello\nserver-port=25570\n").unwrap();

        let mut props = read_properties(&paths, id).unwrap();
        assert_eq!(props.server_port, 25570);
        props.motd = "Друзья SMP".into();
        props.online_mode = false;
        props.max_players = 12;
        write_properties(&paths, id, &props).unwrap();

        let raw = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        assert!(raw.contains("custom-flag=hello"));
        assert!(raw.contains("online-mode=false"));
        assert!(raw.contains("max-players=12"));
        let re = read_properties(&paths, id).unwrap();
        assert_eq!(re.motd, "Друзья SMP");
        assert!(!re.online_mode);
        let _ = std::fs::remove_dir_all(&base);
    }
}
