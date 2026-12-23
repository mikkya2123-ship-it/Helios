use crate::core::error::{AppError, AppResult};
use crate::core::models::LAUNCHER_VERSION;
use futures_util::StreamExt;
use serde::de::DeserializeOwned;
use sha1::{Digest as _, Sha1};
use sha2::Sha512;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB hard cap when size unknown

struct TempFileGuard(Option<PathBuf>);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

#[cfg(windows)]
static FS_GATE: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

/// Windows refuses to rename a file while another handle (antivirus, indexer, or a parallel
/// download to the same destination) is open. All downloads pass through this gate before
/// touching their final path, which removes transient ERROR_SHARING_VIOLATION races.
async fn fs_gate() -> tokio::sync::MutexGuard<'static, ()> {
    #[cfg(windows)]
    {
        FS_GATE
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await
    }
    #[cfg(not(windows))]
    {
        static GATE: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
        GATE.get_or_init(|| tokio::sync::Mutex::new(())).lock().await
    }
}

pub fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        let redirect = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("слишком много перенаправлений");
            }
            let next_scheme = attempt.url().scheme();
            if next_scheme != "https" && next_scheme != "http" {
                return attempt.error("неподдерживаемая схема перенаправления");
            }
            if let Some(prev) = attempt.previous().last() {
                if prev.scheme() == "https" && next_scheme != "https" {
                    return attempt.error("запрещено понижение HTTPS до HTTP");
                }
            }
            attempt.follow()
        });
        reqwest::Client::builder()
            .user_agent(format!(
                "HeliosLauncher/{LAUNCHER_VERSION} (https://github.com/helios-launcher; desktop)"
            ))
            .redirect(redirect)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(900))
            .pool_max_idle_per_host(24)
            .build()
            .expect("не удалось создать HTTP-клиент")
    })
}

pub async fn read_response_bytes_limited(resp: reqwest::Response, limit: usize) -> AppResult<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len > limit as u64 {
            return Err(AppError::msg("Ответ сервера превышает допустимый размер"));
        }
    }
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| AppError::msg(format!("Ошибка чтения ответа: {e}")))?;
        if out.len().saturating_add(bytes.len()) > limit {
            return Err(AppError::msg("Ответ сервера превышает допустимый размер"));
        }
        out.extend_from_slice(&bytes);
    }
    Ok(out)
}

fn host_of(url: &str) -> &str {
    url.split("://").nth(1).and_then(|s| s.split('/').next()).unwrap_or(url)
}

pub async fn get_json<T: DeserializeOwned>(url: &str) -> AppResult<T> {
    let mut last_error = String::new();
    for attempt in 0..3u32 {
        let response = client()
            .get(url)
            .timeout(Duration::from_secs(45))
            .send()
            .await;
        match response {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    let bytes = match read_response_bytes_limited(resp, MAX_JSON_BYTES).await {
                        Ok(b) => b,
                        Err(err) => return Err(err),
                    };
                    return match serde_json::from_slice::<T>(&bytes) {
                        Ok(value) => Ok(value),
                        Err(err) => Err(AppError::msg(format!(
                            "Некорректный ответ от {}: {err}",
                            host_of(url)
                        ))),
                    };
                }
                last_error = format!("Сервер {} вернул HTTP {}", host_of(url), status.as_u16());
                if status.as_u16() == 404 || status.as_u16() == 401 || status.as_u16() == 403 {
                    break;
                }
            }
            Err(err) => {
                last_error = format!("Не удалось подключиться к {}: {err}", host_of(url));
            }
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(400 * (attempt as u64 + 1))).await;
        }
    }
    Err(AppError::msg(last_error))
}

pub async fn get_text(url: &str) -> AppResult<String> {
    let mut last_error = String::new();
    for attempt in 0..3u32 {
        match client().get(url).timeout(Duration::from_secs(45)).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    let bytes = read_response_bytes_limited(resp, MAX_TEXT_BYTES).await?;
                    return String::from_utf8(bytes)
                        .map_err(|e| AppError::msg(format!("Не удалось прочитать ответ {}: {e}", host_of(url))));
                }
                last_error = format!("Сервер {} вернул HTTP {}", host_of(url), status.as_u16());
                if status.as_u16() == 404 {
                    break;
                }
            }
            Err(err) => last_error = format!("Не удалось подключиться к {}: {err}", host_of(url)),
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(400 * (attempt as u64 + 1))).await;
        }
    }
    Err(AppError::msg(last_error))
}

