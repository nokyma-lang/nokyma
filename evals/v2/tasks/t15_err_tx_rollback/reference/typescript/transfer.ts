export interface TransferOutcome {
  readonly ok: boolean;
  readonly error: string;
  readonly balances: Readonly<Record<string, number>>;
}

export function transferAtomic(
  balances: Readonly<Record<string, number>>,
  fromAcct: string,
  toAcct: string,
  amountCents: number,
): TransferOutcome {
  const snapshot: Record<string, number> = { ...balances };
  if (amountCents <= 0) return { ok: false, error: "INVALID_AMOUNT", balances: snapshot };
  if (fromAcct === toAcct) return { ok: false, error: "SAME_ACCOUNT", balances: snapshot };
  const src = snapshot[fromAcct];
  const dst = snapshot[toAcct];
  if (src === undefined || dst === undefined) {
    return { ok: false, error: "ACCOUNT_NOT_FOUND", balances: snapshot };
  }
  if (src < amountCents) {
    return { ok: false, error: "INSUFFICIENT_FUNDS", balances: snapshot };
  }
  snapshot[fromAcct] = src - amountCents;
  snapshot[toAcct] = dst + amountCents;
  return { ok: true, error: "", balances: snapshot };
}
