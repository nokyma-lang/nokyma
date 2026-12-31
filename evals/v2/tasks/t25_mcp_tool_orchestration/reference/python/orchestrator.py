from tool_registry import is_tool_allowed, tool_cost


def plan_mcp_batch(tools: list[str], granted_caps: list[str], max_budget: int) -> str:
    spent = 0
    for tool in tools:
        cost = tool_cost(tool)
        if cost < 0:
            return f"ERR:UNKNOWN:{tool}"
        if not is_tool_allowed(tool, granted_caps):
            return f"ERR:DENIED:{tool}"
        spent += cost
        if spent > max_budget:
            return f"ERR:BUDGET:{tool}"
    return f"OK:{len(tools)}:{spent}"