pub fn extract_xml_values(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut result = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        if let Some(end) = after.find(&close) {
            result.push(after[..end].trim().to_string());
            rest = &after[end + close.len()..];
        } else {
            break;
        }
    }
    result
}

#[derive(Clone, Copy, Debug)]
pub enum HashKind {
    Sha1,
    Sha512,
}

enum StreamHasher {
    Sha1(Sha1),
    Sha512(Sha512),
}

impl StreamHasher {
    fn new(kind: HashKind) -> Self {
        match kind {
            HashKind::Sha1 => Self::Sha1(Sha1::new()),
            HashKind::Sha512 => Self::Sha512(Sha512::new()),
        }
    }
    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Sha1(h) => h.update(data),
            Self::Sha512(h) => h.update(data),
        }
    }
    fn finish(self) -> String {
        match self {
            Self::Sha1(h) => hex::encode(h.finalize()),
            Self::Sha512(h) => hex::encode(h.finalize()),
        }
    }
}

pub fn hash_file_sync(path: &Path, kind: HashKind) -> AppResult<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = StreamHasher::new(kind);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finish())
}

pub async fn hash_file(path: PathBuf, kind: HashKind) -> AppResult<String> {
    tokio::task::spawn_blocking(move || hash_file_sync(&path, kind))
        .await
        .map_err(|e| AppError::msg(format!("Не удалось проверить файл: {e}")))?
}

pub async fn file_is_valid(
    path: &Path,
    size: Option<u64>,
    hash: Option<(&str, HashKind)>,
) -> bool {
    let Ok(meta) = tokio::fs::metadata(path).await else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    if let Some(expected_size) = size {
        if meta.len() != expected_size {
            return false;
        }
    }
    if let Some((expected_hash, kind)) = hash {
        let trimmed = expected_hash.trim();
        if trimmed.is_empty() {
            return false;
        }
        match hash_file(path.to_path_buf(), kind).await {
            Ok(actual) => actual.eq_ignore_ascii_case(trimmed),
            Err(_) => false,
        }
    } else {
        size.is_some() || meta.len() > 0
    }
}

