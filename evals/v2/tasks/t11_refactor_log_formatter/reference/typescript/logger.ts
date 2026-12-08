function escapeJson(s: string): string {
  return s.replaceAll("\\", "\\\\").replaceAll('"', '\\"').replaceAll("\n", "\\n");
}

function isSensitive(key: string): boolean {
  return key.includes("token") || key.includes("secret") || key.includes("password");
}

export function formatLogLine(level: string, message: string, secretKey: string, secretVal: string): string {
  const safeVal = isSensitive(secretKey) ? "[REDACTED]" : escapeJson(secretVal);
  return `{"level":"${escapeJson(level)}","msg":"${escapeJson(message)}","${escapeJson(secretKey)}":"${safeVal}"}`;
}
