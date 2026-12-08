export function splitCents(totalCents: number, parts: number): number[] {
  if (parts <= 0 || totalCents < 0) return [];
  const base = Math.trunc(totalCents / parts);
  const rem = totalCents - base * parts;
  const out: number[] = [];
  for (let i = 0; i < parts; i++) {
    out.push(i < rem ? base + 1 : base);
  }
  return out;
}
