import { defaultConfig } from "./defaults.js";

export function mergeAndValidate(
  overrides: Readonly<Record<string, string>>,
  requiredKeys: readonly string[],
): string {
  const cfg: Record<string, string> = { ...defaultConfig(), ...overrides };
  for (const rk of requiredKeys) {
    const v = (cfg[rk] ?? "").trim();
    if (v.length === 0) {
      return `ERR:MISSING:${rk}`;
    }
  }
  const portStr = (cfg["port"] ?? "").trim();
  if (!/^\d+$/.test(portStr)) {
    return "ERR:INVALID_PORT";
  }
  const port = Number.parseInt(portStr, 10);
  if (port < 1 || port > 65535) {
    return "ERR:INVALID_PORT";
  }
  return `OK:${cfg["host"] ?? ""}:${portStr}:${cfg["stage"] ?? ""}`;
}
