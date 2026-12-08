export interface Posting {
  readonly account: string;
  readonly amountCents: number;
}

export function isBalanced(postings: readonly Posting[]): boolean {
  if (postings.length === 0) {
    return false;
  }
  let sum = 0;
  for (const p of postings) {
    sum += p.amountCents;
  }
  return sum === 0;
}
