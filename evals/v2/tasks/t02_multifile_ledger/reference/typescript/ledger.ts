import { isBalanced, type Posting } from "./entry.js";

export function accountBalance(postings: readonly Posting[], accountName: string): number {
  if (!isBalanced(postings)) {
    return -1;
  }
  let total = 0;
  for (const p of postings) {
    if (p.account === accountName) {
      total += p.amountCents;
    }
  }
  return total;
}
