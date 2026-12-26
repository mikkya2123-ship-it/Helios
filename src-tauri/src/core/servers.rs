use crate::core::error::{AppError, AppResult};
use serde::Serialize;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const MAX_PACKET_BYTES: usize = 256 * 1024;
const DEFAULT_PORT: u16 = 25565;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PingModInfo {
    pub mod_id: String,
    pub version: String,
    pub ignore_server_only: bool,
    pub has_required_channel: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerModMeta {
    pub loader: String,
    pub fml_network_version: Option<i32>,
    pub truncated: bool,
    pub mods: Vec<PingModInfo>,
}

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
    #[serde(default)]
    pub mod_meta: Option<ServerModMeta>,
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

fn detect_proxy_offline(
    host: &str,
    version_name: &str,
    motd: &str,
    players_online: u64,
    players_max: u64,
) -> Option<String> {
    let h = host.to_ascii_lowercase();
    let v = version_name.trim().to_ascii_lowercase();
    let m = motd.trim().to_ascii_lowercase();
    let is_proxy_host = h.ends_with(".aternos.me")
        || h.ends_with(".exaroton.me")
        || m.contains("aternos.org")
        || m.contains("exaroton.com")
        || m.contains("exaroton.me");

    if v.contains("offline")
        || m.contains("this server is offline")
        || m.contains("server is offline")
        || m.contains("сервер выключен")
    {
        return Some("Выключен".into());
    }
    if is_proxy_host {
        if v.contains("starting") || v.contains("loading") || v.contains("preparing") {
            return Some("Запускается".into());
        }
        if v.contains("stopping") {
            return Some("Останавливается".into());
        }
        if v.contains("not found") || m.contains("server not found") {
            return Some("Сервер не найден".into());
        }
        if v.contains("crashed") || v.contains("error") {
            return Some("Сбой сервера".into());
        }
        if players_max == 0 && players_online == 0 {
            return Some("Выключен".into());
        }
    }
    None
}

fn read_buf_varint(buf: &[u8], pos: &mut usize) -> Option<u32> {
    let mut result = 0u32;
    let mut shift = 0u32;
    for _ in 0..5 {
        let &byte = buf.get(*pos)?;
        *pos += 1;
        result |= ((byte & 0x7F) as u32) << shift;
        if (byte & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

fn read_buf_string(buf: &[u8], pos: &mut usize, max_len: usize) -> Option<String> {
    let len = read_buf_varint(buf, pos)? as usize;
    if len > max_len {
        return None;
    }
    let end = pos.checked_add(len)?;
    let slice = buf.get(*pos..end)?;
    *pos = end;
    Some(String::from_utf8_lossy(slice).into_owned())
}

/// Decodes Forge FML3 `forgeData.d` (15-bit UTF-16 packed FriendlyByteBuf) safely with strict bounds.
pub fn decode_forge_d(d: &str, fml_network_version: Option<i32>) -> Option<ServerModMeta> {
    let chars: Vec<u16> = d.encode_utf16().collect();
    if chars.len() < 2 {
        return None;
    }
    let size = (chars[0] as usize) | ((chars[1] as usize) << 15);
    if size < 3 || size > 256 * 1024 {
        return None;
    }
    let mut raw = Vec::with_capacity(size);
    let mut bit_buf: u32 = 0;
    let mut bits_in_buf: u32 = 0;
    for &c in &chars[2..] {
        while bits_in_buf >= 8 {
            raw.push((bit_buf & 0xFF) as u8);
            bit_buf >>= 8;
            bits_in_buf -= 8;
        }
        bit_buf |= ((c & 0x7FFF) as u32) << bits_in_buf;
        bits_in_buf += 15;
        if raw.len() >= size + 2 {
            break;
        }
    }
    while raw.len() < size && bits_in_buf > 0 {
        raw.push((bit_buf & 0xFF) as u8);
        bit_buf >>= 8;
        bits_in_buf = bits_in_buf.saturating_sub(8);
    }
    if raw.len() < size {
        return None;
    }
    raw.truncate(size);

    let mut pos = 0usize;
    let truncated = *raw.get(pos)? != 0;
    pos += 1;
    let hi = *raw.get(pos)? as usize;
    let lo = *raw.get(pos + 1)? as usize;
    pos += 2;
    let mods_count = (hi << 8) | lo;
    if mods_count > 2000 {
        return None;
    }

    let mut mods = Vec::with_capacity(mods_count.min(256));
    for _ in 0..mods_count {
        let flags = read_buf_varint(&raw, &mut pos)?;
        let ch_count = (flags >> 1) as usize;
        let ignore_server_only = (flags & 1) != 0;
        if ch_count > 256 {
            return None;
        }
        let mod_id = read_buf_string(&raw, &mut pos, 256)?;
        let version = if ignore_server_only {
            String::new()
        } else {
            read_buf_string(&raw, &mut pos, 256)?
        };
        let mut has_required_channel = false;
        for _ in 0..ch_count {
            let _ch_name = read_buf_string(&raw, &mut pos, 512)?;
            let _ch_ver = read_buf_string(&raw, &mut pos, 256)?;
            let &is_optional = raw.get(pos)?;
            pos += 1;
            // In Forge ServerStatusPing, channel boolean `false` means required on client.
            if is_optional == 0 {
                has_required_channel = true;
            }
        }
        if !mod_id.trim().is_empty() {
            mods.push(PingModInfo {
                mod_id: mod_id.trim().to_ascii_lowercase(),
                version: version.trim().to_string(),
                ignore_server_only,
                has_required_channel,
            });
        }
    }

    let loader = if fml_network_version.unwrap_or(0) >= 4 {
        "neoforge"
    } else {
        "forge"
    };

    Some(ServerModMeta {
        loader: loader.into(),
        fml_network_version,
        truncated,
        mods,
    })
}

fn parse_server_mod_meta(json: &Value) -> Option<ServerModMeta> {
    if let Some(fd) = json.get("forgeData").and_then(|v| v.as_object()) {
        let net_ver = fd.get("fmlNetworkVersion").and_then(|v| v.as_i64()).map(|v| v as i32);
        let truncated = fd.get("truncated").and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(d_str) = fd.get("d").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            if let Some(meta) = decode_forge_d(d_str, net_ver) {
                return Some(meta);
            }
        }
        if let Some(arr) = fd.get("mods").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
            let mut mods = Vec::new();
            for item in arr.iter().take(2000) {
                let Some(id) = item.get("modId").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let marker = item.get("modmarker").and_then(|v| v.as_str()).unwrap_or("").trim();
                let ignore = marker.eq_ignore_ascii_case("IGNORESERVERONLY")
                    || marker.contains("IGNORE_SERVER_ONLY")
                    || marker.eq_ignore_ascii_case("NONE");
                mods.push(PingModInfo {
                    mod_id: id.to_ascii_lowercase(),
                    version: if ignore { String::new() } else { marker.to_string() },
                    ignore_server_only: ignore,
                    has_required_channel: !ignore,
                });
            }
            if !mods.is_empty() {
                return Some(ServerModMeta {
                    loader: if net_ver.unwrap_or(0) >= 4 { "neoforge".into() } else { "forge".into() },
                    fml_network_version: net_ver,
                    truncated,
                    mods,
                });
            }
        }
    }
    if let Some(mi) = json.get("modinfo").and_then(|v| v.as_object()) {
        if let Some(arr) = mi.get("modList").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
            let mut mods = Vec::new();
            for item in arr.iter().take(2000) {
                let Some(id) = item.get("modid").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let ver = item.get("version").and_then(|v| v.as_str()).unwrap_or("").trim();
                mods.push(PingModInfo {
                    mod_id: id.to_ascii_lowercase(),
                    version: ver.to_string(),
                    ignore_server_only: false,
                    has_required_channel: true,
                });
            }
            if !mods.is_empty() {
                return Some(ServerModMeta {
                    loader: "forge".into(),
                    fml_network_version: Some(1),
                    truncated: false,
                    mods,
                });
            }
        }
    }
    None
}

fn fail_ping(address: String, error: String) -> ServerPingResult {
    ServerPingResult {
        address,
        online: false,
        latency_ms: None,
        players_online: 0,
        players_max: 0,
        version_name: String::new(),
        motd: String::new(),
        favicon: None,
        error: Some(error),
        mod_meta: None,
    }
}

fn ping_blocking(address: &str) -> ServerPingResult {
    let (host, port, normalized) = match parse_server_address(address) {
        Ok(v) => v,
        Err(e) => return fail_ping(address.to_string(), e.to_string()),
    };

    let target = (host.as_str(), port);
    let sock_addr = match target.to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return fail_ping(normalized, "Не удалось найти адрес сервера".into()),
    };

    let start = Instant::now();
    let mut stream = match TcpStream::connect_timeout(&sock_addr, Duration::from_secs(3)) {
        Ok(s) => s,
        Err(_) => return fail_ping(normalized, "Сервер не отвечает или выключен".into()),
    };
    let connect_ms = start.elapsed().as_millis() as u64;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    // Build Handshake packet (ID 0x00, protocol 767, lowercase host, port, next_state = 1)
    let hs_host = host.to_ascii_lowercase();
    let mut hs_body = Vec::new();
    hs_body.push(0x00);
    encode_varint(767, &mut hs_body);
    encode_varint(hs_host.len() as u32, &mut hs_body);
    hs_body.extend_from_slice(hs_host.as_bytes());
    hs_body.extend_from_slice(&port.to_be_bytes());
    encode_varint(1, &mut hs_body);

    let mut packet = Vec::new();
    encode_varint(hs_body.len() as u32, &mut packet);
    packet.extend_from_slice(&hs_body);
    // Status Request packet: len=1, id=0x00
    packet.push(1);
    packet.push(0x00);

    if stream.write_all(&packet).is_err() {
        return fail_ping(normalized, "Не удалось отправить запрос серверу".into());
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
        Err(e) => return fail_ping(normalized, e.to_string()),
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
    let version_name: String = json
        .get("version")
        .and_then(|v| v.get("name"))
        .and_then(|v| v.as_str())
        .map(strip_mc_codes)
        .unwrap_or_default()
        .chars()
        .take(48)
        .collect();
    let motd: String = json
        .get("description")
        .map(extract_motd_text)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(180)
        .collect();
    let favicon = valid_favicon(json.get("favicon").and_then(|v| v.as_str()));

    if let Some(offline_reason) = detect_proxy_offline(&host, &version_name, &motd, players_online, players_max) {
        return ServerPingResult {
            address: normalized,
            online: false,
            latency_ms: None,
            players_online: 0,
            players_max: 0,
            version_name,
            motd,
            favicon,
            error: Some(offline_reason),
            mod_meta: None,
        };
    }

    let mod_meta = parse_server_mod_meta(&json);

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
        mod_meta,
    }
}

