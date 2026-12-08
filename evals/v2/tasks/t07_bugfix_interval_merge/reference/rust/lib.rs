#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interval {
    pub start: i64,
    pub end: i64,
}

pub fn merge_intervals(intervals: &[Interval]) -> Vec<Interval> {
    if intervals.len() <= 1 {
        return intervals.to_vec();
    }
    let mut ordered = intervals.to_vec();
    ordered.sort_by_key(|iv| (iv.start, iv.end));
    let mut out = Vec::new();
    let mut cur = ordered[0].clone();
    for nxt in ordered.into_iter().skip(1) {
        if nxt.start <= cur.end {
            cur.end = cur.end.max(nxt.end);
        } else {
            out.push(cur);
            cur = nxt;
        }
    }
    out.push(cur);
    out
}
