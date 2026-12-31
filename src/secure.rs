//! Windows cryptography providers only. Report and recovery formats are independent.
//! File v1: magic/version | salt | nonce | GCM tag | ciphertext. The header through
//! the nonce is authenticated. KDF parameters are fixed by the file version.
use crate::locale::tr;
use std::{
    ffi::c_void,
    mem::size_of,
    ptr::{null, null_mut},
};

type Result<T> = std::result::Result<T, String>;
type Handle = *mut c_void;
const MAGIC: &[u8; 8] = b"ICRAFT\x01E";
const SALT: usize = 16;
const NONCE: usize = 12;
const TAG: usize = 16;
const AAD: usize = MAGIC.len() + SALT + NONCE;
const PREFIX: usize = AAD + TAG;
const ITERATIONS: u64 = 600_000;
fn crypto_error() -> &'static str {
    tr(
        "Windows konnte den Bericht nicht verschlüsseln oder entschlüsseln.",
        "Windows could not encrypt or decrypt the report.",
    )
}
fn invalid_report() -> &'static str {
    tr(
        "Das Kennwort ist falsch oder die Berichtsdatei ist beschädigt.",
        "The password is incorrect or the report has been damaged.",
    )
}

// BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, version 1 (Windows SDK bcrypt.h).
#[repr(C)]
struct AuthInfo {
    size: u32,
    version: u32,
    nonce: *const u8,
    nonce_len: u32,
    aad: *const u8,
    aad_len: u32,
    tag: *mut u8,
    tag_len: u32,
    mac: *mut u8,
    mac_len: u32,
    processed_aad: u32,
    processed_data: u64,
    flags: u32,
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(
        h: *mut Handle,
        name: *const u16,
        provider: *const u16,
        flags: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(h: Handle, flags: u32) -> i32;
    fn BCryptGenRandom(h: Handle, output: *mut u8, size: u32, flags: u32) -> i32;
    fn BCryptSetProperty(
        h: Handle,
        name: *const u16,
        input: *const u16,
        size: u32,
        flags: u32,
    ) -> i32;
    fn BCryptDeriveKeyPBKDF2(
        h: Handle,
        pw: *const u8,
        pw_len: u32,
        salt: *const u8,
        salt_len: u32,
        rounds: u64,
        out: *mut u8,
        len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptGenerateSymmetricKey(
        h: Handle,
        key: *mut Handle,
        obj: *mut u8,
        obj_len: u32,
        secret: *const u8,
        len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroyKey(key: Handle) -> i32;
    fn BCryptEncrypt(
        key: Handle,
        input: *const u8,
        len: u32,
        info: *mut AuthInfo,
        iv: *mut u8,
        iv_len: u32,
        out: *mut u8,
        capacity: u32,
        written: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptDecrypt(
        key: Handle,
        input: *const u8,
        len: u32,
        info: *mut AuthInfo,
        iv: *mut u8,
        iv_len: u32,
        out: *mut u8,
        capacity: u32,
        written: *mut u32,
        flags: u32,
    ) -> i32;
}

fn check(status: i32) -> Result<()> {
    if status < 0 {
        Err(crypto_error().into())
    } else {
        Ok(())
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Provider(Handle);
impl Provider {
    fn new(name: &str, flags: u32) -> Result<Self> {
        let mut h = null_mut();
        // The provider copies the NUL-terminated algorithm name during this call.
        check(unsafe { BCryptOpenAlgorithmProvider(&mut h, wide(name).as_ptr(), null(), flags) })?;
        Ok(Self(h))
    }
}
impl Drop for Provider {
    fn drop(&mut self) {
        unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
    }
}

struct Key(Handle);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { BCryptDestroyKey(self.0) };
    }
}

pub(crate) fn wipe(bytes: &mut [u8]) {
    for b in bytes {
        // Keep the writes even when this is the last use of the buffer.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

fn key(aes: &Provider, password: &str, salt: &[u8]) -> Result<Key> {
    if password.is_empty() || password.len() > u32::MAX as usize {
        return Err(tr("Bitte ein Kennwort eingeben.", "Enter a password.").into());
    }
    let hmac = Provider::new("SHA256", 8)?; // BCRYPT_ALG_HANDLE_HMAC_FLAG
    let mut secret = [0u8; 32];
    let mut handle = null_mut();
    // The secret remains in this one allocation. CNG allocates and owns the key
    // object and releases its storage in BCryptDestroyKey.
    let result = check(unsafe {
        BCryptDeriveKeyPBKDF2(
            hmac.0,
            password.as_ptr(),
            password.len() as u32,
            salt.as_ptr(),
            salt.len() as u32,
            ITERATIONS,
            secret.as_mut_ptr(),
            secret.len() as u32,
            0,
        )
    })
    .and_then(|_| {
        check(unsafe {
            BCryptGenerateSymmetricKey(
                aes.0,
                &mut handle,
                null_mut(),
                0,
                secret.as_ptr(),
                secret.len() as u32,
                0,
            )
        })
    });
    wipe(&mut secret);
    result.map(|_| Key(handle))
}

fn crypt(
    input: &[u8],
    password: &str,
    header: &[u8],
    tag: &mut [u8; TAG],
    output: &mut [u8],
    seal: bool,
) -> Result<()> {
    let len = u32::try_from(input.len()).map_err(|_| crypto_error())?;
    assert_eq!(input.len(), output.len());
    assert_eq!(header.len(), AAD);
    let aes = Provider::new("AES", 0)?;
    let mode = wide("ChainingModeGCM");
    check(unsafe {
        BCryptSetProperty(
            aes.0,
            wide("ChainingMode").as_ptr(),
            mode.as_ptr(),
            (mode.len() * 2) as u32,
            0,
        )
    })?;
    let key = key(&aes, password, &header[MAGIC.len()..AAD - NONCE])?;
    let mut info = AuthInfo {
        size: size_of::<AuthInfo>() as u32,
        version: 1,
        nonce: header[AAD - NONCE..].as_ptr(),
        nonce_len: NONCE as u32,
        aad: header.as_ptr(),
        aad_len: AAD as u32,
        tag: tag.as_mut_ptr(),
        tag_len: TAG as u32,
        mac: null_mut(),
        mac_len: 0,
        processed_aad: 0,
        processed_data: 0,
        flags: 0,
    };
    let mut written = 0;
    let operation = if seal { BCryptEncrypt } else { BCryptDecrypt };
    // Single synchronized operation. Every slice and its backing storage remains
    // live and distinct, including the mutable tag and authenticated header.
    let status = unsafe {
        operation(
            key.0,
            input.as_ptr(),
            len,
            &mut info,
            null_mut(),
            0,
            output.as_mut_ptr(),
            len,
            &mut written,
            0,
        )
    };
    if status < 0 || written != len {
        wipe(output);
        return Err(if seal {
            crypto_error()
        } else {
            invalid_report()
        }
        .into());
    }
    Ok(())
}

pub fn encrypted(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

pub fn encrypt(plaintext: &[u8], password: &str) -> Result<Vec<u8>> {
    let mut data = vec![0; plaintext.len().checked_add(PREFIX).ok_or(crypto_error())?];
    let (header, body) = data.split_at_mut(AAD);
    header[..MAGIC.len()].copy_from_slice(MAGIC);
    let random = &mut header[MAGIC.len()..];
    // BCRYPT_USE_SYSTEM_PREFERRED_RNG, fresh salt and nonce for every save.
    check(unsafe { BCryptGenRandom(null_mut(), random.as_mut_ptr(), random.len() as u32, 2) })?;
    let (tag, output) = body.split_at_mut(TAG);
    crypt(
        plaintext,
        password,
        header,
        tag.try_into().unwrap(),
        output,
        true,
    )?;
    Ok(data)
}

pub fn decrypt(bytes: &[u8], password: &str) -> Result<Vec<u8>> {
    if !encrypted(bytes) || bytes.len() < PREFIX {
        return Err(invalid_report().into());
    }
    let (header, body) = bytes.split_at(AAD);
    let mut tag = body[..TAG].try_into().unwrap();
    let mut output = vec![0; body.len() - TAG];
    crypt(&body[TAG..], password, header, &mut tag, &mut output, false)?;
    Ok(output)
}

// DPAPI, intentionally scoped to the current Windows user. Recovery snapshots
// are independent from password-based reports and cannot substitute for them.
#[repr(C)]
struct Blob {
    len: u32,
    data: *mut u8,
}
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: Handle,
        prompt: Handle,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: Handle,
        prompt: Handle,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(handle: Handle) -> Handle;
}

fn dpapi(bytes: &[u8], seal: bool, purpose: &[u8]) -> Result<Vec<u8>> {
    fn recovery_error() -> &'static str {
        tr("Windows konnte die Wiederherstellungsdaten in diesem Benutzerprofil nicht verarbeiten.", "Windows could not process the recovery data in this user profile.")
    }
    const NO_UI: u32 = 1;
    let blob = |b: &[u8]| Blob {
        len: b.len() as u32,
        data: b.as_ptr().cast_mut(),
    };
    if bytes.len() > u32::MAX as usize {
        return Err(recovery_error().into());
    }
    let input = blob(bytes);
    let entropy = blob(purpose);
    let mut out = Blob {
        len: 0,
        data: null_mut(),
    };
    // Windows reads the input blobs, allocates the result using LocalAlloc, and
    // receives no prompt/description pointer. No machine-wide or online scope.
    let ok = unsafe {
        if seal {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null_mut(),
                null_mut(),
                NO_UI,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null_mut(),
                null_mut(),
                NO_UI,
                &mut out,
            )
        }
    };
    if ok == 0 || out.data.is_null() {
        return Err(recovery_error().into());
    }
    let buffer = unsafe { std::slice::from_raw_parts_mut(out.data, out.len as usize) };
    let data = buffer.to_vec();
    if !seal {
        wipe(buffer);
    }
    unsafe { LocalFree(out.data.cast()) };
    Ok(data)
}

pub fn profile(bytes: &[u8], seal: bool) -> Result<Vec<u8>> {
    dpapi(bytes, seal, b"InsightCraft/Connections/v1")
}
pub fn protect(bytes: &[u8]) -> Result<Vec<u8>> {
    dpapi(bytes, true, b"InsightCraft/Recovery/v1")
}
pub fn unprotect(bytes: &[u8]) -> Result<Vec<u8>> {
    dpapi(bytes, false, b"InsightCraft/Recovery/v1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_format_is_compatible_with_dotnet() {
        // Generated independently with .NET Rfc2898DeriveBytes.Pbkdf2
        // (UTF-8, SHA-256) and AesGcm.Encrypt, including the header as AAD.
        // Fixed salt and nonce are used only in this static test fixture.
        let report = [
            73, 67, 82, 65, 70, 84, 1, 69, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
            31, 32, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 229, 185, 134, 250,
            169, 150, 19, 27, 73, 70, 192, 225, 177, 86, 249, 73, 145, 7, 197, 139,
        ];
        assert_eq!(decrypt(&report, "Test report 1.1 ❄").unwrap(), b"Test");
    }

    #[test]
    fn protected_report_round_trip_and_integrity() {
        let plain = "Rechnungen 2026 · März 🧾".as_bytes();
        let pw = "Test · ÄÖÜ 🔑";
        let a = encrypt(plain, pw).unwrap();
        let b = encrypt(plain, pw).unwrap();
        assert_ne!(&a[MAGIC.len()..AAD], &b[MAGIC.len()..AAD]);
        assert_eq!(a.len(), plain.len() + PREFIX);
        assert!(encrypted(&a));
        assert!(!a.windows(plain.len()).any(|s| s == plain));
        assert_eq!(decrypt(&a, pw).unwrap(), plain);
        assert!(decrypt(&a, "anderes Kennwort").is_err());
        for pos in [MAGIC.len(), AAD - 1, AAD, PREFIX] {
            let mut changed = a.clone();
            changed[pos] ^= 0x40;
            assert!(decrypt(&changed, pw).is_err());
        }
    }

    #[test]
    fn incomplete_headers_and_empty_passwords_rejected() {
        assert!(!encrypted(b"{}"));
        assert!(encrypt(b"{}", "").is_err());
        assert!(decrypt(&[0; PREFIX], "").is_err());
        let mut incomplete = [0; PREFIX - 1];
        incomplete[..MAGIC.len()].copy_from_slice(MAGIC);
        for n in 0..PREFIX {
            assert!(decrypt(&incomplete[..n], "test").is_err());
        }
    }

    #[test]
    fn dpapi_recovers_local_snapshot() {
        let text = b"Testbericht mit unveroeffentlichten Entwurfsdaten";
        let mut protected = protect(text).unwrap();
        assert_ne!(protected, text);
        assert_eq!(unprotect(&protected).unwrap(), text);
        protected.truncate(protected.len() / 2);
        assert!(unprotect(&protected).is_err());
    }
}
