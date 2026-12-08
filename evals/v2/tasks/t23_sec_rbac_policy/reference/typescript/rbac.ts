function csvContains(csv: string, target: string): boolean {
  if (!csv.trim() || !target) return false;
  return csv.split(",").some((x) => x.trim() === target);
}

function hasEffectiveRole(rolesCsv: string, requiredRole: string): boolean {
  if (csvContains(rolesCsv, requiredRole)) return true;
  if ((requiredRole === "USER" || requiredRole === "AUDITOR") && csvContains(rolesCsv, "ADMIN")) {
    return true;
  }
  return false;
}

export function authorize(
  rolesCsv: string,
  scopesCsv: string,
  requiredRole: string,
  requiredScope: string,
  expEpochMs: number,
  nowEpochMs: number,
): string {
  if (nowEpochMs >= expEpochMs) return "DENY:EXPIRED";
  if (!hasEffectiveRole(rolesCsv, requiredRole)) return "DENY:ROLE";
  if (!csvContains(scopesCsv, requiredScope)) return "DENY:SCOPE";
  return "ALLOW";
}
