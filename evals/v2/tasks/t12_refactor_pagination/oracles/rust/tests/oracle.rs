use t12_refactor_pagination::{paginate, PageMeta};

#[test]
fn t12_pagination() {
    assert_eq!(paginate(45, 2, 20), PageMeta { page: 2, page_size: 20, total_pages: 3, offset: 20, has_prev: true, has_next: true });
    assert_eq!(paginate(45, 99, 500), PageMeta { page: 1, page_size: 100, total_pages: 1, offset: 0, has_prev: false, has_next: false });
    assert_eq!(paginate(0, -5, 0), PageMeta { page: 1, page_size: 1, total_pages: 1, offset: 0, has_prev: false, has_next: false });
}
