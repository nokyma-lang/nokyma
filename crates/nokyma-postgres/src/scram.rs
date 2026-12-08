use nokyma_sec::{hmac_sha256_bytes, sha256_bytes};

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return Err("Base64 inválido: longitud no múltiplo de 4".into());
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let mut vals = [0u32; 4];
        let mut pad = 0usize;
        for (i, &c) in chunk.iter().enumerate() {
            if c == b'=' {
                pad += 1;
                vals[i] = 0;
            } else {
                vals[i] = decode_b64_char(c)?;
            }
        }
        let triple = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        out.push(((triple >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if pad < 1 {
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

fn decode_b64_char(c: u8) -> Result<u32, String> {
    match c {
        b'A'..=b'Z' => Ok((c - b'A') as u32),
        b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
        b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(format!("Carácter Base64 inválido: '{}'", c as char)),
    }
}

pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut salt_block = Vec::with_capacity(salt.len() + 4);
    salt_block.extend_from_slice(salt);
    salt_block.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256_bytes(password, &salt_block);
    let mut result = u;
    for _ in 1..iterations {
        u = hmac_sha256_bytes(password, &u);
        for (r, &b) in result.iter_mut().zip(u.iter()) {
            *r ^= b;
        }
    }
    result
}

pub struct ScramClient {
    client_first_bare: String,
}

impl ScramClient {
    pub fn new_initial(user: &str, nonce: &str) -> (Self, Vec<u8>) {
        let escaped_user = user.replace('=', "=3D").replace(',', "=2C");
        let bare = format!("n={},r={}", escaped_user, nonce);
        let full = format!("n,,{}", bare);
        (
            Self {
                client_first_bare: bare,
            },
            full.into_bytes(),
        )
    }

    pub fn process_server_first(
        &self,
        password: &str,
        client_nonce: &str,
        server_first: &str,
    ) -> Result<(String, String), String> {
        let mut full_nonce: Option<&str> = None;
        let mut salt_b64: Option<&str> = None;
        let mut iterations: Option<u32> = None;

        for part in server_first.split(',') {
            if let Some(r) = part.strip_prefix("r=") {
                full_nonce = Some(r);
            } else if let Some(s) = part.strip_prefix("s=") {
                salt_b64 = Some(s);
            } else if let Some(i) = part.strip_prefix("i=") {
                iterations = i.parse::<u32>().ok();
            }
        }

        let r_val = full_nonce.ok_or("SCRAM-SHA-256: falta atributo 'r=' del servidor")?;
        if !r_val.starts_with(client_nonce) {
            return Err(
                "SCRAM-SHA-256: el nonce del servidor no coincide con el del cliente".into(),
            );
        }
        let salt = base64_decode(salt_b64.ok_or("SCRAM-SHA-256: falta atributo 's='")?)?;
        let iter_count = iterations.ok_or("SCRAM-SHA-256: atributo 'i=' inválido")?;

        let salted_pw = pbkdf2_hmac_sha256(password.as_bytes(), &salt, iter_count);
        let client_key = hmac_sha256_bytes(&salted_pw, b"Client Key");
        let stored_key = sha256_bytes(&client_key);
        let server_key = hmac_sha256_bytes(&salted_pw, b"Server Key");

        let client_final_without_proof = format!("c=biws,r={}", r_val);
        let auth_msg = format!(
            "{},{},{}",
            self.client_first_bare, server_first, client_final_without_proof
        );

        let client_sig = hmac_sha256_bytes(&stored_key, auth_msg.as_bytes());
        let mut client_proof = [0u8; 32];
        for i in 0..32 {
            client_proof[i] = client_key[i] ^ client_sig[i];
        }
        let server_sig = hmac_sha256_bytes(&server_key, auth_msg.as_bytes());

        let final_msg = format!(
            "{},p={}",
            client_final_without_proof,
            base64_encode(&client_proof)
        );
        Ok((final_msg, base64_encode(&server_sig)))
    }
}
