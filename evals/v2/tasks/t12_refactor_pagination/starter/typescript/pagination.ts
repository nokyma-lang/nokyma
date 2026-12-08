export interface PageMeta {
  readonly page: number;
  readonly pageSize: number;
  readonly totalPages: number;
  readonly offset: number;
  readonly hasPrev: boolean;
  readonly hasNext: boolean;
}

export function paginate(totalItems: number, page: number, pageSize: number): PageMeta {
  return { page, pageSize, totalPages: 1, offset: 0, hasPrev: false, hasNext: false };
}
