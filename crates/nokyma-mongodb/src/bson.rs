use nokyma_json::JsonVal;
use nokyma_sec::bytes_to_hex;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub enum BsonVal {
    Double(f64),
    Str(String),
    Doc(Vec<(String, BsonVal)>),
    Arr(Vec<BsonVal>),
    Binary(Vec<u8>),
    Bool(bool),
    Null,
    Int32(i32),
    Int64(i64),
}

pub fn json_to_bson(val: &JsonVal) -> BsonVal {
    match val {
        JsonVal::Null => BsonVal::Null,
        JsonVal::Bool(b) => BsonVal::Bool(*b),
        JsonVal::Num(n) => {
            if n.fract() == 0.0 && *n >= (i32::MIN as f64) && *n <= (i32::MAX as f64) {
                BsonVal::Int32(*n as i32)
            } else if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                BsonVal::Int64(*n as i64)
            } else {
                BsonVal::Double(*n)
            }
        }
        JsonVal::Str(s) => BsonVal::Str(s.clone()),
        JsonVal::Arr(items) => BsonVal::Arr(items.iter().map(json_to_bson).collect()),
        JsonVal::Obj(map) => BsonVal::Doc(
            map.iter()
                .map(|(k, v)| (k.clone(), json_to_bson(v)))
                .collect(),
        ),
    }
}

