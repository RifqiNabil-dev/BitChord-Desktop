//! Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) secret protection
//! using direct FFI to `crypt32.dll` and `kernel32.dll` without pulling the `windows` crate
//! into `bitchord-core`.
//!
//! Encrypted values are stored using the versioned envelope `dpapi:v1:<hex>`.
//! Any value without that prefix is treated as legacy plaintext and returned as-is
//! on decrypt for backward compatibility.

use crate::error::{CoreError, CoreResult};

/// Versioned envelope prefix for DPAPI-protected values stored in SQLite.
pub const DPAPI_V1_PREFIX: &str = "dpapi:v1:";

/// Returns `true` if `value` already carries the `dpapi:v1:` encrypted envelope prefix.
pub fn is_encrypted(value: &str) -> bool {
    value.starts_with(DPAPI_V1_PREFIX)
}

/// Encrypts `plaintext` with Windows DPAPI (`CurrentUser` scope, UI forbidden) and
/// wraps the ciphertext in `dpapi:v1:<hex>`.
///
/// - Empty strings are returned unchanged (`""`).
/// - Strings already prefixed with `dpapi:v1:` are returned unchanged to avoid double encryption.
/// - On non-Windows targets, returns `plaintext` unchanged.
pub fn encrypt_string(plaintext: &str) -> CoreResult<String> {
    if plaintext.is_empty() || is_encrypted(plaintext) {
        return Ok(plaintext.to_string());
    }

    #[cfg(windows)]
    {
        let ciphertext = windows_dpapi::protect(plaintext.as_bytes())?;
        Ok(format!("{DPAPI_V1_PREFIX}{}", hex::encode(ciphertext)))
    }

    #[cfg(not(windows))]
    {
        Ok(plaintext.to_string())
    }
}

/// Decrypts a `dpapi:v1:<hex>` envelope back into UTF-8 plaintext.
///
/// Values that do not start with `dpapi:v1:` are returned unchanged for backward
/// compatibility with legacy plaintext rows.
pub fn decrypt_string(stored: &str) -> CoreResult<String> {
    let Some(hex_payload) = stored.strip_prefix(DPAPI_V1_PREFIX) else {
        return Ok(stored.to_string());
    };

    #[cfg(windows)]
    {
        let ciphertext = hex::decode(hex_payload).map_err(|e| {
            CoreError::InvalidInput(format!("Invalid hex payload in DPAPI envelope: {e}"))
        })?;
        let plaintext_bytes = windows_dpapi::unprotect(&ciphertext)?;
        String::from_utf8(plaintext_bytes).map_err(|e| {
            CoreError::InvalidInput(format!("DPAPI decrypted payload is not valid UTF-8: {e}"))
        })
    }

    #[cfg(not(windows))]
    {
        let _ = hex_payload;
        Err(CoreError::InvalidInput(
            "Cannot decrypt Windows DPAPI envelope on a non-Windows platform".to_string(),
        ))
    }
}

/// Encrypts an optional secret string (`None` stays `None`).
pub fn encrypt_optional(value: Option<&str>) -> CoreResult<Option<String>> {
    match value {
        None => Ok(None),
        Some(raw) => encrypt_string(raw).map(Some),
    }
}

/// Decrypts an optional secret string (`None` stays `None`).
pub fn decrypt_optional(value: Option<String>) -> CoreResult<Option<String>> {
    match value {
        None => Ok(None),
        Some(stored) => decrypt_string(&stored).map(Some),
    }
}

#[cfg(windows)]
mod windows_dpapi {
    use core::ffi::c_void;
    use std::ptr;

    use crate::error::{CoreError, CoreResult};

    /// `CRYPTPROTECT_UI_FORBIDDEN`: prevents DPAPI from displaying any interactive UI dialog.
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    /// RAII guard ensuring DPAPI-allocated `DATA_BLOB.pbData` buffers are always freed via `LocalFree`.
    struct LocalBlobGuard {
        ptr: *mut u8,
        len: usize,
        zeroize: bool,
    }

    impl Drop for LocalBlobGuard {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                unsafe {
                    if self.zeroize && self.len > 0 {
                        ptr::write_bytes(self.ptr, 0, self.len);
                    }
                    LocalFree(self.ptr as *mut c_void);
                }
            }
        }
    }

    pub(super) fn protect(plaintext: &[u8]) -> CoreResult<Vec<u8>> {
        let cb_data = u32::try_from(plaintext.len()).map_err(|_| {
            CoreError::InvalidInput("Secret exceeds maximum DPAPI input length".to_string())
        })?;
        let data_in = DataBlob {
            cb_data,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptProtectData(
                &data_in,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 {
            let err_code = unsafe { GetLastError() };
            return Err(CoreError::InvalidInput(format!(
                "Windows DPAPI CryptProtectData failed (Win32 error {err_code:#010x})"
            )));
        }

        let len = data_out.cb_data as usize;
        let _guard = LocalBlobGuard {
            ptr: data_out.pb_data,
            len,
            zeroize: false,
        };
        if data_out.pb_data.is_null() || len == 0 {
            return Ok(Vec::new());
        }
        let slice = unsafe { std::slice::from_raw_parts(data_out.pb_data, len) };
        Ok(slice.to_vec())
    }

    pub(super) fn unprotect(ciphertext: &[u8]) -> CoreResult<Vec<u8>> {
        let cb_data = u32::try_from(ciphertext.len()).map_err(|_| {
            CoreError::InvalidInput("Ciphertext exceeds maximum DPAPI input length".to_string())
        })?;
        let data_in = DataBlob {
            cb_data,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &data_in,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 {
            let err_code = unsafe { GetLastError() };
            return Err(CoreError::InvalidInput(format!(
                "Windows DPAPI CryptUnprotectData failed (Win32 error {err_code:#010x})"
            )));
        }

        let len = data_out.cb_data as usize;
        let _guard = LocalBlobGuard {
            ptr: data_out.pb_data,
            len,
            zeroize: true,
        };
        if data_out.pb_data.is_null() || len == 0 {
            return Ok(Vec::new());
        }
        let slice = unsafe { std::slice::from_raw_parts(data_out.pb_data, len) };
        Ok(slice.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let secret = "SID=abc123; SAPISID=xyz789; __Secure-3PAPISID=secret";
        let encrypted = encrypt_string(secret).expect("encrypt_string");

        #[cfg(windows)]
        {
            assert!(encrypted.starts_with(DPAPI_V1_PREFIX));
            assert_ne!(encrypted, secret);
            assert!(!encrypted.contains("SAPISID"));
        }

        let decrypted = decrypt_string(&encrypted).expect("decrypt_string");
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn test_legacy_plaintext_fallback() {
        let legacy = "SID=legacy; SAPISID=plain";
        assert!(!is_encrypted(legacy));
        let decrypted = decrypt_string(legacy).expect("legacy plaintext fallback");
        assert_eq!(decrypted, legacy);
    }

    #[test]
    fn test_empty_and_idempotent_encrypt() {
        assert_eq!(encrypt_string("").unwrap(), "");
        assert_eq!(decrypt_string("").unwrap(), "");

        let once = encrypt_string("my-smb-password").unwrap();
        let twice = encrypt_string(&once).unwrap();
        assert_eq!(once, twice);
        assert_eq!(decrypt_string(&twice).unwrap(), "my-smb-password");
    }

    #[test]
    fn test_invalid_dpapi_envelope_returns_error() {
        #[cfg(windows)]
        {
            assert!(decrypt_string("dpapi:v1:not-valid-hex!!!").is_err());
            assert!(decrypt_string("dpapi:v1:deadbeef").is_err());
        }
    }
}
