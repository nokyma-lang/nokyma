export function parseKvConfig(rawText: string): string {
  const lines = rawText.split("\n");
  const seen = new Set<string>();
  for (let i = 0; i < lines.length; i++) {
    const lineNo = i + 1;
    const trimmed = (lines[i] ?? "").trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const eq = trimmed.indexOf("=");
    if (eq <= 0) return `ERR:LINE:${lineNo}:SYNTAX`;
    const key = trimmed.slice(0, eq).trim();
    if (!key) return `ERR:LINE:${lineNo}:SYNTAX`;
    if (seen.has(key)) return `ERR:LINE:${lineNo}:DUPLICATE:${key}`;
    seen.add(key);
  }
  return `OK:${seen.size}`;
}
