export function applyBps(amountCents: number, bps: number): number {
  if (amountCents <= 0 || bps <= 0) {
    return 0;
  }
  return Math.trunc((amountCents * bps + 5000) / 10000);
}

export function addCents(a: number, b: number): number {
  return a + b;
}
