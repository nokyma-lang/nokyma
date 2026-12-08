export function backoffSchedule(
  baseMs: number,
  capMs: number,
  attempts: number,
  maxTotalMs: number,
): number[] {
  if (baseMs <= 0 || capMs < baseMs || attempts <= 0 || maxTotalMs <= 0) return [];
  const out: number[] = [];
  let delay = baseMs;
  let total = 0;
  for (let i = 0; i < attempts; i++) {
    const d = Math.min(capMs, delay);
    if (total + d > maxTotalMs) break;
    out.push(d);
    total += d;
    if (delay < capMs) delay *= 2;
  }
  return out;
}
