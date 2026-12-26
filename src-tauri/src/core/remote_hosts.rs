use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, read_response_bytes_limited};
use crate::core::models::FavoriteServer;
use crate::core::paths::sanitize_filename;
use crate::core::secrets::get_server_token;
use crate::core::paths::Paths;
use reqwest::multipart;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const EXAROTON_API: &str = "https://api.exaroton.com/v1";

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemoteServerStatus {
    pub state: String,
    pub online: bool,
    pub players_online: u64,
    pub players_max: u64,
    pub player_names: Vec<String>,
    pub software: String,
    pub version: String,
    pub motd: String,
    pub address: String,
    pub cpu_percent: Option<f64>,
    pub memory_mb: Option<u64>,
    pub memory_limit_mb: Option<u64>,
    pub disk_mb: Option<u64>,
    pub uptime_secs: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExarotonServerSummary {
    pub id: String,
    pub name: String,
    pub address: String,
    pub status: u64,
    pub software: String,
    pub version: String,
    pub motd: String,
}

pub fn validate_panel_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::msg("Введите корректный HTTPS-адрес панели (например, https://panel.example.com)"))?;
    if parsed.scheme() != "https" {
        return Err(AppError::msg("Адрес панели Pterodactyl должен начинаться с https://"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::msg("URL панели не должен содержать логин или пароль"));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::msg("В URL панели отсутствует домен"))?
        .to_ascii_lowercase();
    if host == "169.254.169.254" || host == "metadata.google.internal" {
        return Err(AppError::msg("Этот адрес панели запрещён"));
    }
    Ok(trimmed.to_string())
}

pub fn validate_remote_dir(raw: Option<&str>) -> AppResult<String> {
    let d = raw.unwrap_or("mods").trim().trim_matches('/');
    if d.is_empty() {
        return Ok("mods".into());
    }
    if d.len() > 128
        || d.contains("..")
        || d.contains('\\')
        || d.chars().any(|c| c.is_control() || matches!(c, '"' | '\'' | ';' | '`' | '$'))
    {
        return Err(AppError::msg("Некорректный путь папки модов на сервере"));
    }
    Ok(d.to_string())
}

pub fn validate_remote_id(raw: Option<&str>) -> AppResult<String> {
    let id = raw.unwrap_or("").trim();
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(AppError::msg("Укажите корректный ID сервера"));
    }
    Ok(id.to_string())
}

pub fn validate_power_signal(signal: &str) -> AppResult<&'static str> {
    match signal.trim().to_ascii_lowercase().as_str() {
        "start" => Ok("start"),
        "stop" => Ok("stop"),
        "restart" => Ok("restart"),
        "kill" => Ok("kill"),
        _ => Err(AppError::msg("Неизвестное действие питания сервера")),
    }
}

fn validate_command(cmd: &str) -> AppResult<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(|c| c == '\n' || c == '\r' || c == '\0') {
        return Err(AppError::msg("Введите команду длиной до 512 символов"));
    }
    Ok(trimmed.to_string())
}

fn exaroton_status_name(code: u64) -> (&'static str, bool) {
    match code {
        0 => ("offline", false),
        1 => ("online", true),
        2 => ("starting", false),
        3 => ("stopping", false),
        4 => ("restarting", false),
        5 => ("saving", true),
        6 => ("loading", false),
        7 => ("crashed", false),
        8 => ("pending", false),
        9 => ("transferring", false),
        10 => ("preparing", false),
        _ => ("unknown", false),
    }
}

fn parse_exaroton_error(status: u16, body: &[u8]) -> AppError {
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        if let Some(err) = v.get("error").and_then(|e| e.as_str()).filter(|s| !s.is_empty()) {
            return AppError::msg(format!("exaroton ({status}): {err}"));
        }
    }
    match status {
        401 => AppError::msg("exaroton: неверный API-токен (проверьте ключ в настройках сервера)"),
        403 => AppError::msg("exaroton: недостаточно прав у этого API-токена"),
        404 => AppError::msg("exaroton: сервер или файл не найден"),
        _ => AppError::msg(format!("exaroton вернул HTTP {status}")),
    }
}

