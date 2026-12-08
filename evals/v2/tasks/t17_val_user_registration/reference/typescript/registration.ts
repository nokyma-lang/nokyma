function isValidEmail(email: string): boolean {
  if (email.includes(" ")) return false;
  const parts = email.split("@");
  if (parts.length !== 2) return false;
  const local = parts[0]!;
  const domain = parts[1]!;
  if (!local || !domain) return false;
  const dot = domain.indexOf(".");
  return dot > 0 && dot < domain.length - 1;
}

export function validateRegistration(username: string, email: string, age: number): string[] {
  const errs: string[] = [];
  const u = username.trim();
  if (u.length < 3 || u.length > 20) errs.push("USERNAME_LENGTH");
  if (u.length > 0 && !/^[A-Za-z0-9_]+$/.test(u)) errs.push("USERNAME_CHARS");
  if (!isValidEmail(email)) errs.push("INVALID_EMAIL");
  if (age < 13 || age > 120) errs.push("INVALID_AGE");
  return errs;
}
