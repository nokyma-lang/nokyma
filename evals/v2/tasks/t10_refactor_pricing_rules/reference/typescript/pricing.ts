function volumeDiscount(gross: number, qty: number): number {
  if (qty >= 10) return Math.trunc((gross * 10) / 100);
  if (qty >= 5) return Math.trunc((gross * 5) / 100);
  return 0;
}

export function finalPriceCents(
  unitCents: number,
  qty: number,
  couponCents: number,
  maxDiscountPct: number,
): number {
  if (unitCents <= 0 || qty <= 0) return 0;
  const gross = unitCents * qty;
  const vol = volumeDiscount(gross, qty);
  const coup = Math.max(0, couponCents);
  const pct = Math.max(0, Math.min(100, maxDiscountPct));
  const floorPrice = gross - Math.trunc((gross * pct) / 100);
  return Math.max(floorPrice, gross - vol - coup);
}
