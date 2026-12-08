function parseQMillis(raw: string): number {
  const n = Number.parseFloat(raw.trim());
  if (!Number.isFinite(n) || n <= 0) return 0;
  return Math.min(1000, Math.round(n * 1000));
}

function findSupported(tag: string, supported: readonly string[]): string {
  if (supported.includes(tag)) return tag;
  const dash = tag.indexOf("-");
  if (dash > 0) {
    const primary = tag.slice(0, dash);
    if (supported.includes(primary)) return primary;
  }
  return "";
}

export function negotiateLocale(
  header: string,
  supported: readonly string[],
  defaultLocale: string,
): string {
  if (!header.trim()) return defaultLocale;
  let bestLoc = defaultLocale;
  let bestQ = 0;
  for (const rawItem of header.split(",")) {
    const part = rawItem.trim();
    const semi = part.indexOf(";");
    let tag = part;
    let q = 1000;
    if (semi >= 0) {
      tag = part.slice(0, semi).trim();
      const rest = part.slice(semi + 1).trim();
      if (rest.startsWith("q=")) {
        q = parseQMillis(rest.slice(2));
      }
    }
    if (q > bestQ) {
      const matched = findSupported(tag, supported);
      if (matched) {
        bestQ = q;
        bestLoc = matched;
      }
    }
  }
  return bestLoc;
}
