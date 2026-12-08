function parsePart(s: string): number {
  if (!/^(0|[1-9]\d*)$/.test(s)) return -1;
  return Number.parseInt(s, 10);
}

function parseVer(s: string): [number, number, number] | null {
  const parts = s.split(".");
  if (parts.length !== 3) return null;
  const maj = parsePart(parts[0]!);
  const min = parsePart(parts[1]!);
  const pat = parsePart(parts[2]!);
  if (maj < 0 || min < 0 || pat < 0) return null;
  return [maj, min, pat];
}

export function compareSemver(a: string, b: string): string {
  const va = parseVer(a);
  const vb = parseVer(b);
  if (!va || !vb) return "ERR:INVALID_SEMVER";
  for (let i = 0; i < 3; i++) {
    if (va[i]! < vb[i]!) return "LT";
    if (va[i]! > vb[i]!) return "GT";
  }
  return "EQ";
}
