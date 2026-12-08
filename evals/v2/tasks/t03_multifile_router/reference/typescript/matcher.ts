function stripQuery(path: string): string {
  const idx = path.indexOf("?");
  return idx >= 0 ? path.slice(0, idx) : path;
}

export function matchRoute(pattern: string, path: string): boolean {
  const clean = stripQuery(path);
  const pSegs = pattern.split("/");
  const sSegs = clean.split("/");
  if (pSegs.length !== sSegs.length) {
    return false;
  }
  for (let i = 0; i < pSegs.length; i++) {
    const ps = pSegs[i] ?? "";
    const ss = sSegs[i] ?? "";
    if (ps.startsWith(":")) {
      if (ss.length === 0) return false;
    } else if (ps !== ss) {
      return false;
    }
  }
  return true;
}

export function extractParam(pattern: string, path: string, paramName: string): string {
  if (!matchRoute(pattern, path)) {
    return "";
  }
  const clean = stripQuery(path);
  const pSegs = pattern.split("/");
  const sSegs = clean.split("/");
  const target = `:${paramName}`;
  for (let i = 0; i < pSegs.length; i++) {
    if (pSegs[i] === target) {
      return sSegs[i] ?? "";
    }
  }
  return "";
}
