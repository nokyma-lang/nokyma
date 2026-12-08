from dataclasses import dataclass


@dataclass(frozen=True)
class PageMeta:
    page: int
    page_size: int
    total_pages: int
    offset: int
    has_prev: bool
    has_next: bool


def paginate(total_items: int, page: int, page_size: int) -> PageMeta:
    items = max(0, total_items)
    ps = max(1, min(100, page_size))
    total_pages = 1 if items == 0 else (items + ps - 1) // ps
    p = max(1, min(total_pages, page))
    return PageMeta(
        page=p,
        page_size=ps,
        total_pages=total_pages,
        offset=(p - 1) * ps,
        has_prev=p > 1,
        has_next=p < total_pages,
    )
