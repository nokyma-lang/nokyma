import { addCents, applyBps } from "./money.js";

export function computeInvoiceTotal(
  lineTotalsCents: readonly number[],
  discountBps: number,
  vatBps: number,
): number {
  let subtotal = 0;
  for (const item of lineTotalsCents) {
    subtotal = addCents(subtotal, item);
  }
  const discount = applyBps(subtotal, discountBps);
  const net = Math.max(0, subtotal - discount);
  const vat = applyBps(net, vatBps);
  return addCents(net, vat);
}
