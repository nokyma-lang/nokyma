def tool_cost(tool_name: str) -> int:
    costs = {
        "read_file": 2,
        "write_file": 5,
        "http_get": 10,
        "calc": 1,
    }
    return costs.get(tool_name, -1)


def is_tool_allowed(tool_name: str, granted_caps: list[str]) -> bool:
    if tool_name == "calc":
        return True
    req = {
        "read_file": "fs:read",
        "write_file": "fs:write",
        "http_get": "net:http",
    }.get(tool_name)
    if req is None:
        return False
    return req in granted_caps
