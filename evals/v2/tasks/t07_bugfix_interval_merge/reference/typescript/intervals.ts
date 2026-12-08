export interface Interval {
  readonly start: number;
  readonly end: number;
}

export function mergeIntervals(intervals: readonly Interval[]): Interval[] {
  if (intervals.length <= 1) return [...intervals];
  const sorted = [...intervals].sort((a, b) => a.start - b.start || a.end - b.end);
  const out: Interval[] = [];
  let cur = sorted[0]!;
  for (let i = 1; i < sorted.length; i++) {
    const nxt = sorted[i]!;
    if (nxt.start <= cur.end) {
      cur = { start: cur.start, end: Math.max(cur.end, nxt.end) };
    } else {
      out.push(cur);
      cur = nxt;
    }
  }
  out.push(cur);
  return out;
}
