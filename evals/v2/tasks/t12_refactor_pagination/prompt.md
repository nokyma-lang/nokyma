# Task (Refactor): Safe Pagination Metadata Calculator

Refactor `paginate(total_items, page, page_size) -> PageMeta { page, page_size, total_pages, offset, has_prev, has_next }`:
- Clamp `total_items = max(0, total_items)`.
- Clamp `page_size` to `[1, 100]`.
- `total_pages = max(1, ceil(total_items / page_size))` using exact integer arithmetic (`(total_items + page_size - 1) / page_size` when `total_items > 0`, else `1`).
- Clamp `page` to `[1, total_pages]`.
- `offset = (page - 1) * page_size`, `has_prev = page > 1`, `has_next = page < total_pages`.

## Expected Output Files

Create the exact file path(s) for your target language:
- **Nokyma**: `pagination.nk`
- **TypeScript**: `pagination.ts`
- **Python**: `pagination.py`
- **Rust**: `src/lib.rs`
