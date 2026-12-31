import { isToolAllowed, toolCost } from "./tool_registry.js";

export function planMcpBatch(
  tools: string[],
  grantedCaps: string[],
  maxBudget: number
): string {
  let spent = 0;
  for (const tool of tools) {
    const cost = toolCost(tool);
    if (cost < 0) return `ERR:UNKNOWN:${tool}`;
    if (!isToolAllowed(tool, grantedCaps)) return `ERR:DENIED:${tool}`;
    spent += cost;
    if (spent > maxBudget) return `ERR:BUDGET:${tool}`;
  }
  return `OK:${tools.length}:${spent}`;
}
