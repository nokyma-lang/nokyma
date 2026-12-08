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
    return PageMeta(page, page_size, 1, 0, False, False)
