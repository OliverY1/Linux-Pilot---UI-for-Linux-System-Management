//! Native RFC 6238 TOTP (HMAC-SHA1, 30-second step, 6 digits) and single-use
//! recovery code helpers implemented with zero additional Rust crates.
use subtle::ConstantTimeEq;

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const RECOVERY_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
pub const TOTP_PERIOD_SECONDS: u64 = 30;
pub const RECOVERY_CODE_COUNT: usize = 8;

/// RFC 3174 SHA-1 digest used solely for RFC 6238 / RFC 4226 TOTP compatibility
/// with standard authenticator apps. Never used for password or session hashing.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

/// RFC 2104 HMAC-SHA1.
fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    let mut block_key = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha1(key);
        block_key[..20].copy_from_slice(&hashed);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }

    let mut ipad = Vec::with_capacity(64 + message.len());
    let mut opad = Vec::with_capacity(64 + 20);
    for &b in &block_key {
        ipad.push(b ^ 0x36);
        opad.push(b ^ 0x5c);
    }
    ipad.extend_from_slice(message);
    let inner = sha1(&ipad);
    opad.extend_from_slice(&inner);
    let mac = sha1(&opad);
    linuxpilot_shared::secret::zeroize_bytes(&mut block_key);
    linuxpilot_shared::secret::zeroize_bytes(&mut ipad);
    linuxpilot_shared::secret::zeroize_bytes(&mut opad);
    mac
}

/// Canonical unpadded RFC 4648 Base32 encoding.
pub fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits: u8 = 0;
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((buffer >> bits) & 0x1f) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits > 0 {
        let idx = ((buffer << (5 - bits)) & 0x1f) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }
    out
}