pub async fn exaroton_list_servers(token: &str) -> AppResult<Vec<ExarotonServerSummary>> {
    let t = token.trim();
    if t.is_empty() {
        return Err(AppError::msg("Введите API-токен exaroton"));
    }
    let resp = client()
        .get(format!("{EXAROTON_API}/servers"))
        .bearer_auth(t)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось связаться с exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 4 * 1024 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    let val: Value = serde_json::from_slice(&bytes)?;
    let arr = val
        .get("data")
        .and_then(|d| d.as_array())
        .ok_or_else(|| AppError::msg("exaroton вернул неожиданный список серверов"))?;
    let out = arr
        .iter()
        .filter_map(|s| {
            Some(ExarotonServerSummary {
                id: s.get("id")?.as_str()?.to_string(),
                name: s.get("name").and_then(|v| v.as_str()).unwrap_or("Сервер").to_string(),
                address: s.get("address").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                status: s.get("status").and_then(|v| v.as_u64()).unwrap_or(0),
                software: s
                    .get("software")
                    .and_then(|x| x.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                version: s
                    .get("software")
                    .and_then(|x| x.get("version"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                motd: s.get("motd").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            })
        })
        .collect();
    Ok(out)
}

async fn exaroton_get_status(token: &str, id: &str) -> AppResult<RemoteServerStatus> {
    let resp = client()
        .get(format!("{EXAROTON_API}/servers/{id}"))
        .bearer_auth(token)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Ошибка подключения к exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 2 * 1024 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    let val: Value = serde_json::from_slice(&bytes)?;
    let d = val
        .get("data")
        .ok_or_else(|| AppError::msg("exaroton вернул пустой ответ"))?;
    let code = d.get("status").and_then(|v| v.as_u64()).unwrap_or(0);
    let (state, online) = exaroton_status_name(code);
    let player_names: Vec<String> = d
        .get("players")
        .and_then(|p| p.get("list"))
        .and_then(|l| l.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    Ok(RemoteServerStatus {
        state: state.into(),
        online,
        players_online: d.get("players").and_then(|p| p.get("count")).and_then(|v| v.as_u64()).unwrap_or(0),
        players_max: d.get("players").and_then(|p| p.get("max")).and_then(|v| v.as_u64()).unwrap_or(0),
        player_names,
        software: d.get("software").and_then(|x| x.get("name")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
        version: d.get("software").and_then(|x| x.get("version")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
        motd: d.get("motd").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        address: d.get("address").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        ..Default::default()
    })
}

async fn exaroton_power(token: &str, id: &str, signal: &str) -> AppResult<()> {
    let action = match signal {
        "start" => "start",
        "stop" | "kill" => "stop",
        "restart" => "restart",
        _ => return Err(AppError::msg("Неподдерживаемое действие для exaroton")),
    };
    let resp = client()
        .post(format!("{EXAROTON_API}/servers/{id}/{action}"))
        .bearer_auth(token)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось отправить сигнал exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    Ok(())
}

async fn exaroton_command(token: &str, id: &str, command: &str) -> AppResult<String> {
    let resp = client()
        .post(format!("{EXAROTON_API}/servers/{id}/command"))
        .bearer_auth(token)
        .json(&serde_json::json!({ "command": command }))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось отправить команду exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    Ok("Команда отправлена".into())
}

async fn exaroton_read_log(token: &str, id: &str) -> AppResult<String> {
    let resp = client()
        .get(format!("{EXAROTON_API}/servers/{id}/logs"))
        .bearer_auth(token)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось получить логи exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 8 * 1024 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    let val: Value = serde_json::from_slice(&bytes)?;
    Ok(val
        .get("data")
        .and_then(|d| d.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string())
}

async fn exaroton_list_mods(token: &str, id: &str, remote_dir: &str) -> AppResult<Vec<String>> {
    let resp = client()
        .get(format!("{EXAROTON_API}/servers/{id}/files/info/{remote_dir}"))
        .bearer_auth(token)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось прочитать папку {remote_dir} на exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 4 * 1024 * 1024).await?;
    if status == 404 {
        return Ok(Vec::new());
    }
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    let val: Value = serde_json::from_slice(&bytes)?;
    let children = val
        .get("data")
        .and_then(|d| d.get("children"))
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(children
        .into_iter()
        .filter(|e| !e.get("isDirectory").and_then(|v| v.as_bool()).unwrap_or(false))
        .filter_map(|e| e.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .filter(|n| n.to_ascii_lowercase().ends_with(".jar"))
        .collect())
}

async fn exaroton_upload_mod(token: &str, id: &str, remote_dir: &str, local_path: &Path) -> AppResult<()> {
    let raw_name = local_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::msg("Некорректное имя файла"))?;
    let fname = sanitize_filename(raw_name)?;
    let data = tokio::fs::read(local_path).await?;
    if data.len() > 200 * 1024 * 1024 {
        return Err(AppError::msg("Файл мода превышает лимит 200 МБ"));
    }
    let resp = client()
        .put(format!("{EXAROTON_API}/servers/{id}/files/data/{remote_dir}/{fname}"))
        .bearer_auth(token)
        .header("Content-Type", "application/octet-stream")
        .body(data)
        .timeout(Duration::from_secs(180))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось загрузить «{fname}» на exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    Ok(())
}

async fn exaroton_delete_mod(token: &str, id: &str, remote_dir: &str, filename: &str) -> AppResult<()> {
    let fname = sanitize_filename(filename)?;
    let resp = client()
        .delete(format!("{EXAROTON_API}/servers/{id}/files/data/{remote_dir}/{fname}"))
        .bearer_auth(token)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось удалить «{fname}» на exaroton: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(parse_exaroton_error(status, &bytes));
    }
    Ok(())
}

// --------------------------- Pterodactyl Client API ---------------------------

fn ptero_err(status: u16, body: &[u8]) -> AppError {
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        if let Some(detail) = v
            .get("errors")
            .and_then(|e| e.as_array())
            .and_then(|a| a.first())
            .and_then(|x| x.get("detail"))
            .and_then(|d| d.as_str())
        {
            return AppError::msg(format!("Pterodactyl ({status}): {detail}"));
        }
    }
    match status {
        401 => AppError::msg("Pterodactyl: неверный Client API ключ"),
        403 => AppError::msg("Pterodactyl: нет доступа к этому серверу"),
        404 => AppError::msg("Pterodactyl: сервер или папка не найдены"),
        _ => AppError::msg(format!("Pterodactyl вернул HTTP {status}")),
    }
}

async fn ptero_get_status(panel_url: &str, token: &str, id: &str) -> AppResult<RemoteServerStatus> {
    let base = validate_panel_url(panel_url)?;
    let resp = client()
        .get(format!("{base}/api/client/servers/{id}/resources"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось подключиться к Pterodactyl: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 2 * 1024 * 1024).await?;
    if status >= 400 {
        return Err(ptero_err(status, &bytes));
    }
    let val: Value = serde_json::from_slice(&bytes)?;
    let attrs = val.get("attributes").unwrap_or(&val);
    let state = attrs
        .get("current_state")
        .and_then(|v| v.as_str())
        .unwrap_or("offline")
        .to_string();
    let res = attrs.get("resources").unwrap_or(&Value::Null);
    let mem_bytes = res.get("memory_bytes").and_then(|v| v.as_u64()).unwrap_or(0);
    let disk_bytes = res.get("disk_bytes").and_then(|v| v.as_u64()).unwrap_or(0);
    let cpu = res.get("cpu_absolute").and_then(|v| v.as_f64());
    let uptime_ms = res.get("uptime").and_then(|v| v.as_u64());

    let mut mem_limit_mb = None;
    if let Ok(info_resp) = client()
        .get(format!("{base}/api/client/servers/{id}"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        if info_resp.status().is_success() {
            if let Ok(ib) = read_response_bytes_limited(info_resp, 1024 * 1024).await {
                if let Ok(iv) = serde_json::from_slice::<Value>(&ib) {
                    mem_limit_mb = iv
                        .get("attributes")
                        .and_then(|a| a.get("limits"))
                        .and_then(|l| l.get("memory"))
                        .and_then(|v| v.as_u64());
                }
            }
        }
    }

    Ok(RemoteServerStatus {
        online: state == "running",
        state,
        cpu_percent: cpu,
        memory_mb: Some(mem_bytes / (1024 * 1024)),
        memory_limit_mb: mem_limit_mb,
        disk_mb: Some(disk_bytes / (1024 * 1024)),
        uptime_secs: uptime_ms.map(|ms| ms / 1000),
        ..Default::default()
    })
}

async fn ptero_power(panel_url: &str, token: &str, id: &str, signal: &str) -> AppResult<()> {
    let base = validate_panel_url(panel_url)?;
    let resp = client()
        .post(format!("{base}/api/client/servers/{id}/power"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "signal": signal }))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Ошибка сигнала Pterodactyl: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(ptero_err(status, &bytes));
    }
    Ok(())
}

async fn ptero_command(panel_url: &str, token: &str, id: &str, command: &str) -> AppResult<String> {
    let base = validate_panel_url(panel_url)?;
    let resp = client()
        .post(format!("{base}/api/client/servers/{id}/command"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "command": command }))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Ошибка отправки команды Pterodactyl: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(ptero_err(status, &bytes));
    }
    Ok("Команда отправлена".into())
}

async fn ptero_read_log(panel_url: &str, token: &str, id: &str) -> AppResult<String> {
    let base = validate_panel_url(panel_url)?;
    let resp = client()
        .get(format!("{base}/api/client/servers/{id}/files/contents"))
        .query(&[("file", "/logs/latest.log")])
        .bearer_auth(token)
        .header("Accept", "text/plain")
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось прочитать latest.log: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 8 * 1024 * 1024).await?;
    if status >= 400 {
        return Err(ptero_err(status, &bytes));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

async fn ptero_list_mods(panel_url: &str, token: &str, id: &str, remote_dir: &str) -> AppResult<Vec<String>> {
    let base = validate_panel_url(panel_url)?;
    let dir_arg = format!("/{remote_dir}");
    let resp = client()
        .get(format!("{base}/api/client/servers/{id}/files/list"))
        .query(&[("directory", dir_arg.as_str())])
        .bearer_auth(token)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось прочитать {dir_arg} на Pterodactyl: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 4 * 1024 * 1024).await?;
    if status == 404 {
        return Ok(Vec::new());
    }
    if status >= 400 {
        return Err(ptero_err(status, &bytes));
    }
    let val: Value = serde_json::from_slice(&bytes)?;
    let arr = val.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    Ok(arr
        .into_iter()
        .filter_map(|e| e.get("attributes").cloned())
        .filter(|a| a.get("is_file").and_then(|v| v.as_bool()).unwrap_or(false))
        .filter_map(|a| a.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .filter(|n| n.to_ascii_lowercase().ends_with(".jar"))
        .collect())
}

async fn ptero_upload_mod(panel_url: &str, token: &str, id: &str, remote_dir: &str, local_path: &Path) -> AppResult<()> {
    let base = validate_panel_url(panel_url)?;
    let raw_name = local_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::msg("Некорректное имя файла"))?;
    let fname = sanitize_filename(raw_name)?;
    let data = tokio::fs::read(local_path).await?;
    if data.len() > 200 * 1024 * 1024 {
        return Err(AppError::msg("Файл мода превышает 200 МБ"));
    }

    let uresp = client()
        .get(format!("{base}/api/client/servers/{id}/files/upload"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось получить ссылку загрузки Pterodactyl: {e}")))?;
    let ustatus = uresp.status().as_u16();
    let ubytes = read_response_bytes_limited(uresp, 512 * 1024).await?;
    if ustatus >= 400 {
        return Err(ptero_err(ustatus, &ubytes));
    }
    let uval: Value = serde_json::from_slice(&ubytes)?;
    let mut upload_url = uval
        .get("attributes")
        .and_then(|a| a.get("url"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| AppError::msg("Pterodactyl не вернул ссылку загрузки"))?
        .to_string();
    let mut parsed = reqwest::Url::parse(&upload_url)
        .map_err(|_| AppError::msg("Некорректный URL загрузки Pterodactyl"))?;
    if parsed.scheme() != "https" {
        return Err(AppError::msg("Небезопасная ссылка загрузки Wings (нужен HTTPS)"));
    }
    parsed.query_pairs_mut().append_pair("directory", &format!("/{remote_dir}"));
    upload_url = parsed.to_string();

    let part = multipart::Part::bytes(data)
        .file_name(fname.clone())
        .mime_str("application/java-archive")
        .map_err(|e| AppError::msg(e.to_string()))?;
    let form = multipart::Form::new().part("files", part);
    let post_resp = client()
        .post(&upload_url)
        .multipart(form)
        .timeout(Duration::from_secs(180))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Ошибка загрузки «{fname}» на Wings: {e}")))?;
    let ps = post_resp.status().as_u16();
    if ps >= 400 {
        return Err(AppError::msg(format!("Wings вернул HTTP {ps} при загрузке «{fname}»")));
    }
    Ok(())
}

async fn ptero_delete_mod(panel_url: &str, token: &str, id: &str, remote_dir: &str, filename: &str) -> AppResult<()> {
    let base = validate_panel_url(panel_url)?;
    let fname = sanitize_filename(filename)?;
    let resp = client()
        .post(format!("{base}/api/client/servers/{id}/files/delete"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "root": format!("/{remote_dir}"),
            "files": [fname],
        }))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Ошибка удаления «{fname}» на Pterodactyl: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 512 * 1024).await?;
    if status >= 400 {
        return Err(ptero_err(status, &bytes));
    }
    Ok(())
}

// --------------------------- SFTP (OpenSSH key auth) ---------------------------

fn sftp_exe() -> &'static str {
    #[cfg(windows)]
    {
        "C:\\Windows\\System32\\OpenSSH\\sftp.exe"
    }
    #[cfg(not(windows))]
    {
        "sftp"
    }
}

fn validate_sftp_target(server: &FavoriteServer) -> AppResult<(String, u16, String, String, String)> {
    let host = server
        .sftp_host
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if host.is_empty()
        || host.starts_with('-')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
    {
        return Err(AppError::msg("Укажите корректный SFTP-хост"));
    }
    let port = server.sftp_port.unwrap_or(22);
    if port == 0 {
        return Err(AppError::msg("Некорректный SFTP-порт"));
    }
    let user = server
        .sftp_user
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if user.is_empty()
        || user.starts_with('-')
        || !user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(AppError::msg("Укажите корректного SFTP-пользователя"));
    }
    let key = server
        .sftp_key_path
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if key.is_empty()
        || key.chars().any(|c| c.is_control() || c == '"')
        || !Path::new(&key).is_file()
    {
        return Err(AppError::msg("Укажите существующий файл SSH-ключа (.pem / id_ed25519) для SFTP"));
    }
    let dir = validate_remote_dir(server.remote_dir.as_deref())?;
    Ok((host, port, user, key, dir))
}

async fn run_sftp_batch(server: &FavoriteServer, batch_cmd: &str) -> AppResult<String> {
    let (host, port, user, key, _) = validate_sftp_target(server)?;
    let exe = sftp_exe();
    if !Path::new(exe).exists() && cfg!(windows) {
        return Err(AppError::msg("Не найден системный OpenSSH sftp.exe в Windows"));
    }
    let tmp_batch = std::env::temp_dir().join(format!("helios-sftp-{}.txt", uuid::Uuid::new_v4()));
    tokio::fs::write(&tmp_batch, batch_cmd.as_bytes()).await?;

    let mut cmd = tokio::process::Command::new(exe);
    cmd.args([
        "-b",
        &tmp_batch.to_string_lossy(),
        "-P",
        &port.to_string(),
        "-i",
        &key,
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "ConnectTimeout=12",
        &format!("{user}@{host}"),
    ]);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let output = cmd
        .output()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось запустить sftp.exe: {e}")))?;
    let _ = tokio::fs::remove_file(&tmp_batch).await;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::msg(format!(
            "SFTP ошибка: {}",
            stderr.lines().last().unwrap_or("подключение отклонено").trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

// --------------------------- Unified Dispatch ---------------------------

fn require_token(paths: &Paths, server_id: &str, provider: &str) -> AppResult<String> {
    get_server_token(paths, server_id)
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| AppError::msg(format!("Добавьте API-токен {provider} в настройках этого сервера")))
}

pub async fn remote_status(paths: &Paths, server: &FavoriteServer) -> AppResult<RemoteServerStatus> {
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_get_status(&token, &id).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_get_status(panel, &token, &id).await
        }
        _ => Err(AppError::msg("Живой статус API доступен для exaroton и Pterodactyl")),
    }
}

pub async fn remote_power(paths: &Paths, server: &FavoriteServer, signal: &str) -> AppResult<()> {
    let sig = validate_power_signal(signal)?;
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_power(&token, &id, sig).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_power(panel, &token, &id, sig).await
        }
        _ => Err(AppError::msg("Управление питанием доступно для exaroton, Pterodactyl и локальных серверов")),
    }
}

