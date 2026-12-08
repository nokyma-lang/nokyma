#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageMeta {
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub offset: i64,
    pub has_prev: bool,
    pub has_next: bool,
}

pub fn paginate(_total_items: i64, page: i64, page_size: i64) -> PageMeta {
    PageMeta { page, page_size, total_pages: 1, offset: 0, has_prev: false, has_next: false }
}
