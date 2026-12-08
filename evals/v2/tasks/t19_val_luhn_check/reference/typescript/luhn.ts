export function isValidLuhn(raw: string): boolean {
  const digits: number[] = [];
  for (const ch of raw) {
    if (ch === " " || ch === "-") continue;
    if (ch < "0" || ch > "9") return false;
    digits.push(ch.charCodeAt(0) - 48);
  }
  if (digits.length < 2) return false;
  let sum = 0;
  let dbl = false;
  for (let i = digits.length - 1; i >= 0; i--) {
    let v = digits[i]!;
    if (dbl) {
      v *= 2;
      if (v > 9) v -= 9;
    }
    sum += v;
    dbl = !dbl;
  }
  return sum % 10 === 0;
}
