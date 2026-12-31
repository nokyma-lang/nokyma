# Task: Multi-Module MCP Tool Capability & Budget Orchestrator

Implement a two-module MCP tool batch planner with fail-closed capability and budget enforcement:

1. Module `tool_registry`:
   - `tool_cost(tool_name) -> int`: returns the deterministic execution cost:
     - `"read_file"` -> `2`
     - `"write_file"` -> `5`
     - `"http_get"` -> `10`
     - `"calc"` -> `1`
     - Any other tool name -> `-1` (unknown)
   - `is_tool_allowed(tool_name, granted_caps) -> bool`:
     - `"calc"` -> `true` (pure, no capability required)
     - `"read_file"` -> `true` iff `"fs:read"` is in `granted_caps`
     - `"write_file"` -> `true` iff `"fs:write"` is in `granted_caps`
     - `"http_get"` -> `true` iff `"net:http"` is in `granted_caps`
     - Any other tool name -> `false` (fail-closed)
2. Module `orchestrator` (must import from `tool_registry`):
   - `plan_mcp_batch(tools, granted_caps, max_budget) -> string`:
     - Processes `tools` in order.
     - If `tool_cost(tool) < 0`, immediately returns `"ERR:UNKNOWN:" + tool`.
     - If `!is_tool_allowed(tool, granted_caps)`, immediately returns `"ERR:DENIED:" + tool`.
     - Accumulates `spent += tool_cost(tool)`. If `spent > max_budget`, immediately returns `"ERR:BUDGET:" + tool`.
     - If all tools succeed, returns `"OK:<count>:<spent>"`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `tool_registry.nk`, `orchestrator.nk`
- **TypeScript**: `tool_registry.ts`, `orchestrator.ts`
- **Python**: `tool_registry.py`, `orchestrator.py`
- **Rust**: `src/lib.rs`, `src/tool_registry.rs`, `src/orchestrator.rs`
