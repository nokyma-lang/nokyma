# Task: Multi-File Route Matcher & Query Parser

Implement a two-module HTTP routing helper:

1. Module `matcher`:
   - `match_route(pattern, path) -> Bool`: matches `/`-delimited segments where pattern segments starting with `:` match any single non-empty segment. Query string (`?...`) in `path` must be stripped before matching.
   - `extract_param(pattern, path, param_name) -> String`: returns the matched segment value for `:param_name`, or `""` if unmatched or missing.
2. Module `router` (imports `matcher`):
   - `parse_query_value(path, key) -> String`: extracts `value` from `...?a=1&key=value` or returns `""` if absent.
   - `resolve_pet_request(path) -> String`: if `path` matches `/pets/:id`, returns `"pet:" + id + ":" + lang` where `lang` is query param `lang` defaulting to `"en"`. Otherwise returns `"not_found"`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `matcher.nk`, `router.nk`
- **TypeScript**: `matcher.ts`, `router.ts`
- **Python**: `matcher.py`, `router.py`
- **Rust**: `src/matcher.rs`, `src/router.rs`, `src/lib.rs`
