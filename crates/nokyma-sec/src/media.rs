//! Standard RFC 4648 Base64 encoding/decoding and strict raster magic-byte sniffing.

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `input` into standard RFC 4648 Base64 with `=` padding.
pub fn base64_encode(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes standard RFC 4648 Base64 (ignoring ASCII whitespace `\r`, `\n`, `\t`, `' '`).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if !cleaned.len().is_multiple_of(4) {
        return Err("Invalid Base64 length (must be a multiple of 4)".into());
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    let total_groups = cleaned.len() / 4;
    for (g_idx, group) in cleaned.as_chunks::<4>().0.iter().enumerate() {
        let is_last = g_idx + 1 == total_groups;
        let pad_count = if group[3] == b'=' {
            if !is_last {
                return Err("Invalid Base64 padding '=' in non-terminal quartet".into());
            }
            if group[2] == b'=' { 2 } else { 1 }
        } else {
            0
        };
        if group[0] == b'=' || group[1] == b'=' || (group[2] == b'=' && group[3] != b'=') {
            return Err("Invalid Base64 padding placement".into());
        }

        let v0 = b64_val(group[0]).ok_or("Invalid Base64 character")?;
        let v1 = b64_val(group[1]).ok_or("Invalid Base64 character")?;
        let v2 = if pad_count == 2 {
            0
        } else {
            b64_val(group[2]).ok_or("Invalid Base64 character")?
        };
        let v3 = if pad_count >= 1 {
            0
        } else {
            b64_val(group[3]).ok_or("Invalid Base64 character")?
        };

        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xFF) as u8);
        if pad_count < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad_count == 0 {
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Inspects raw decoded bytes and returns the canonical MIME type ONLY for safe raster formats:
/// - `image/jpeg` (`FF D8 FF`)
/// - `image/png` (`89 50 4E 47 0D 0A 1A 0A`)
/// - `image/webp` (`RIFF....WEBP`)
///
/// Active/scriptable formats (`image/svg+xml`, HTML, PDF, executables) return `None`.
pub fn sniff_safe_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some("image/jpeg");
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}
