use crate::core::error::{AppError, AppResult};
use serde::Serialize;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const MAX_PACKET_BYTES: usize = 256 * 1024;
const DEFAULT_PORT: u16 = 25565;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerPingResult {
    pub address: String,
    pub online: bool,
    pub latency_ms: Option<u64>,
    pub players_online: u64,
    pub players_max: u64,
    pub version_name: String,
    pub motd: String,
    pub favicon: Option<String>,
    pub error: Option<String>,
}

pub fn parse_server_address(raw: &str) -> AppResult<(String, u16, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 253
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '?' | '#'))
    {
        return Err(AppError::msg("Введите корректный адрес сервера (например, mc.example.com или host:25565)"));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::msg("Адрес сервера не может начинаться с '-'"));
    }

    let (host, port) = if let Some(rest) = trimmed.strip_prefix('[') {
        // IPv6 literal [::1] or [::1]:25565
        let Some((ip, tail)) = rest.split_once(']') else {
            return Err(AppError::msg("Некорректный IPv6-адрес сервера"));
        };
        let p = if tail.is_empty() {
            DEFAULT_PORT
        } else if let Some(ps) = tail.strip_prefix(':') {
            ps.parse::<u16>()
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| AppError::msg("Порт должен быть от 1 до 65535"))?
        } else {
            return Err(AppError::msg("Некорректный порт после IPv6-адреса"));
        };
        (ip.to_string(), p)
    } else if let Some((h, ps)) = trimmed.rsplit_once(':') {
        if h.contains(':') {
            (trimmed.to_string(), DEFAULT_PORT)
        } else {
            let p = ps
                .parse::<u16>()
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| AppError::msg("Порт должен быть от 1 до 65535"))?;
            (h.to_string(), p)
        }
    } else {
        (trimmed.to_string(), DEFAULT_PORT)
    };

    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'_'))
    {
        return Err(AppError::msg("Недопустимые символы в адресе сервера"));
    }

    let normalized = if port == DEFAULT_PORT {
        if host.contains(':') {
            format!("[{host}]")
        } else {
            host.clone()
        }
    } else if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Ok((host, port, normalized))
}

fn encode_varint(mut value: u32, out: &mut Vec<u8>) {
    loop {
        let mut temp = (value & 0x7F) as u8;
        value >>= 7;
        if value != 0 {
            temp |= 0x80;
        }
        out.push(temp);
        if value == 0 {
            break;
        }
    }
}

fn read_varint<R: Read>(r: &mut R) -> AppResult<u32> {
    let mut num_read = 0usize;
    let mut result = 0u32;
    let mut buf = [0u8; 1];
    loop {
        r.read_exact(&mut buf)
            .map_err(|_| AppError::msg("Сервер прервал соединение"))?;
        let byte = buf[0];
        result |= ((byte & 0x7F) as u32) << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err(AppError::msg("Некорректный формат ответа сервера"));
        }
        if (byte & 0x80) == 0 {
            break;
        }
    }
    Ok(result)
}

fn strip_mc_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

fn extract_motd_text(val: &Value) -> String {
    match val {
        Value::String(s) => strip_mc_codes(s),
        Value::Object(map) => {
            let mut buf = String::new();
            if let Some(text) = map.get("text").and_then(|v| v.as_str()) {
                buf.push_str(&strip_mc_codes(text));
            }
            if let Some(extra) = map.get("extra").and_then(|v| v.as_array()) {
                for item in extra {
                    buf.push_str(&extract_motd_text(item));
                }
            }
            buf
        }
        Value::Array(arr) => arr.iter().map(extract_motd_text).collect::<String>(),
        _ => String::new(),
    }
}

fn valid_favicon(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim().replace(['\n', '\r'], "");
    if s.len() > 140_000 {
        return None;
    }
    let payload = s.strip_prefix("data:image/png;base64,")?;
    if !payload.is_empty()
        && payload
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        Some(s)
    } else {
        None
    }
}

