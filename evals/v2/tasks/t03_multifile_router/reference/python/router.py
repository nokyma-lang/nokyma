from matcher import extract_param, match_route


def parse_query_value(path: str, key: str) -> str:
    idx = path.find("?")
    if idx < 0:
        return ""
    for pair in path[idx + 1 :].split("&"):
        eq = pair.find("=")
        if eq > 0 and pair[:eq] == key:
            return pair[eq + 1 :]
    return ""


def resolve_pet_request(path: str) -> str:
    if not match_route("/pets/:id", path):
        return "not_found"
    pet_id = extract_param("/pets/:id", path, "id")
    lang = parse_query_value(path, "lang") or "en"
    return f"pet:{pet_id}:{lang}"
