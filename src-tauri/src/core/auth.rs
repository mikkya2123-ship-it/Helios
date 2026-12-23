use crate::core::error::{AppError, AppResult};
use crate::core::http::{client, read_response_bytes_limited};
use crate::core::models::{Session, Settings, StoredProfile};
use chrono::Utc;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use uuid::Uuid;

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";
const XBOX_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Clone, Debug)]
pub struct DeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub created_at: i64,
    pub message: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStartView {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum PollOutcome {
    Pending,
    SlowDown,
    Expired,
    Success(Session, StoredProfile),
    Failed(String),
}

async fn post_form(url: &str, form: &[(&str, String)]) -> AppResult<(u16, Value)> {
    let resp = client()
        .post(url)
        .timeout(Duration::from_secs(45))
        .form(form)
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось связаться с Microsoft: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 1024 * 1024).await.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let json = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({ "raw": text }));
    Ok((status, json))
}

async fn post_json(url: &str, body: &Value, bearer: Option<&str>) -> AppResult<(u16, Value)> {
    let mut req = client()
        .post(url)
        .timeout(Duration::from_secs(45))
        .header("Accept", "application/json")
        .json(body);
    if let Some(token) = bearer {
        req = req.bearer_auth(token);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось связаться с сервисами Xbox/Minecraft: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 1024 * 1024).await.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let json = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({ "raw": text }));
    Ok((status, json))
}

async fn get_json_bearer(url: &str, bearer: &str) -> AppResult<(u16, Value)> {
    let resp = client()
        .get(url)
        .timeout(Duration::from_secs(45))
        .header("Accept", "application/json")
        .bearer_auth(bearer)
        .send()
        .await
        .map_err(|e| AppError::msg(format!("Не удалось связаться с Minecraft Services: {e}")))?;
    let status = resp.status().as_u16();
    let bytes = read_response_bytes_limited(resp, 1024 * 1024).await.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let json = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({ "raw": text }));
    Ok((status, json))
}

pub async fn start_device_code(client_id: &str) -> AppResult<DeviceStart> {
    if client_id.trim().is_empty() {
        return Err(AppError::msg(
            "Не указан Azure Client ID. Откройте «Настройки → Аккаунт», вставьте Client ID своего приложения Azure (public client) и повторите вход.",
        ));
    }
    let (status, json) = post_form(
        DEVICE_CODE_URL,
        &[
            ("client_id", client_id.to_string()),
            ("scope", SCOPE.to_string()),
        ],
    )
    .await?;
    if !(200..300).contains(&status) {
        let desc = json
            .get("error_description")
            .and_then(|v| v.as_str())
            .or_else(|| json.get("error").and_then(|v| v.as_str()))
            .unwrap_or("неизвестная ошибка");
        return Err(AppError::msg(format!(
            "Microsoft отклонил запрос кода устройства: {desc}"
        )));
    }
    let device_code = json
        .get("device_code")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("Microsoft не вернул device_code"))?
        .to_string();
    let user_code = json
        .get("user_code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let verification_uri = json
        .get("verification_uri")
        .and_then(|v| v.as_str())
        .or_else(|| json.get("verification_url").and_then(|v| v.as_str()))
        .unwrap_or("https://www.microsoft.com/link")
        .to_string();
    let expires_in = json.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(900);
    let interval = json.get("interval").and_then(|v| v.as_u64()).unwrap_or(5);
    let message = json
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok(DeviceStart {
        device_code,
        user_code,
        verification_uri,
        expires_in,
        interval,
        created_at: Utc::now().timestamp(),
        message,
    })
}

pub fn has_java_entitlement(ent: &Value) -> bool {
    ent.get("items")
        .and_then(|i| i.as_array())
        .map(|items| {
            items.iter().any(|item| {
                matches!(
                    item.get("name").and_then(|n| n.as_str()),
                    Some("product_minecraft" | "game_minecraft")
                )
            })
        })
        .unwrap_or(false)
}

