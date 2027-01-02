//! Bounded, owned index for flat integer objects. No self-referential borrows.
use super::{DocNumber, Document, JsonParser, parse_document_counted};
use std::{fmt::Write, ops::Range, sync::Arc};

#[derive(Debug)]
pub struct IntegerObject {
    source: Arc<String>,
    fields: Vec<(Range<u16>, Document)>,
}

impl IntegerObject {
    fn parse(source: &Arc<String>) -> Option<Self> {
        // Do not pin a large backing allocation for a tiny input.
        if source.capacity() > 4096 || source.capacity() > source.len().saturating_mul(2) {
            return None;
        }
        let mut p = JsonParser::<false>::new(source);
        p.skip_ws();
        if p.peek()? != b'{' {
            return None;
        }
        p.pos += 1;
        let mut fields = Vec::new();
        loop {
            p.skip_ws();
            if fields.len() == 16 || p.peek()? != b'"' {
                return None;
            }
            p.pos += 1;
            let start = p.pos;
            loop {
                match p.peek()? {
                    b'"' => break,
                    b'\\' | 0..=31 => return None,
                    _ => p.pos += 1,
                }
            }
            let key = start as u16..p.pos as u16;
            p.pos += 1;
            p.skip_ws();
            if p.peek()? != b':' {
                return None;
            }
            p.pos += 1;
            p.skip_ws();
            if !matches!(p.peek()?, b'-' | b'0'..=b'9') {
                return None;
            }
            let value = p.parse_number::<DocNumber>().ok()?;
            if !matches!(value, Document::Num(DocNumber::Integer(_))) {
                return None;
            }
            fields.push((key, value));
            p.skip_ws();
            let delimiter = p.peek()?;
            p.pos += 1;
            match delimiter {
                b',' => continue,
                b'}' => break,
                _ => return None,
            }
        }
        p.skip_ws();
        if p.pos != source.len() {
            return None;
        }
        let mut index = Self {
            source: source.clone(),
            fields,
        };
        index
            .fields
            .sort_unstable_by_key(|(r, _)| &source[r.start as usize..r.end as usize]);
        if index
            .fields
            .windows(2)
            .any(|w| index.key(&w[0].0) == index.key(&w[1].0))
        {
            return None;
        }
        Some(index)
    }

    fn key(&self, r: &Range<u16>) -> &str {
        &self.source[r.start as usize..r.end as usize]
    }

    pub fn to_document(&self) -> Document {
        Document::Obj(
            self.fields
                .iter()
                .map(|(r, v)| (self.key(r).to_owned(), v.clone()))
                .collect(),
        )
    }

    fn canonical(&self) -> String {
        let mut out = String::with_capacity(self.source.len());
        out.push('{');
        for (i, (r, v)) in self.fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let Document::Num(DocNumber::Integer(n)) = v else {
                unreachable!()
            };
            // The scanner excludes controls, quotes and escapes from keys.
            write!(out, r#""{}":{n}"#, self.key(r)).unwrap();
        }
        out.push('}');
        out
    }
}

#[derive(Debug)]
pub enum DocumentView {
    Tree(Document),
    Indexed(IntegerObject),
}

impl DocumentView {
    /// Any unsupported shape or invalid input goes through the reference parser
    /// so error messages and retained-node counts remain identical.
    pub fn parse(raw: &Arc<String>) -> Result<(Self, usize), String> {
        if let Some(index) = IntegerObject::parse(raw) {
            let nodes = index.fields.len() + 1;
            return Ok((Self::Indexed(index), nodes));
        }
        parse_document_counted(raw).map(|(tree, n)| (Self::Tree(tree), n))
    }

    pub fn is_object(&self) -> bool {
        matches!(self, Self::Tree(Document::Obj(_)) | Self::Indexed(_))
    }

    pub fn get(&self, key: &str) -> Option<&Document> {
        match self {
            Self::Tree(Document::Obj(map)) => map.get(key),
            Self::Indexed(index) => {
                let i = index
                    .fields
                    .binary_search_by(|(r, _)| index.key(r).cmp(key))
                    .ok()?;
                Some(&index.fields[i].1)
            }
            _ => None,
        }
    }

    pub fn collection_len(&self) -> Option<usize> {
        match self {
            Self::Tree(Document::Obj(map)) => Some(map.len()),
            Self::Tree(Document::Arr(items)) => Some(items.len()),
            Self::Indexed(index) => Some(index.fields.len()),
            _ => None,
        }
    }

    pub fn to_canonical_string(&self) -> String {
        match self {
            Self::Tree(tree) => tree.to_canonical_string(),
            Self::Indexed(index) => index.canonical(),
        }
    }
}
