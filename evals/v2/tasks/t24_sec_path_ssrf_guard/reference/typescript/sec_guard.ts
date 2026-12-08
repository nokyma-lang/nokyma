export function isSafeRelPath(relPath: string): boolean {
  if (!relPath.trim()) return false;
  if (relPath.startsWith("/") || relPath.includes("\\")) return false;
  return !relPath.split("/").some((seg) => seg === "..");
}

function isForbiddenHost(host: string): boolean {
  if (
    !host ||
    host === "localhost" ||
    host === "127.0.0.1" ||
    host === "::1" ||
    host === "0.0.0.0"
  ) {
    return true;
  }
  return host.startsWith("169.254.") || host.startsWith("10.");
}

export function isAllowedEgressHost(host: string, allowlist: readonly string[]): boolean {
  const h = host.trim();
  if (isForbiddenHost(h)) return false;
  return allowlist.includes(h);
}