pub async fn remote_command(paths: &Paths, server: &FavoriteServer, command: &str) -> AppResult<String> {
    let cmd = validate_command(command)?;
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_command(&token, &id, &cmd).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_command(panel, &token, &id, &cmd).await
        }
        _ => Err(AppError::msg("Отправка команд доступна для exaroton, Pterodactyl и локальных серверов")),
    }
}

pub async fn remote_read_log(paths: &Paths, server: &FavoriteServer) -> AppResult<String> {
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_read_log(&token, &id).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_read_log(panel, &token, &id).await
        }
        _ => Err(AppError::msg("Чтение лога API доступно для exaroton и Pterodactyl")),
    }
}

pub async fn remote_list_mods(paths: &Paths, server: &FavoriteServer) -> AppResult<Vec<String>> {
    let dir = validate_remote_dir(server.remote_dir.as_deref())?;
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_list_mods(&token, &id, &dir).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_list_mods(panel, &token, &id, &dir).await
        }
        "sftp" => {
            let (_, _, _, _, rdir) = validate_sftp_target(server)?;
            let out = run_sftp_batch(server, &format!("ls -1 \"{rdir}\"\n")).await?;
            Ok(out
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty() && !l.starts_with("sftp>"))
                .filter_map(|l| l.rsplit('/').next())
                .filter(|n| n.to_ascii_lowercase().ends_with(".jar"))
                .map(|s| s.to_string())
                .collect())
        }
        "folder" => {
            let p = server
                .local_mods_dir
                .as_deref()
                .map(Path::new)
                .filter(|p| p.is_dir())
                .ok_or_else(|| AppError::msg("Папка модов сервера не найдена на диске"))?;
            let mut out = Vec::new();
            for e in std::fs::read_dir(p)?.flatten() {
                if e.path().is_file() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.to_ascii_lowercase().ends_with(".jar") {
                        out.push(n);
                    }
                }
            }
            Ok(out)
        }
        "local" => {
            let p = paths.local_server_dir(&server.id).join(&dir);
            let mut out = Vec::new();
            if let Ok(entries) = std::fs::read_dir(p) {
                for e in entries.flatten() {
                    if e.path().is_file() {
                        let n = e.file_name().to_string_lossy().to_string();
                        if n.to_ascii_lowercase().ends_with(".jar") {
                            out.push(n);
                        }
                    }
                }
            }
            Ok(out)
        }
        _ => Err(AppError::msg(
            "Этот сервер работает в режиме компаньона — импортируйте .mrpack или JSON-манифест",
        )),
    }
}

