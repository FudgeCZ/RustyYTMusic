use anyhow::{Context, Result};
use std::path::Path;
use windows::Win32::Foundation::LocalFree;
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

/// Encrypts `plaintext` for the current Windows user via DPAPI (`CryptProtectData`).
pub fn dpapi_encrypt(plaintext: &[u8]) -> Result<Vec<u8>> {
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptProtectData(
            &mut input,
            windows_core::w!("RustyYTMusic Session"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .context("CryptProtectData failed")?;

        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let encrypted = slice.to_vec();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(output.pbData as _)));
        Ok(encrypted)
    }
}

/// Decrypts DPAPI ciphertext back to bytes (`CryptUnprotectData`).
pub fn dpapi_decrypt(ciphertext: &[u8]) -> Result<Vec<u8>> {
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptUnprotectData(
            &mut input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .context("CryptUnprotectData failed")?;

        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let decrypted = slice.to_vec();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(output.pbData as _)));
        Ok(decrypted)
    }
}

pub fn save_encrypted_cookie(path: &Path, cookie: &str) -> Result<()> {
    let encrypted = dpapi_encrypt(cookie.as_bytes())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension(format!("tmp.{}", std::process::id()));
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
}
