export function classifyOrigin(origin: string, allowlist: string[]): string {
  if (origin === "") return "CLI";
  if (origin === "*") return "DENIED";
  for (const entry of allowlist) {
    if (entry !== "*" && entry === origin) return "ALLOWED";
  }
  return "DENIED";
}