fn ping_blocking(address: &str) -> ServerPingResult {
    let (host, port, normalized) = match parse_server_address(address) {
        Ok(v) => v,
        Err(e) => {
            return ServerPingResult {
                address: address.to_string(),
                online: false,
                latency_ms: None,
                players_online: 0,
                players_max: 0,
                version_name: String::new(),
                motd: String::new(),
                favicon: None,
                error: Some(e.to_string()),
            };
        }
    };

    let target = (host.as_str(), port);
    let sock_addr = match target.to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => {
            return ServerPingResult {
                address: normalized,
                online: false,
                latency_ms: None,
                players_online: 0,
                players_max: 0,
                version_name: String::new(),
                motd: String::new(),
                favicon: None,
                error: Some("Не удалось найти адрес сервера".into()),
            };
        }
    };

    let start = Instant::now();
    let mut stream = match TcpStream::connect_timeout(&sock_addr, Duration::from_secs(3)) {
        Ok(s) => s,
        Err(_) => {
            return ServerPingResult {
                address: normalized,
                online: false,
                latency_ms: None,
                players_online: 0,
                players_max: 0,
                version_name: String::new(),
                motd: String::new(),
                favicon: None,
                error: Some("Сервер не отвечает или выключен".into()),
            };
        }
    };
    let connect_ms = start.elapsed().as_millis() as u64;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    // Build Handshake packet (ID 0x00, protocol 767, host, port, next_state = 1)
    let mut hs_body = Vec::new();
    hs_body.push(0x00);
    encode_varint(767, &mut hs_body);
    encode_varint(host.len() as u32, &mut hs_body);
    hs_body.extend_from_slice(host.as_bytes());
    hs_body.extend_from_slice(&port.to_be_bytes());
    encode_varint(1, &mut hs_body);

    let mut packet = Vec::new();
    encode_varint(hs_body.len() as u32, &mut packet);
    packet.extend_from_slice(&hs_body);
    // Status Request packet: len=1, id=0x00
    packet.push(1);
    packet.push(0x00);

    if stream.write_all(&packet).is_err() {
        return ServerPingResult {
            address: normalized,
            online: false,
            latency_ms: None,
            players_online: 0,
            players_max: 0,
            version_name: String::new(),
            motd: String::new(),
            favicon: None,
            error: Some("Не удалось отправить запрос серверу".into()),
        };
    }

    let parse_res = (|| -> AppResult<Value> {
        let pkt_len = read_varint(&mut stream)? as usize;
        if pkt_len == 0 || pkt_len > MAX_PACKET_BYTES {
            return Err(AppError::msg("Некорректный размер ответа сервера"));
        }
        let pkt_id = read_varint(&mut stream)?;
        if pkt_id != 0x00 {
            return Err(AppError::msg("Сервер вернул неожиданный тип пакета"));
        }
        let str_len = read_varint(&mut stream)? as usize;
        if str_len > MAX_PACKET_BYTES {
            return Err(AppError::msg("Ответ сервера слишком большой"));
        }
        let mut json_buf = vec![0u8; str_len];
        stream
            .read_exact(&mut json_buf)
            .map_err(|_| AppError::msg("Неполный ответ от сервера"))?;
        serde_json::from_slice::<Value>(&json_buf)
            .map_err(|_| AppError::msg("Сервер вернул некорректный JSON"))
    })();

    let json = match parse_res {
        Ok(v) => v,
        Err(e) => {
            return ServerPingResult {
                address: normalized,
                online: false,
                latency_ms: None,
                players_online: 0,
                players_max: 0,
                version_name: String::new(),
                motd: String::new(),
                favicon: None,
                error: Some(e.to_string()),
            };
        }
    };

    let players_online = json
        .get("players")
        .and_then(|p| p.get("online"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let players_max = json
        .get("players")
        .and_then(|p| p.get("max"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let version_name = json
        .get("version")
        .and_then(|v| v.get("name"))
        .and_then(|v| v.as_str())
        .map(strip_mc_codes)
        .unwrap_or_default()
        .chars()
        .take(48)
        .collect();
    let motd = json
        .get("description")
        .map(extract_motd_text)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(180)
        .collect();
    let favicon = valid_favicon(json.get("favicon").and_then(|v| v.as_str()));

    ServerPingResult {
        address: normalized,
        online: true,
        latency_ms: Some(connect_ms),
        players_online,
        players_max,
        version_name,
        motd,
        favicon,
        error: None,
    }
}

pub async fn ping_server(address: String) -> ServerPingResult {
    let fallback_addr = address.clone();
    tokio::task::spawn_blocking(move || ping_blocking(&address))
        .await
        .unwrap_or_else(|_| ServerPingResult {
            address: fallback_addr,
            online: false,
            latency_ms: None,
            players_online: 0,
            players_max: 0,
            version_name: String::new(),
            motd: String::new(),
            favicon: None,
            error: Some("Внутренняя ошибка опроса сервера".into()),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_host_and_optional_port() {
        assert_eq!(
            parse_server_address("play.example.com").unwrap(),
            ("play.example.com".into(), 25565, "play.example.com".into())
        );
        assert_eq!(
            parse_server_address("127.0.0.1:25570").unwrap(),
            ("127.0.0.1".into(), 25570, "127.0.0.1:25570".into())
        );
        assert!(parse_server_address("-badhost").is_err());
        assert!(parse_server_address("host:99999").is_err());
        assert!(parse_server_address("host/path").is_err());
    }

    #[test]
    fn strips_formatting_codes_and_flattens_motd() {
        let json: Value = serde_json::from_str(
            r#"{"text":"§aПривет ","extra":[{"text":"§lмир!","color":"gold"}]}"#,
        )
        .unwrap();
        assert_eq!(extract_motd_text(&json), "Привет мир!");
    }

    #[test]
    fn varint_roundtrip() {
        let mut buf = Vec::new();
        encode_varint(767, &mut buf);
        let mut cursor = std::io::Cursor::new(buf);
        assert_eq!(read_varint(&mut cursor).unwrap(), 767);
    }
}