pub async fn remote_upload_mod(paths: &Paths, server: &FavoriteServer, local_path: &Path) -> AppResult<()> {
    let dir = validate_remote_dir(server.remote_dir.as_deref())?;
    let raw_name = local_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::msg("Некорректное имя файла"))?;
    let fname = sanitize_filename(raw_name)?;
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_upload_mod(&token, &id, &dir, local_path).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_upload_mod(panel, &token, &id, &dir, local_path).await
        }
        "sftp" => {
            let (_, _, _, _, rdir) = validate_sftp_target(server)?;
            let raw_lp = local_path.to_string_lossy();
            if raw_lp.chars().any(|c| c.is_control() || c == '"') {
                return Err(AppError::msg("Небезопасный путь локального файла мода для SFTP"));
            }
            let lp = raw_lp.replace('\\', "/");
            run_sftp_batch(server, &format!("put \"{lp}\" \"{rdir}/{fname}\"\n")).await?;
            Ok(())
        }
        "folder" => {
            let dest_dir = server
                .local_mods_dir
                .as_deref()
                .map(Path::new)
                .filter(|p| p.is_dir())
                .ok_or_else(|| AppError::msg("Папка модов сервера не найдена на диске"))?;
            tokio::fs::copy(local_path, dest_dir.join(&fname)).await?;
            Ok(())
        }
        "local" => {
            let dest_dir = paths.local_server_dir(&server.id).join(&dir);
            tokio::fs::create_dir_all(&dest_dir).await?;
            tokio::fs::copy(local_path, dest_dir.join(&fname)).await?;
            Ok(())
        }
        _ => Err(AppError::msg("Автоматическая загрузка на этот тип сервера не поддерживается")),
    }
}

