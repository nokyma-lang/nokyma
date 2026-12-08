export interface PageMeta {
  readonly page: number;
  readonly pageSize: number;
  readonly totalPages: number;
  readonly offset: number;
  readonly hasPrev: boolean;
  readonly hasNext: boolean;
}

export function paginate(totalItems: number, page: number, pageSize: number): PageMeta {
  const items = Math.max(0, totalItems);
  const ps = Math.max(1, Math.min(100, pageSize));
  const totalPages = items === 0 ? 1 : Math.trunc((items + ps - 1) / ps);
  const p = Math.max(1, Math.min(totalPages, page));
  return {
    page: p,
    pageSize: ps,
    totalPages,
    offset: (p - 1) * ps,
    hasPrev: p > 1,
    hasNext: p < totalPages,
  };
}
