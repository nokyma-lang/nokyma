export function applyOrderEvent(state: string, event: string): string {
  if (event === "cancel") return "OK:Cancelled";
  return `OK:${event}`;
}
