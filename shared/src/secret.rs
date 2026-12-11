//! Volatile memory zeroization helpers for passwords, tokens, and TOTP secrets.
//!
//! Uses `std::ptr::write_volatile` followed by a `SeqCst` compiler fence so the
//! optimizer cannot elide scrubbing before deallocation, without adding
//! external crates.
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    ops::Deref,
    sync::atomic::{Ordering, compiler_fence},
};

/// Overwrite every byte of `buf` with zero using volatile stores.
pub fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        // SAFETY: `b` is a valid, aligned mutable reference to a byte inside `buf`.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/// Overwrite the initialized UTF-8 bytes of `s` with zeroes and clear it.
pub fn zeroize_string(s: &mut String) {
    // SAFETY: zero bytes are valid UTF-8, and `s.clear()` sets length to 0 immediately.
    unsafe { zeroize_bytes(s.as_bytes_mut()) };
    s.clear();
}

/// A heap-allocated UTF-8 secret that redacts itself in `Debug` output and
/// zeroizes its buffer on `Drop`.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(transparent)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl Deref for SecretString {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<str> for SecretString {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        zeroize_string(&mut self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeroize_bytes_and_string_scrub_memory() {
        let mut bytes = [0xAAu8; 32];
        zeroize_bytes(&mut bytes);
        assert!(bytes.iter().all(|&b| b == 0));

        let mut text = String::from("super-secret-password");
        let ptr = text.as_ptr();
        let len = text.len();
        zeroize_string(&mut text);
        assert!(text.is_empty());
        // Buffer allocation still lives inside `text`; every previously written byte is 0.
        let raw = unsafe { std::slice::from_raw_parts(ptr, len) };
        assert!(raw.iter().all(|&b| b == 0));
    }

    #[test]
    fn secret_string_redacts_debug_and_roundtrips_json() {
        let s = SecretString::new("top-secret-token");
        assert_eq!(format!("{s:?}"), "[REDACTED]");
        assert_eq!(s.expose(), "top-secret-token");
        let encoded = serde_json::to_string(&s).unwrap();
        assert_eq!(encoded, "\"top-secret-token\"");
        let decoded: SecretString = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.expose(), "top-secret-token");
    }
}
