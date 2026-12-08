export interface Interval {
  readonly start: number;
  readonly end: number;
}

export function mergeIntervals(intervals: readonly Interval[]): Interval[] {
  return [...intervals];
}
