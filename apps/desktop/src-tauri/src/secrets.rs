//! Local secrets protected with Windows DPAPI in current-user scope
//! (GSI-INTAKE-SPEC §7). Plaintext never touches disk except the intake token
//! inside the owned game configuration, which the game requires.

use std::fs;
use std::path::Path;

#[cfg(windows)]
fn protect(plain: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(
            &input,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            0,
            &mut out,
        )
        .ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(bytes)
    }
}

#[cfg(windows)]
fn unprotect(blob: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: blob.len() as u32,
            pbData: blob.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&input, None, None, None, None, 0, &mut out).ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(bytes)
    }
}

#[cfg(not(windows))]
fn protect(_: &[u8]) -> Option<Vec<u8>> {
    None
}
#[cfg(not(windows))]
fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
    None
}

/// Load a protected secret, creating it from `generate` on first use.
/// Returns None when DPAPI is unavailable (GSI_SECRET_UNAVAILABLE).
pub fn load_or_create(path: &Path, generate: impl FnOnce() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    if let Ok(blob) = fs::read(path) {
        return unprotect(&blob);
    }
    let plain = generate()?;
    let blob = protect(&plain)?;
    crate::atomic::write(path, &blob).ok()?;
    Some(plain)
}

/// Load a protected secret without creating one. `Ok(None)` means that there is no file. An error means
/// that a file is there but could not be read or decrypted now, which does not prove that it is bad.
pub(crate) fn load(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(blob) => unprotect(&blob)
            .map(Some)
            .ok_or_else(|| std::io::ErrorKind::InvalidData.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replace a protected secret (token rotation).
pub fn store(path: &Path, plain: &[u8]) -> Option<()> {
    let blob = protect(plain)?;
    crate::atomic::write(path, &blob).ok()
}

/// Load a provider-specific API key from a caller-owned, provider-scoped path.
/// Provider paths are constructed from the closed analytics provider registry;
/// the renderer never supplies a filesystem path.
pub(crate) fn load_provider_key(path: &Path) -> Option<Vec<u8>> {
    load_or_create(path, || None)
}

/// Store a provider-specific key as a current-user DPAPI blob.
pub(crate) fn store_provider_key(path: &Path, plain: &[u8]) -> Option<()> {
    store(path, plain)
}

pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).ok()?;
    Some(b)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_and_persisted_blob_is_not_plaintext() {
        let dir = std::env::temp_dir().join(format!("kohbor-secret-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.bin");
        let first = load_or_create(&path, || Some(b"plain-secret-value".to_vec())).unwrap();
        let blob = fs::read(&path).unwrap();
        assert!(!blob.windows(5).any(|w| w == b"plain"));
        let again = load_or_create(&path, || panic!("must not regenerate")).unwrap();
        assert_eq!(first, again);
        store(&path, b"rotated-secret-value").unwrap();
        let rotated = load_or_create(&path, || panic!("must not regenerate")).unwrap();
        assert_eq!(rotated, b"rotated-secret-value");
        let _ = fs::remove_dir_all(&dir);
    }
}
