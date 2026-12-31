export function toolCost(toolName: string): number {
  switch (toolName) {
    case "read_file":
      return 2;
    case "write_file":
      return 5;
    case "http_get":
      return 10;
    case "calc":
      return 1;
    default:
      return -1;
  }
}

export function isToolAllowed(toolName: string, grantedCaps: string[]): boolean {
  if (toolName === "calc") return true;
  if (toolName === "read_file") return grantedCaps.includes("fs:read");
  if (toolName === "write_file") return grantedCaps.includes("fs:write");
  if (toolName === "http_get") return grantedCaps.includes("net:http");
  return false;
}
