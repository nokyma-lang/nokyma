#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageMeta {
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub offset: i64,
    pub has_prev: bool,
    pub has_next: bool,
}

pub fn paginate(total_items: i64, page: i64, page_size: i64) -> PageMeta {
    let items = total_items.max(0);
    let ps = page_size.clamp(1, 100);
    let total_pages = if items == 0 { 1 } else { (items + ps - 1) / ps };
    let p = page.clamp(1, total_pages);
    PageMeta {
        page: p,
        page_size: ps,
        total_pages,
        offset: (p - 1) * ps,
        has_prev: p > 1,
        has_next: p < total_pages,
    }
}
