//! The user's Gemini API key.
//!
//! The key is kept in Windows Credential Manager, the same protected store
//! Windows uses for saved passwords. It is encrypted with the user's Windows
//! login and never written to a plain file, a log, the settings file or the
//! installer.
//!
//! The key only ever travels in one direction: the page hands it over once
//! when the user types it in, and from then on this app reads it only here,
//! to put it on a request to Google. No command returns it to the page.
//!
//! Limits of this protection: Credential Manager keeps the key away from
//! other Windows users and out of plain files, but another program already
//! running as the same user can ask Windows for it.

/// Name of the entry in Credential Manager. Development builds use their own
/// entry so testing can never overwrite or delete a real key.
const TARGET: &str = if cfg!(debug_assertions) {
    "BaymaxDesktopPet/gemini-api-key (development)"
} else {
    "BaymaxDesktopPet/gemini-api-key"
};

const MIN_KEY_LENGTH: usize = 20;
const MAX_KEY_LENGTH: usize = 256;

/// True if the text could be an API key: a single run of printable ASCII of a
/// sensible length. This is what stops stray whitespace, line breaks or a
/// pasted paragraph from being stored and later sent as a header.
pub fn is_plausible_key(key: &str) -> bool {
    (MIN_KEY_LENGTH..=MAX_KEY_LENGTH).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}

/// Saves the key, replacing any earlier one. Returns false if it could not be saved.
pub fn store(key: &str) -> bool {
    is_plausible_key(key) && platform::write(TARGET, key.as_bytes())
}

/// Reads the saved key, if there is one and it still looks like a key.
pub fn load() -> Option<String> {
    let bytes = platform::read(TARGET)?;
    let key = String::from_utf8(bytes).ok()?;
    is_plausible_key(&key).then_some(key)
}

pub fn exists() -> bool {
    load().is_some()
}

/// Removes the saved key. Returns true if there is no key afterwards.
pub fn delete() -> bool {
    platform::delete(TARGET);
    platform::read(TARGET).is_none()
}

#[cfg(windows)]
mod platform {
    use std::ptr;

    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn write(target: &str, secret: &[u8]) -> bool {
        let Ok(size) = u32::try_from(secret.len()) else {
            return false;
        };
        let mut target = wide(target);
        let mut user = wide("Gemini API key");
        let mut blob = secret.to_vec();

        // SAFETY: an all-zero CREDENTIALW is valid (null pointers, zero counts).
        let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
        credential.Type = CRED_TYPE_GENERIC;
        credential.TargetName = target.as_mut_ptr();
        credential.UserName = user.as_mut_ptr();
        credential.CredentialBlobSize = size;
        credential.CredentialBlob = blob.as_mut_ptr();
        // Stays on this PC for this Windows user; it does not roam to other PCs.
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE;

        // SAFETY: every pointer in `credential` points at a buffer that lives
        // until after the call, and the strings are null-terminated.
        let saved = unsafe { CredWriteW(&credential, 0) } != 0;
        blob.fill(0);
        saved
    }

    pub fn read(target: &str) -> Option<Vec<u8>> {
        let target = wide(target);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();

        // SAFETY: `target` is null-terminated and `credential` is a valid
        // place for Windows to store the pointer it allocates.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
            return None;
        }
        if credential.is_null() {
            return None;
        }

        // SAFETY: the call succeeded, so `credential` points at a CREDENTIALW
        // whose blob pointer and size describe one valid buffer. It is copied
        // out before the memory is handed back with CredFree.
        let secret = unsafe {
            let entry = &*credential;
            let bytes = if entry.CredentialBlob.is_null() || entry.CredentialBlobSize == 0 {
                None
            } else {
                Some(
                    std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize)
                        .to_vec(),
                )
            };
            CredFree(credential.cast());
            bytes
        };
        secret
    }

    pub fn delete(target: &str) {
        let target = wide(target);
        // SAFETY: `target` is a null-terminated UTF-16 string.
        unsafe {
            CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    // The pet is a Windows app. On other systems the assistant simply cannot
    // be switched on, rather than falling back to a less safe place.
    pub fn write(_target: &str, _secret: &[u8]) -> bool {
        false
    }
    pub fn read(_target: &str) -> Option<Vec<u8>> {
        None
    }
    pub fn delete(_target: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_key_shaped_text() {
        // Deliberately not shaped like a real Google key, so secret scanners
        // on code-hosting sites do not raise a false alarm.
        assert!(is_plausible_key("example-only_not-a-real-key_0000000000"));
        assert!(is_plausible_key(&"k".repeat(MIN_KEY_LENGTH)));
        assert!(is_plausible_key(&"k".repeat(MAX_KEY_LENGTH)));
    }

    #[test]
    fn refuses_anything_else() {
        assert!(!is_plausible_key(""));
        assert!(!is_plausible_key("short"));
        assert!(!is_plausible_key(&"k".repeat(MAX_KEY_LENGTH + 1)));
        assert!(!is_plausible_key("has a space in it, which no key has"));
        assert!(!is_plausible_key("line\nbreak-would-split-the-header-0000"));
        assert!(!is_plausible_key("carriage\rreturn-would-split-the-header"));
        assert!(!is_plausible_key("tab\tinside-the-key-000000000000000000"));
        assert!(!is_plausible_key("nön-ascii-characters-000000000000000000"));
        assert!(!is_plausible_key("null\0byte-inside-000000000000000000000"));
    }
}