/// Case-insensitive RFC 4648 Base32 decoding (ignores whitespace and `=`).
pub fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits: u8 = 0;
    for ch in input.bytes() {
        if ch.is_ascii_whitespace() || ch == b'=' {
            continue;
        }
        let val = match ch.to_ascii_uppercase() {
            b'A'..=b'Z' => ch.to_ascii_uppercase() - b'A',
            b'2'..=b'7' => ch - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u32::from(val);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

/// Generate a fresh 160-bit Base32 TOTP secret using OS CSPRNG.
pub fn generate_secret() -> String {
    let mut raw = [0u8; 20];
    getrandom::fill(&mut raw).expect("the operating system random number generator failed");
    let encoded = base32_encode(&raw);
    linuxpilot_shared::secret::zeroize_bytes(&mut raw);
    encoded
}

/// Compute the 6-digit RFC 6238 TOTP value for a specific 30-second time step.
pub fn totp_for_step(secret: &[u8], step: u64) -> String {
    let digest = hmac_sha1(secret, &step.to_be_bytes());
    let offset = (digest[19] & 0x0f) as usize;
    let bin = (u32::from(digest[offset] & 0x7f) << 24)
        | (u32::from(digest[offset + 1]) << 16)
        | (u32::from(digest[offset + 2]) << 8)
        | u32::from(digest[offset + 3]);
    format!("{:06}", bin % 1_000_000)
}

/// Compute the 6-digit RFC 6238 TOTP code at `unix_secs`.
pub fn totp_at(secret_b32: &str, unix_secs: u64) -> Option<String> {
    let mut secret = base32_decode(secret_b32)?;
    if secret.is_empty() {
        return None;
    }
    let code = totp_for_step(&secret, unix_secs / TOTP_PERIOD_SECONDS);
    linuxpilot_shared::secret::zeroize_bytes(&mut secret);
    Some(code)
}

/// Verify a 6-digit TOTP code allowing ±1 time step (30s) clock skew and
/// rejecting any step at or before `last_used_step` to prevent replay.
pub fn verify_totp(
    secret_b32: &str,
    code: &str,
    unix_secs: u64,
    last_used_step: Option<i64>,
) -> Option<i64> {
    let clean: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if clean.len() != 6 || !clean.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut secret = base32_decode(secret_b32)?;
    if secret.is_empty() {
        return None;
    }
    let current_step = (unix_secs / TOTP_PERIOD_SECONDS) as i64;
    let mut matched: Option<i64> = None;
    for delta in [-1i64, 0, 1] {
        let candidate_step = current_step + delta;
        if candidate_step < 0 {
            continue;
        }
        let expected = totp_for_step(&secret, candidate_step as u64);
        let eq: bool = expected.as_bytes().ct_eq(clean.as_bytes()).into();
        if eq && matched.is_none() {
            matched = Some(candidate_step);
        }
    }
    linuxpilot_shared::secret::zeroize_bytes(&mut secret);
    match (matched, last_used_step) {
        (Some(step), Some(last)) if step <= last => None,
        (Some(step), _) => Some(step),
        (None, _) => None,
    }
}

/// Build an `otpauth://` provisioning URI for standard authenticator apps.
pub fn otpauth_uri(username: &str, secret_b32: &str) -> String {
    format!(
        "otpauth://totp/LinuxPilot:{username}?secret={secret_b32}&issuer=LinuxPilot&algorithm=SHA1&digits=6&period=30"
    )
}

/// Generate `RECOVERY_CODE_COUNT` single-use recovery codes (`XXXX-XXXX`).
pub fn generate_recovery_codes() -> Vec<String> {
    let mut codes = Vec::with_capacity(RECOVERY_CODE_COUNT);
    let mut rand_bytes = [0u8; 8];
    for _ in 0..RECOVERY_CODE_COUNT {
        getrandom::fill(&mut rand_bytes)
            .expect("the operating system random number generator failed");
        let mut s = String::with_capacity(9);
        for (i, &b) in rand_bytes.iter().enumerate() {
            if i == 4 {
                s.push('-');
            }
            s.push(RECOVERY_ALPHABET[(b & 0x1f) as usize] as char);
        }
        codes.push(s);
    }
    codes
}

/// Canonicalize a user-entered recovery code by stripping `-`/whitespace and uppercasing.
pub fn normalize_recovery_code(input: &str) -> String {
    input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_rfc6238_sha1_test_vectors() {
        // RFC 6238 Appendix B SHA-1 secret: ASCII "12345678901234567890"
        let secret_b32 = base32_encode(b"12345678901234567890");
        assert_eq!(secret_b32, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32_decode(&secret_b32).unwrap(), b"12345678901234567890");

        // Official RFC 6238 SHA-1 test vectors (mod 10^6 of 8-digit vectors).
        let vectors = [
            (59u64, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
        ];
        for (ts, expected) in vectors {
            assert_eq!(totp_at(&secret_b32, ts).unwrap(), expected, "ts={ts}");
        }
    }

    #[test]
    fn enforces_skew_window_and_replay_protection() {
        let secret = generate_secret();
        let uri = otpauth_uri("alice", &secret);
        assert!(uri.starts_with("otpauth://totp/LinuxPilot:alice?secret="));

        let ts = 1_700_000_000u64;
        let current_step = (ts / 30) as i64;
        let prev_code = totp_at(&secret, ts - 30).unwrap();
        let cur_code = totp_at(&secret, ts).unwrap();
        let next_code = totp_at(&secret, ts + 30).unwrap();
        let stale_code = totp_at(&secret, ts - 60).unwrap();

        assert_eq!(
            verify_totp(&secret, &prev_code, ts, None),
            Some(current_step - 1)
        );
        assert_eq!(
            verify_totp(&secret, &cur_code, ts, None),
            Some(current_step)
        );
        assert_eq!(
            verify_totp(&secret, &next_code, ts, None),
            Some(current_step + 1)
        );
        assert_eq!(verify_totp(&secret, &stale_code, ts, None), None);

        // Replay of the same or earlier step is rejected.
        assert_eq!(
            verify_totp(&secret, &cur_code, ts, Some(current_step)),
            None
        );
        assert_eq!(
            verify_totp(&secret, &prev_code, ts, Some(current_step)),
            None
        );
        assert_eq!(
            verify_totp(&secret, &next_code, ts, Some(current_step)),
            Some(current_step + 1)
        );
    }

    #[test]
    fn generates_and_normalizes_recovery_codes() {
        let codes = generate_recovery_codes();
        assert_eq!(codes.len(), RECOVERY_CODE_COUNT);
        for c in &codes {
            assert_eq!(c.len(), 9);
            assert_eq!(c.as_bytes()[4], b'-');
            let norm = normalize_recovery_code(&format!(" {} ", c.to_lowercase()));
            assert_eq!(norm.len(), 8);
            assert!(!norm.contains('-'));
        }
    }
}
