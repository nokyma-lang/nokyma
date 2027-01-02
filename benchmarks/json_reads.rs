//! Compare the VM reader with full trees and the original tape trial.
use super::{ALLOCS, BYTES, ENABLED, Relaxed, timed};
use nokyma_json::{
    Document, DocumentView, JsonTape, count_json_nodes, parse_document, parse_document_counted,
};
use std::{hint::black_box, ops::Range, sync::Arc};

const KEYS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
const RAW: &str = r#"{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8}"#;

enum View {
    Vm(DocumentView, usize),
    Tree(Document, usize),
    Flat(Arc<String>, Vec<(Range<usize>, i64)>),
}

impl View {
    fn parse(raw: &Arc<String>, mode: &str) -> Result<Self, String> {
        if mode == "vm" {
            let (view, n) = DocumentView::parse(raw)?;
            return Ok(Self::Vm(view, n));
        }
        if mode == "walk" {
            let tree = parse_document(raw)?;
            let nodes = count_json_nodes(&tree);
            return Ok(Self::Tree(tree, nodes));
        }
        if mode == "tape"
            && let Some(entries) = flat(raw)
        {
            return Ok(Self::Flat(raw.clone(), entries));
        }
        let (tree, nodes) = parse_document_counted(raw)?;
        Ok(Self::Tree(tree, nodes))
    }

    fn nodes(&self) -> usize {
        match self {
            Self::Vm(_, n) | Self::Tree(_, n) => *n,
            Self::Flat(_, fields) => fields.len() + 1,
        }
    }

    fn get(&self, key: &str) -> Option<i64> {
        match self {
            Self::Vm(view, _) => match view.get(key)? {
                Document::Num(n) => n.integer(),
                _ => None,
            },
            Self::Flat(raw, fields) => fields
                .iter()
                .find(|(r, _)| &raw[r.clone()] == key)
                .map(|(_, n)| *n),
            Self::Tree(Document::Obj(map), _) => match map.get(key)? {
                Document::Num(n) => n.integer(),
                _ => None,
            },
            _ => None,
        }
    }

    fn read(&self, width: usize) -> i64 {
        if width == 0 {
            let tree = match self {
                Self::Vm(view, _) => return view.to_canonical_string().len() as i64,
                Self::Tree(doc, _) => doc,
                Self::Flat(raw, _) => &parse_document(raw).unwrap(),
            };
            return tree.to_canonical_string().len() as i64;
        }
        KEYS[..width].iter().map(|key| self.get(key).unwrap()).sum()
    }
}

// Tape indexes slices but does not validate JSON. Accept only simple unique
// keys and validate every value with the same lossless parser as the VM.
fn flat(raw: &str) -> Option<Vec<(Range<usize>, i64)>> {
    if raw.len() > 4096 || raw.contains(['\\', '[']) || raw.matches('{').count() != 1 {
        return None;
    }
    let tape = JsonTape::parse_object(raw).ok()?;
    if tape.len() > 16 {
        return None;
    }
    let mut fields: Vec<(Range<usize>, i64)> = Vec::with_capacity(tape.len());
    for (key, value) in tape.raw_fields() {
        if key.bytes().any(|b| b < 32) || fields.iter().any(|(r, _)| &raw[r.clone()] == key) {
            return None;
        }
        let Document::Num(n) = parse_document(value).ok()? else {
            return None;
        };
        let start = key.as_ptr() as usize - raw.as_ptr() as usize;
        fields.push((start..start + key.len(), n.integer()?));
    }
    Some(fields)
}

pub(super) fn run() {
    const MIXED: &str =
        r#"{"id":"pet-42","name":"Luna","category":"cat","price_cents":12500,"available":true}"#;
    let modes = ["walk", "count", "tape", "vm"];
    for (case, source, width, expected, nodes) in [
        ("one", RAW, 1, 1, 9),
        ("eight", RAW, 8, 36, 9),
        ("canonical", RAW, 0, RAW.len() as i64, 9),
        ("mixed", MIXED, 0, MIXED.len() as i64, 6),
    ] {
        let raw = Arc::new(source.to_owned());
        for round in 0..31 {
            for j in 0..modes.len() {
                let mode = modes[(j + round) % modes.len()];
                let control = View::parse(&raw, mode).unwrap();
                assert_eq!(control.nodes(), nodes);
                assert_eq!(control.read(width), expected);
                ALLOCS.store(0, Relaxed);
                BYTES.store(0, Relaxed);
                ENABLED.store(true, Relaxed);
                black_box(View::parse(&raw, mode).unwrap().read(width));
                ENABLED.store(false, Relaxed);
                let (_, ns) = timed(|| {
                    for _ in 0..2000 {
                        let view = View::parse(black_box(&raw), mode).unwrap();
                        black_box((view.nodes(), view.read(width)));
                    }
                });
                if round > 0 {
                    println!(
                        "{case},{mode},{ns},{},{}",
                        ALLOCS.load(Relaxed),
                        BYTES.load(Relaxed)
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_source_and_fallback() {
        let view = View::parse(
            &Arc::new(r#"{"🐾":9007199254740993,"b":1e3}"#.into()),
            "tape",
        )
        .unwrap();
        assert!(matches!(view, View::Flat(..)));
        assert_eq!(view.get("🐾"), Some(9007199254740993));
        assert_eq!(view.get("b"), Some(1000));
        for raw in [
            r#"{"a":1,"other":[{},null]}"#,
            r#"{"a":1,"\u0061":2}"#,
            r#"{"a":1,"a":3}"#,
            r#"{"a":1,"other":1.5}"#,
            r#"{"a":1,"other":01}"#,
            r#"{"a":1,"other":tru}"#,
            r#"{"a":1}junk"#,
            "{\"a\":1,\"bad\n\":2}",
        ] {
            let input = Arc::new(raw.to_owned());
            let reference = View::parse(&input, "walk");
            let trial = View::parse(&input, "tape");
            match (reference, trial) {
                (Ok(a), Ok(b)) => {
                    assert!(matches!(b, View::Tree(..)));
                    assert_eq!((a.nodes(), a.get("a")), (b.nodes(), b.get("a")));
                }
                (Err(a), Err(b)) => assert_eq!(a, b),
                _ => panic!("parity mismatch for {raw}"),
            }
        }
    }
}
