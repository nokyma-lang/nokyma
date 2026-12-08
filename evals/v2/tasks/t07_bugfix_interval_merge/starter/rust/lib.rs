#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interval {
    pub start: i64,
    pub end: i64,
}

pub fn merge_intervals(intervals: &[Interval]) -> Vec<Interval> {
    intervals.to_vec()
}
