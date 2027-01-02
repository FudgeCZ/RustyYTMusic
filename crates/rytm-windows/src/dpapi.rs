use anyhow::{Context, Result, bail};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// RAII guard guaranteeing Win32 `LocalFree` runs on happy, error, and panic paths.
struct LocalFreeGuard(*mut core::ffi::c_void);

impl Drop for LocalFreeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
            self.0 = core::ptr::null_mut();
        }
    }
}

/// Encrypts `plaintext` for the current Windows user via DPAPI (`CryptProtectData`).
pub fn dpapi_encrypt(plaintext: &[u8]) -> Result<Vec<u8>> {
    let cb_data = u32::try_from(plaintext.len())
        .context("DPAPI plaintext exceeds u32::MAX bytes")?;
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: cb_data,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();

    unsafe {
        let res = CryptProtectData(
            &mut input,
            windows_core::w!("RustyYTMusic Session"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        );
        let _guard = LocalFreeGuard(output.pbData as *mut core::ffi::c_void);
        res.context("CryptProtectData failed")?;

        if output.pbData.is_null() {
            if output.cbData == 0 {
                return Ok(Vec::new());
            }
            bail!("CryptProtectData returned null buffer with non-zero length");
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        Ok(slice.to_vec())
    }
}

/// Decrypts DPAPI ciphertext back to bytes (`CryptUnprotectData`).
pub fn dpapi_decrypt(ciphertext: &[u8]) -> Result<Vec<u8>> {
    if ciphertext.is_empty() {
        bail!("Cannot decrypt empty DPAPI ciphertext");
    }
    let cb_data = u32::try_from(ciphertext.len())
        .context("DPAPI ciphertext exceeds u32::MAX bytes")?;
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: cb_data,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();

    unsafe {
        let res = CryptUnprotectData(
            &mut input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        );
        let _guard = LocalFreeGuard(output.pbData as *mut core::ffi::c_void);
        res.context("Failed to decrypt session cookie: corrupt or invalid DPAPI ciphertext")?;

        if output.pbData.is_null() {
            if output.cbData == 0 {
                return Ok(Vec::new());
            }
            bail!("CryptUnprotectData returned null buffer with non-zero length");
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        Ok(slice.to_vec())
    }
}

pub fn save_encrypted_cookie(path: &Path, cookie: &str) -> Result<()> {
    let encrypted = dpapi_encrypt(cookie.as_bytes())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = path.with_extension(format!("tmp.{}.{seq}", std::process::id()));
    if let Err(e) = std::fs::write(&tmp_path, encrypted) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.into());
    }
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.into());
    }
    Ok(())
}

pub fn load_encrypted_cookie(path: &Path) -> Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let plain = dpapi_decrypt(&bytes)?;
    let s = String::from_utf8(plain).context("Decrypted cookie is not valid UTF-8")?;
    Ok(if s.trim().is_empty() { None } else { Some(s) })
}

pub fn delete_encrypted_cookie(path: &Path) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_works() {
        let secret = b"SID=example_test; SAPISID=secret_value_123";
        let enc = dpapi_encrypt(secret).unwrap();
        assert_ne!(enc.as_slice(), secret);
        let dec = dpapi_decrypt(&enc).unwrap();
        assert_eq!(dec.as_slice(), secret);
    }

    #[test]
    fn dpapi_rejects_corrupt_ciphertext() {
        assert!(dpapi_decrypt(&[]).is_err());
        let err = dpapi_decrypt(b"not-valid-dpapi-blob").unwrap_err();
        assert!(err.to_string().contains("corrupt or invalid DPAPI ciphertext"));
    }
}
