use crate::core::error::{AppError, AppResult};
use crate::core::paths::{atomic_write_bytes, safe_id, Paths};
use std::collections::HashMap;
use std::path::PathBuf;

fn secrets_file(paths: &Paths) -> PathBuf {
    paths.base.join("server_secrets.bin")
}

#[cfg(windows)]
mod dpapi {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plaintext: &[u8]) -> AppResult<Vec<u8>> {
        let mut input = DataBlob {
            cb_data: plaintext
                .len()
                .try_into()
                .map_err(|_| AppError::msg("Секретные данные слишком велики"))?,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        // SAFETY: input points to valid plaintext buffer for the duration of the call;
        // output buffer allocated by Windows is copied and freed via LocalFree.
        let ok = unsafe {
            CryptProtectData(
                &mut input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err(AppError::msg("Не удалось зашифровать токен через Windows DPAPI"));
        }
        let bytes = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(bytes)
    }

    pub fn unprotect(ciphertext: &[u8]) -> AppResult<Vec<u8>> {
        let mut input = DataBlob {
            cb_data: ciphertext
                .len()
                .try_into()
                .map_err(|_| AppError::msg("Файл токенов повреждён"))?,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &mut input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err(AppError::msg(
                "Не удалось расшифровать локальный токен (введите его заново)",
            ));
        }
        let bytes = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(bytes)
    }
}

#[cfg(not(windows))]
mod dpapi {
    use super::*;
    pub fn protect(plaintext: &[u8]) -> AppResult<Vec<u8>> {
        Ok(plaintext.to_vec())
    }
    pub fn unprotect(ciphertext: &[u8]) -> AppResult<Vec<u8>> {
        Ok(ciphertext.to_vec())
    }
}

fn read_map(paths: &Paths) -> HashMap<String, String> {
    let path = secrets_file(paths);
    let Ok(enc) = std::fs::read(&path) else {
        return HashMap::new();
    };
    if enc.is_empty() {
        return HashMap::new();
    }
    let Ok(plain) = dpapi::unprotect(&enc) else {
        return HashMap::new();
    };
    serde_json::from_slice(&plain).unwrap_or_default()
}

fn write_map(paths: &Paths, map: &HashMap<String, String>) -> AppResult<()> {
    let plain = serde_json::to_vec(map)?;
    let enc = dpapi::protect(&plain)?;
    atomic_write_bytes(&secrets_file(paths), &enc)
}

pub fn set_server_token(paths: &Paths, server_id: &str, token: &str) -> AppResult<()> {
    let id = safe_id(server_id)?;
    let trimmed = token.trim();
    let mut map = read_map(paths);
    if trimmed.is_empty() {
        map.remove(&id);
    } else {
        if trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
            return Err(AppError::msg("Некорректный формат API-токена"));
        }
        map.insert(id, trimmed.to_string());
    }
    write_map(paths, &map)
}

pub fn get_server_token(paths: &Paths, server_id: &str) -> Option<String> {
    let id = safe_id(server_id).ok()?;
    read_map(paths).remove(&id)
}

pub fn has_server_token(paths: &Paths, server_id: &str) -> bool {
    let Ok(id) = safe_id(server_id) else {
        return false;
    };
    read_map(paths).contains_key(&id)
}

pub fn delete_server_token(paths: &Paths, server_id: &str) -> AppResult<()> {
    let id = safe_id(server_id)?;
    let mut map = read_map(paths);
    if map.remove(&id).is_some() {
        write_map(paths, &map)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn dpapi_roundtrip_stores_and_deletes_server_token() {
        let base = std::env::temp_dir().join(format!("helios-secrets-{}", Uuid::new_v4()));
        let paths = Paths::new(base.clone());
        let id = "srv-1234-test";
        assert!(!has_server_token(&paths, id));
        set_server_token(&paths, id, "exa_secret_token_value").unwrap();
        assert!(has_server_token(&paths, id));
        assert_eq!(
            get_server_token(&paths, id).as_deref(),
            Some("exa_secret_token_value")
        );
        // Raw file on disk must not expose plaintext token on Windows DPAPI
        #[cfg(windows)]
        {
            let raw = std::fs::read(secrets_file(&paths)).unwrap();
            assert!(!String::from_utf8_lossy(&raw).contains("exa_secret_token_value"));
        }
        delete_server_token(&paths, id).unwrap();
        assert!(!has_server_token(&paths, id));
        let _ = std::fs::remove_dir_all(&base);
    }
}
