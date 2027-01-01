use super::*;
use std::ops::Range;

pub(super) fn number(value: Option<&JsonVal>) -> Option<i32> {
    let JsonVal::Num(n) = value? else { return None };
    (n.fract() == 0. && *n >= i32::MIN as f64 && *n <= i32::MAX as f64).then_some(*n as i32)
}

pub(super) fn offset(src: &str, pos: Option<&JsonVal>) -> Option<usize> {
    let p = get_obj(pos)?;
    let line = usize::try_from(number(p.get("line"))?).ok()?;
    let column = usize::try_from(number(p.get("character"))?).ok()?;
    let mut lines = src.split('\n');
    let mut start = 0;
    for _ in 0..line {
        start += lines.next()?.len() + 1;
    }
    let mut units = 0;
    for c in lines.next()?.trim_end_matches('\r').chars() {
        if column == units {
            break;
        }
        units += c.len_utf16();
        start += c.len_utf8();
    }
    (units == column).then_some(start)
}
pub(super) fn range(src: &str, span: Range<usize>) -> String {
    let pos = |n| {
        let (l, c) = byte_offset_to_line_col(src, n);
        format!(r#"{{"line":{l},"character":{c}}}"#)
    };
    format!(r#"{{"start":{},"end":{}}}"#, pos(span.start), pos(span.end))
}

#[derive(Default)]
pub(super) struct Session {
    pub versions: HashMap<String, i32>,
    pub versioned: bool,
}
impl Session {
    pub fn edit(&self, changes: std::collections::BTreeMap<&str, Vec<String>>) -> String {
        let mut entries = vec![];
        for (uri, edits) in changes {
            let key = escape_json_str(uri);
            let list = edits.join(",");
            entries.push(if self.versioned {
                let v = self.versions.get(uri).map_or("null".into(), i32::to_string);
                format!(r#"{{"textDocument":{{"uri":{key},"version":{v}}},"edits":[{list}]}}"#)
            } else {
                format!(r#"{key}:[{list}]"#)
            });
        }
        let body = entries.join(",");
        if self.versioned {
            format!(r#"{{"documentChanges":[{body}]}}"#)
        } else {
            format!(r#"{{"changes":{{{body}}}}}"#)
        }
    }
}
