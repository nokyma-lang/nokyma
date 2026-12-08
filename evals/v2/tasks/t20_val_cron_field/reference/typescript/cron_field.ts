function parseUint(s: string): number {
  if (!/^\d+$/.test(s)) return -1;
  return Number.parseInt(s, 10);
}

export function expandCronField(expr: string, minVal: number, maxVal: number): number[] {
  if (!expr.trim() || minVal > maxVal) return [];
  const vals = new Set<number>();
  for (const raw of expr.split(",")) {
    const item = raw.trim();
    if (item === "*") {
      for (let v = minVal; v <= maxVal; v++) vals.add(v);
    } else if (item.startsWith("*/")) {
      const step = parseUint(item.slice(2));
      if (step <= 0) return [];
      for (let v = minVal; v <= maxVal; v += step) vals.add(v);
    } else if (item.includes("-")) {
      const parts = item.split("-");
      if (parts.length !== 2) return [];
      const a = parseUint(parts[0]!);
      const b = parseUint(parts[1]!);
      if (a < minVal || b > maxVal || a > b) return [];
      for (let v = a; v <= b; v++) vals.add(v);
    } else {
      const n = parseUint(item);
      if (n < minVal || n > maxVal) return [];
      vals.add(n);
    }
  }
  return [...vals].sort((a, b) => a - b);
}