async fn complete_minecraft_chain(
    client_id: &str,
    ms_access_token: &str,
    refresh_token: Option<String>,
    ms_expires_in: u64,
) -> AppResult<Session> {
    // 1. Xbox Live
    let (status, xbl) = post_json(
        XBOX_AUTH_URL,
        &json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }),
        None,
    )
    .await?;
    if !(200..300).contains(&status) {
        return Err(AppError::msg(format!(
            "Xbox Live не принял токен Microsoft (HTTP {status}). Попробуйте войти снова."
        )));
    }
    let xbl_token = xbl
        .get("Token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("Xbox Live не вернул токен"))?
        .to_string();
    let xui = xbl
        .get("DisplayClaims")
        .and_then(|d| d.get("xui"))
        .and_then(|x| x.as_array())
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or(Value::Null);
    let uhs = xui
        .get("uhs")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("Xbox Live не вернул идентификатор пользователя"))?
        .to_string();
    let xuid_from_xbl = xui.get("xid").and_then(|v| v.as_str()).map(|s| s.to_string());

    // 2. XSTS
    let (status, xsts) = post_json(
        XSTS_URL,
        &json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }),
        None,
    )
    .await?;
    if !(200..300).contains(&status) {
        let xerr = xsts.get("XErr").and_then(|v| v.as_u64()).unwrap_or(0);
        let msg = match xerr {
            2148916233 => "У этого Microsoft-аккаунта нет профиля Xbox. Создайте его на xbox.com и повторите вход.",
            2148916235 => "Xbox Live недоступен в регионе аккаунта.",
            2148916236 | 2148916237 => "Аккаунту требуется подтверждение совершеннолетия (взрослая верификация Xbox).",
            2148916238 => "Детский аккаунт нельзя добавить в семью автоматически — настройте доступ в семейной группе Microsoft.",
            _ => "Xbox Live отклонил авторизацию. Проверьте профиль Xbox и повторите попытку.",
        };
        return Err(AppError::msg(msg));
    }
    let xsts_token = xsts
        .get("Token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("XSTS не вернул токен"))?
        .to_string();
    let xuid = xsts
        .get("DisplayClaims")
        .and_then(|d| d.get("xui"))
        .and_then(|x| x.as_array())
        .and_then(|a| a.first())
        .and_then(|u| u.get("xid"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or(xuid_from_xbl);

    // 3. Minecraft login
    let (status, mc) = post_json(
        MC_LOGIN_URL,
        &json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") }),
        None,
    )
    .await?;
    if !(200..300).contains(&status) {
        return Err(AppError::msg(format!(
            "Minecraft Services не выдал токен (HTTP {status}). Повторите вход или проверьте статус сервисов Mojang."
        )));
    }
    let mc_access = mc
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("Minecraft Services не вернул access_token"))?
        .to_string();
    let mc_expires_in = mc.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(ms_expires_in);

    // 4. Entitlements
    let (status, ent) = get_json_bearer(MC_ENTITLEMENTS_URL, &mc_access).await?;
    if !(200..300).contains(&status) {
        return Err(AppError::msg(format!(
            "Не удалось проверить лицензию Minecraft (HTTP {status})."
        )));
    }
    if !has_java_entitlement(&ent) {
        return Err(AppError::msg(
            "На этом Microsoft-аккаунте нет Minecraft: Java Edition. Helios запускает игру только для лицензионных аккаунтов.",
        ));
    }

    // 5. Profile
    let (status, profile) = get_json_bearer(MC_PROFILE_URL, &mc_access).await?;
    if status == 404 {
        return Err(AppError::msg(
            "У аккаунта нет профиля Minecraft: Java Edition. Создайте игровое имя в официальном лаунчере и повторите вход.",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(AppError::msg(format!(
            "Не удалось получить профиль Minecraft (HTTP {status})."
        )));
    }
    let name = profile
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("В профиле Minecraft нет игрового имени"))?
        .to_string();
    let uuid = profile
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("В профиле Minecraft нет UUID"))?
        .replace('-', "");

    Ok(Session {
        kind: "microsoft".into(),
        name,
        uuid,
        access_token: mc_access,
        user_type: "msa".into(),
        xuid,
        expires_at: Some(Utc::now().timestamp() + mc_expires_in as i64),
        refresh_token,
        owns_license: true,
        client_id: Some(client_id.to_string()),
    })
}

pub async fn poll_device_code(client_id: &str, device_code: &str) -> AppResult<PollOutcome> {
    let (status, json) = post_form(
        TOKEN_URL,
        &[
            ("client_id", client_id.to_string()),
            (
                "grant_type",
                "urn:ietf:params:oauth:grant-type:device_code".to_string(),
            ),
            ("device_code", device_code.to_string()),
        ],
    )
    .await?;
    if (200..300).contains(&status) {
        let ms_access = json
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::msg("Microsoft не вернул access_token"))?
            .to_string();
        let refresh = json
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let expires_in = json.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
        match complete_minecraft_chain(client_id, &ms_access, refresh, expires_in).await {
            Ok(session) => {
                let stored = StoredProfile {
                    kind: "microsoft".into(),
                    name: session.name.clone(),
                    uuid: session.uuid.clone(),
                };
                return Ok(PollOutcome::Success(session, stored));
            }
            Err(e) => return Ok(PollOutcome::Failed(e.to_string())),
        }
    }
    match json.get("error").and_then(|v| v.as_str()).unwrap_or("") {
        "authorization_pending" => Ok(PollOutcome::Pending),
        "slow_down" => Ok(PollOutcome::SlowDown),
        "expired_token" => Ok(PollOutcome::Expired),
        "authorization_declined" | "access_denied" => {
            Ok(PollOutcome::Failed("Вход отклонён в Microsoft.".into()))
        }
        "bad_verification_code" => Ok(PollOutcome::Failed(
            "Код устройства недействителен. Запросите новый код.".into(),
        )),
        other => {
            let desc = json
                .get("error_description")
                .and_then(|v| v.as_str())
                .unwrap_or(other);
            Ok(PollOutcome::Failed(format!(
                "Ошибка входа Microsoft: {desc}"
            )))
        }
    }
}

