use crate::tool_registry::{is_tool_allowed, tool_cost};

pub fn plan_mcp_batch(tools: &[&str], granted_caps: &[&str], max_budget: i64) -> String {
    let mut spent: i64 = 0;
    for &tool in tools {
        let cost = tool_cost(tool);
        if cost < 0 {
            return format!("ERR:UNKNOWN:{tool}");
        }
        if !is_tool_allowed(tool, granted_caps) {
            return format!("ERR:DENIED:{tool}");
        }
        spent += cost;
        if spent > max_budget {
            return format!("ERR:BUDGET:{tool}");
        }
    }
    format!("OK:{}:{}", tools.len(), spent)
}
