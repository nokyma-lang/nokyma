import { classifyOrigin } from "./policy_rules.js";

export function evaluateHttpRequest(
  bindHost: string,
  hasAuthKey: boolean,
  origin: string,
  allowlist: string[]
): string {
  if ((bindHost === "0.0.0.0" || bindHost === "::") && !hasAuthKey) {
    return "BLOCK:PUBLIC_NO_AUTH";
  }
  const cls = classifyOrigin(origin, allowlist);
  if (cls === "CLI") return "ALLOW:CLI";
  if (cls === "ALLOWED") return `ALLOW:CORS:${origin}`;
  return "BLOCK:ORIGIN";
}