pub async fn refresh_microsoft_session(session: &Session, client_id: &str) -> AppResult<Session> {
    let refresh = session
        .refresh_token
        .clone()
        .ok_or_else(|| AppError::msg("Сессия Microsoft истекла — войдите снова."))?;
    if client_id.trim().is_empty() {
        return Err(AppError::msg("Сессия Microsoft истекла — войдите снова."));
    }
    let (status, json) = post_form(
        TOKEN_URL,
        &[
            ("client_id", client_id.to_string()),
            ("grant_type", "refresh_token".to_string()),
            ("refresh_token", refresh.clone()),
            ("scope", SCOPE.to_string()),
        ],
    )
    .await?;
    if !(200..300).contains(&status) {
        return Err(AppError::msg("Сессия Microsoft истекла — войдите снова."));
    }
    let ms_access = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("Не удалось обновить сессию Microsoft."))?
        .to_string();
    let new_refresh = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or(refresh);
    let expires_in = json.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
    complete_minecraft_chain(client_id, &ms_access, Some(new_refresh), expires_in).await
}

pub async fn ensure_fresh_session(session: Session, settings: &Settings) -> AppResult<Session> {
    if session.kind != "microsoft" {
        return Ok(session);
    }
    let expires = session.expires_at.unwrap_or(0);
    if expires - Utc::now().timestamp() > 300 {
        return Ok(session);
    }
    let client_id = session
        .client_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| settings.effective_client_id());
    refresh_microsoft_session(&session, &client_id).await
}

pub fn offline_profile(username: &str, license_confirmed: bool) -> AppResult<(Session, StoredProfile)> {
    if !license_confirmed {
        return Err(AppError::msg(
            "Подтвердите, что у вас есть лицензионная копия Minecraft: Java Edition — без этого локальный профиль недоступен.",
        ));
    }
    let name = username.trim();
    if name.len() < 3 || name.len() > 16 {
        return Err(AppError::msg(
            "Имя локального профиля должно быть от 3 до 16 символов.",
        ));
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(AppError::msg(
            "В локальном профиле допустимы только латинские буквы, цифры и подчёркивание.",
        ));
    }
    if crate::core::paths::is_windows_reserved_name(name) {
        return Err(AppError::msg(
            "Это имя зарезервировано Windows и не может использоваться для профиля.",
        ));
    }
    // Exact Minecraft Java Edition UUID.nameUUIDFromBytes("OfflinePlayer:<name>") = raw MD5 + v3/RFC4122 bits
    let mut hash = md5_rfc1321(format!("OfflinePlayer:{name}").as_bytes());
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;
    let uuid = Uuid::from_bytes(hash).simple().to_string();
    let session = Session::offline(name, &uuid);
    let stored = StoredProfile {
        kind: "offline".into(),
        name: name.to_string(),
        uuid,
    };
    Ok((session, stored))
}

fn md5_rfc1321(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

#[cfg(test)]
mod offline_uuid_tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_minecraft_java_md5_and_blocks_reserved_names() {
        let (_, stored) = offline_profile("Notch", true).unwrap();
        assert_eq!(stored.uuid, "b50ad385829d3141a2167e7d7539ba7f");
        assert!(offline_profile("CON", true).is_err());
        assert!(offline_profile("NUL", true).is_err());
    }
}