pub async fn remote_delete_mod(paths: &Paths, server: &FavoriteServer, filename: &str) -> AppResult<()> {
    let dir = validate_remote_dir(server.remote_dir.as_deref())?;
    let fname = sanitize_filename(filename)?;
    match server.kind.as_str() {
        "exaroton" => {
            let token = require_token(paths, &server.id, "exaroton")?;
            let id = validate_remote_id(server.remote_id.as_deref())?;
            exaroton_delete_mod(&token, &id, &dir, &fname).await
        }
        "pterodactyl" => {
            let token = require_token(paths, &server.id, "Pterodactyl")?;
            let panel = server.panel_url.as_deref().unwrap_or("");
            let id = validate_remote_id(server.remote_id.as_deref())?;
            ptero_delete_mod(panel, &token, &id, &dir, &fname).await
        }
        "sftp" => {
            let (_, _, _, _, rdir) = validate_sftp_target(server)?;
            run_sftp_batch(server, &format!("rm \"{rdir}/{fname}\"\n")).await?;
            Ok(())
        }
        "folder" => {
            let dest_dir = server
                .local_mods_dir
                .as_deref()
                .map(Path::new)
                .filter(|p| p.is_dir())
                .ok_or_else(|| AppError::msg("Папка модов сервера не найдена"))?;
            let src = dest_dir.join(&fname);
            if src.is_file() {
                let dis = dest_dir.join(".helios_disabled");
                std::fs::create_dir_all(&dis)?;
                let _ = std::fs::rename(&src, dis.join(&fname));
            }
            Ok(())
        }
        "local" => {
            let dest_dir = paths.local_server_dir(&server.id).join(&dir);
            let src = dest_dir.join(&fname);
            if src.is_file() {
                let dis = paths.local_server_dir(&server.id).join(".helios_disabled");
                std::fs::create_dir_all(&dis)?;
                let _ = std::fs::rename(&src, dis.join(&fname));
            }
            Ok(())
        }
        _ => Err(AppError::msg("Удаление с этого типа сервера не поддерживается")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_pterodactyl_urls_and_remote_dirs() {
        assert_eq!(
            validate_panel_url("https://panel.example.com/").unwrap(),
            "https://panel.example.com"
        );
        assert!(validate_panel_url("http://panel.example.com").is_err());
        assert!(validate_panel_url("https://user:pass@panel.example.com").is_err());
        assert!(validate_panel_url("https://169.254.169.254").is_err());

        assert_eq!(validate_remote_dir(Some("/mods/")).unwrap(), "mods");
        assert_eq!(validate_remote_dir(None).unwrap(), "mods");
        assert!(validate_remote_dir(Some("../etc")).is_err());
        assert!(validate_remote_dir(Some("mods;rm")).is_err());

        assert_eq!(validate_power_signal("START").unwrap(), "start");
        assert!(validate_power_signal("exec").is_err());

        let bad_srv = FavoriteServer {
            id: "s1".into(),
            name: "Bad SFTP".into(),
            address: "example.com".into(),
            instance_id: None,
            kind: "sftp".into(),
            sftp_host: Some("-bad".into()),
            sftp_port: Some(22),
            sftp_user: Some("user".into()),
            sftp_key_path: Some("C:\\nonexistent.pem".into()),
            ..Default::default()
        };
        assert!(validate_sftp_target(&bad_srv).is_err());
    }
}
