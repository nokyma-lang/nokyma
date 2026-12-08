const TRANSITIONS: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  Draft: { confirm: "Confirmed", cancel: "Cancelled" },
  Confirmed: { pay: "Paid", cancel: "Cancelled" },
  Paid: { ship: "Shipped" },
};

export function applyOrderEvent(state: string, event: string): string {
  const next = TRANSITIONS[state]?.[event];
  if (next !== undefined) {
    return `OK:${next}`;
  }
  return `ERR:INVALID_TRANSITION:${state}:${event}`;
}
