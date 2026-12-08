export function splitCents(totalCents: number, parts: number): number[] {
  if (parts <= 0 || totalCents < 0) return [];
  const base = Math.trunc(totalCents / parts);
  return Array.from({ length: parts }, () => base);
}