pub async fn ping_server(address: String) -> ServerPingResult {
    let fallback_addr = address.clone();
    tokio::task::spawn_blocking(move || ping_blocking(&address))
        .await
        .unwrap_or_else(|_| fail_ping(fallback_addr, "Внутренняя ошибка опроса сервера".into()))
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

    #[test]
    fn detects_aternos_offline_and_starting_proxy_responses() {
        assert_eq!(
            detect_proxy_offline(
                "negativepidernos.aternos.me",
                "● Offline",
                "This server is offline.\npowered by aternos.org",
                0,
                0
            ),
            Some("Выключен".into())
        );
        assert_eq!(
            detect_proxy_offline(
                "demo.aternos.me",
                "● Starting",
                "Starting...",
                0,
                0
            ),
            Some("Запускается".into())
        );
        assert_eq!(
            detect_proxy_offline(
                "demo.aternos.me",
                "Forge 1.20.1",
                "Наш сервер с друзьями",
                0,
                20
            ),
            None
        );
        assert_eq!(
            detect_proxy_offline(
                "play.example.com",
                "Paper 1.21.1",
                "Survival SMP",
                3,
                100
            ),
            None
        );
    }

    #[test]
    fn decodes_fml3_forge_data_and_rejects_corrupt_payloads() {
        fn encode_15bit(bytes: &[u8]) -> String {
            let mut u16s = vec![(bytes.len() & 0x7FFF) as u16, (bytes.len() >> 15) as u16];
            let mut bit_buf: u32 = 0;
            let mut bits: u32 = 0;
            for &b in bytes {
                bit_buf |= (b as u32) << bits;
                bits += 8;
                while bits >= 15 {
                    u16s.push((bit_buf & 0x7FFF) as u16);
                    bit_buf >>= 15;
                    bits -= 15;
                }
            }
            if bits > 0 {
                u16s.push((bit_buf & 0x7FFF) as u16);
            }
            String::from_utf16(&u16s).unwrap()
        }

        let mut raw = Vec::new();
        raw.push(0); // truncated = false
        raw.extend_from_slice(&3u16.to_be_bytes()); // 3 mods
        // mod 1: carryon = 2.1.2.7 with 1 required channel (optional = 0)
        raw.push((1 << 1) | 0);
        raw.push(7); raw.extend_from_slice(b"carryon");
        raw.push(7); raw.extend_from_slice(b"2.1.2.7");
        raw.push(14); raw.extend_from_slice(b"carryonpackets");
        raw.push(3); raw.extend_from_slice(b"1.0");
        raw.push(0);
        // mod 2: sophisticatedbackpacks = 3.26.22.2264 with 1 required channel
        raw.push((1 << 1) | 0);
        raw.push(22); raw.extend_from_slice(b"sophisticatedbackpacks");
        raw.push(12); raw.extend_from_slice(b"3.26.22.2264");
        raw.push(7); raw.extend_from_slice(b"channel");
        raw.push(12); raw.extend_from_slice(b"3.26.22.2264");
        raw.push(0);
        // mod 3: jade = IGNORESERVERONLY, 0 channels
        raw.push(1);
        raw.push(4); raw.extend_from_slice(b"jade");
        raw.push(0); // non-mod channels count

        let packed = encode_15bit(&raw);
        let meta = decode_forge_d(&packed, Some(3)).expect("valid forgeData.d");
        assert_eq!(meta.loader, "forge");
        assert!(!meta.truncated);
        assert_eq!(meta.mods.len(), 3);
        assert_eq!(meta.mods[0].mod_id, "carryon");
        assert_eq!(meta.mods[0].version, "2.1.2.7");
        assert!(meta.mods[0].has_required_channel);
        assert_eq!(meta.mods[1].mod_id, "sophisticatedbackpacks");
        assert_eq!(meta.mods[1].version, "3.26.22.2264");
        assert!(meta.mods[2].ignore_server_only);
        assert!(!meta.mods[2].has_required_channel);

        // Corrupt / truncated inputs must safely return None.
        assert!(decode_forge_d("", Some(3)).is_none());
        assert!(decode_forge_d("A", Some(3)).is_none());
        assert!(decode_forge_d(&encode_15bit(&[0, 0xFF, 0xFF]), Some(3)).is_none());
    }
}
