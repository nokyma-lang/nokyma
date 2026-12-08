export function finalPriceCents(unitCents: number, qty: number, couponCents: number, maxDiscountPct: number): number {
  return unitCents * qty - couponCents;
}