/// Downloads a file atomically with retries and optional hash/size verification.
/// Existing valid files are reused, making repeated launches cheap.
pub async fn download_verified(
    url: &str,
    dest: &Path,
    size: Option<u64>,
    hash: Option<(&str, HashKind)>,
) -> AppResult<()> {
    if file_is_valid(dest, size, hash).await {
        return Ok(());
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let part = dest.with_file_name(format!(
        "{}.{}.part",
        dest.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
        Uuid::new_v4().simple()
    ));
    let mut part_guard = TempFileGuard(Some(part.clone()));
    let max_bytes = size.unwrap_or(MAX_DOWNLOAD_BYTES);
    let mut last_error = String::new();

    for attempt in 0..3u32 {
        {
            let _gate = fs_gate().await;
            let _ = tokio::fs::remove_file(&part).await;
        }
        let response = match tokio::time::timeout(Duration::from_secs(30), client().get(url).send()).await {
            Ok(sent) => sent,
            Err(_) => {
                last_error = format!("Сервер {} не ответил вовремя", host_of(url));
                tokio::time::sleep(Duration::from_millis(500 * (attempt as u64 + 1))).await;
                continue;
            }
        };
        let resp = match response {
            Ok(r) => r,
            Err(e) => {
                last_error = format!("Не удалось скачать {}: {e}", host_of(url));
                tokio::time::sleep(Duration::from_millis(500 * (attempt as u64 + 1))).await;
                continue;
            }
        };
        let status = resp.status();
        if !status.is_success() {
            last_error = format!("Сервер {} вернул HTTP {} для файла", host_of(url), status.as_u16());
            if status.as_u16() == 404 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500 * (attempt as u64 + 1))).await;
            continue;
        }

        let mut hasher = hash.map(|(_, kind)| StreamHasher::new(kind));
        let mut file = match tokio::fs::File::create(&part).await {
            Ok(f) => f,
            Err(e) => return Err(AppError::Io(e)),
        };
        let mut stream = resp.bytes_stream();
        let mut written: u64 = 0;
        let mut stream_error: Option<String> = None;
        loop {
            let next = match tokio::time::timeout(Duration::from_secs(20), stream.next()).await {
                Ok(item) => item,
                Err(_) => {
                    stream_error = Some(format!("Загрузка с {} зависла — переподключаемся", host_of(url)));
                    break;
                }
            };
            let Some(chunk) = next else { break };
            match chunk {
                Ok(bytes) => {
                    written = written.saturating_add(bytes.len() as u64);
                    if written > max_bytes {
                        stream_error = Some(format!(
                            "Файл превышает допустимый размер ({max_bytes} байт)"
                        ));
                        break;
                    }
                    if let Some(h) = hasher.as_mut() {
                        h.update(&bytes);
                    }
                    if let Err(e) = file.write_all(&bytes).await {
                        stream_error = Some(format!("Ошибка записи файла: {e}"));
                        break;
                    }
                }
                Err(e) => {
                    stream_error = Some(format!("Обрыв загрузки: {e}"));
                    break;
                }
            }
        }
        let _ = file.flush().await;
        drop(file);

        if let Some(err) = stream_error {
            last_error = err;
            {
                let _gate = fs_gate().await;
                let _ = tokio::fs::remove_file(&part).await;
            }
            tokio::time::sleep(Duration::from_millis(500 * (attempt as u64 + 1))).await;
            continue;
        }
        if let Some(expected_size) = size {
            if written != expected_size {
                last_error = format!("Размер файла не совпал: ожидалось {expected_size} байт, получено {written}");
                {
                    let _gate = fs_gate().await;
                    let _ = tokio::fs::remove_file(&part).await;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
                continue;
            }
        }
        if let (Some((expected_hash, _)), Some(hasher)) = (hash, hasher) {
            let actual = hasher.finish();
            if !actual.eq_ignore_ascii_case(expected_hash.trim()) {
                last_error = format!("Контрольная сумма не совпала для {}", dest.display());
                {
                    let _gate = fs_gate().await;
                    let _ = tokio::fs::remove_file(&part).await;
                }
                continue;
            }
        }
        {
            let mut saved = false;
            let mut save_error = String::new();
            for try_index in 0..5u32 {
                {
                    let _gate = fs_gate().await;
                    if tokio::fs::rename(&part, dest).await.is_ok() {
                        part_guard.0 = None;
                        saved = true;
                        break;
                    }
                }
                save_error = format!("не удалось заменить файл (попытка {})", try_index + 1);
                tokio::time::sleep(Duration::from_millis(120 * (try_index as u64 + 1))).await;
            }
            if !saved {
                let _gate = fs_gate().await;
                let _ = tokio::fs::remove_file(&part).await;
                return Err(AppError::msg(format!(
                    "Не удалось сохранить {}: {save_error}",
                    dest.display()
                )));
            }
        }
        return Ok(());
    }

    {
        let _gate = fs_gate().await;
        let _ = tokio::fs::remove_file(&part).await;
    }
    Err(AppError::msg(if last_error.is_empty() {
        "Не удалось скачать файл".to_string()
    } else {
        last_error
    }))
}

/// Downloads simple bytes into memory (used for small API payloads).
pub async fn get_bytes(url: &str) -> AppResult<Vec<u8>> {
    let resp = client()
        .get(url)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось подключиться к {}: {e}", host_of(url))))?;
    if !resp.status().is_success() {
        return Err(AppError::msg(format!(
            "Сервер {} вернул HTTP {}",
            host_of(url),
            resp.status().as_u16()
        )));
    }
    read_response_bytes_limited(resp, MAX_TEXT_BYTES).await
}