pub fn encode_bson_doc(fields: &[(String, BsonVal)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (key, val) in fields {
        encode_element(&mut body, key, val);
    }
    body.push(0x00);

    let total_len = (body.len() + 4) as i32;
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&total_len.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn encode_element(buf: &mut Vec<u8>, key: &str, val: &BsonVal) {
    match val {
        BsonVal::Double(f) => {
            buf.push(0x01);
            push_cstring(buf, key);
            buf.extend_from_slice(&f.to_le_bytes());
        }
        BsonVal::Str(s) => {
            buf.push(0x02);
            push_cstring(buf, key);
            let len_plus_nul = (s.len() + 1) as i32;
            buf.extend_from_slice(&len_plus_nul.to_le_bytes());
            buf.extend_from_slice(s.as_bytes());
            buf.push(0x00);
        }
        BsonVal::Doc(sub_fields) => {
            buf.push(0x03);
            push_cstring(buf, key);
            buf.extend_from_slice(&encode_bson_doc(sub_fields));
        }
        BsonVal::Arr(items) => {
            buf.push(0x04);
            push_cstring(buf, key);
            let indexed: Vec<(String, BsonVal)> = items
                .iter()
                .enumerate()
                .map(|(idx, v)| (idx.to_string(), v.clone()))
                .collect();
            buf.extend_from_slice(&encode_bson_doc(&indexed));
        }
        BsonVal::Binary(bytes) => {
            buf.push(0x05);
            push_cstring(buf, key);
            let len = bytes.len() as i32;
            buf.extend_from_slice(&len.to_le_bytes());
            buf.push(0x00); // Generic binary subtype
            buf.extend_from_slice(bytes);
        }
        BsonVal::Bool(b) => {
            buf.push(0x08);
            push_cstring(buf, key);
            buf.push(if *b { 0x01 } else { 0x00 });
        }
        BsonVal::Null => {
            buf.push(0x0A);
            push_cstring(buf, key);
        }
        BsonVal::Int32(i) => {
            buf.push(0x10);
            push_cstring(buf, key);
            buf.extend_from_slice(&i.to_le_bytes());
        }
        BsonVal::Int64(i) => {
            buf.push(0x12);
            push_cstring(buf, key);
            buf.extend_from_slice(&i.to_le_bytes());
        }
    }
}

fn push_cstring(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0x00);
}

pub fn decode_bson_doc(bytes: &[u8]) -> Result<(BTreeMap<String, JsonVal>, usize), String> {
    if bytes.len() < 5 {
        return Err("BSON inválido: menos de 5 bytes".into());
    }
    let total_len = i32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    if total_len < 5 || total_len > bytes.len() {
        return Err(format!(
            "BSON inválido: longitud declarada {} supera buffer {}",
            total_len,
            bytes.len()
        ));
    }

    let mut pos = 4;
    let end = total_len - 1;
    let mut map = BTreeMap::new();

    while pos < end {
        let tag = bytes[pos];
        if tag == 0x00 {
            break;
        }
        pos += 1;
        let nul_rel = bytes[pos..end]
            .iter()
            .position(|&b| b == 0)
            .ok_or("BSON inválido: clave sin terminador nulo")?;
        let key = String::from_utf8_lossy(&bytes[pos..pos + nul_rel]).to_string();
        pos += nul_rel + 1;

        let (val, consumed) = decode_element_value(tag, &bytes[pos..end])?;
        pos += consumed;
        map.insert(key, val);
    }

    Ok((map, total_len))
}

fn decode_element_value(tag: u8, slice: &[u8]) -> Result<(JsonVal, usize), String> {
    match tag {
        0x01 => {
            if slice.len() < 8 {
                return Err("BSON Double truncado".into());
            }
            let f = f64::from_le_bytes(slice[0..8].try_into().unwrap());
            Ok((JsonVal::Num(f), 8))
        }
        0x02 => {
            if slice.len() < 5 {
                return Err("BSON String truncado".into());
            }
            let slen = i32::from_le_bytes(slice[0..4].try_into().unwrap()) as usize;
            if slen == 0 || 4 + slen > slice.len() {
                return Err("BSON String con longitud fuera de rango".into());
            }
            let s = String::from_utf8_lossy(&slice[4..4 + slen - 1]).to_string();
            Ok((JsonVal::Str(s), 4 + slen))
        }
        0x03 => {
            let (sub_map, used) = decode_bson_doc(slice)?;
            Ok((JsonVal::Obj(sub_map), used))
        }
        0x04 => {
            let (sub_map, used) = decode_bson_doc(slice)?;
            let mut indexed: Vec<(usize, JsonVal)> = sub_map
                .into_iter()
                .map(|(k, v)| (k.parse::<usize>().unwrap_or(0), v))
                .collect();
            indexed.sort_by_key(|(idx, _)| *idx);
            let arr = indexed.into_iter().map(|(_, v)| v).collect();
            Ok((JsonVal::Arr(arr), used))
        }
        0x05 => {
            if slice.len() < 5 {
                return Err("BSON Binary truncado".into());
            }
            let blen = i32::from_le_bytes(slice[0..4].try_into().unwrap()) as usize;
            if 5 + blen > slice.len() {
                return Err("BSON Binary con longitud fuera de rango".into());
            }
            let s = String::from_utf8_lossy(&slice[5..5 + blen]).to_string();
            Ok((JsonVal::Str(s), 5 + blen))
        }
        0x07 => {
            if slice.len() < 12 {
                return Err("BSON ObjectId truncado".into());
            }
            Ok((JsonVal::Str(bytes_to_hex(&slice[0..12])), 12))
        }
        0x08 => {
            if slice.is_empty() {
                return Err("BSON Bool truncado".into());
            }
            Ok((JsonVal::Bool(slice[0] != 0), 1))
        }
        0x09 | 0x11 | 0x12 => {
            if slice.len() < 8 {
                return Err("BSON Int64/Timestamp truncado".into());
            }
            let n = i64::from_le_bytes(slice[0..8].try_into().unwrap());
            Ok((JsonVal::Num(n as f64), 8))
        }
        0x0A => Ok((JsonVal::Null, 0)),
        0x10 => {
            if slice.len() < 4 {
                return Err("BSON Int32 truncado".into());
            }
            let n = i32::from_le_bytes(slice[0..4].try_into().unwrap());
            Ok((JsonVal::Num(n as f64), 4))
        }
        other => Err(format!("Tipo BSON 0x{:02x} no soportado", other)),
    }
}
