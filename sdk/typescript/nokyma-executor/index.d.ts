export interface PermissionManifest {
  summary: string;
  required_capabilities: string[];
  denied_capabilities: string[];
  escalated_capabilities: string[];
  functions: string[];
  wasm_eligible: boolean;
  wasm_bytes: number;
}

export interface ExecutorResult {
  ok: boolean;
  blocked: boolean;
  blocked_reason?: string;
  result?: string;
  error?: string;
  steps_used?: number;
  dry_run?: boolean;
  manifest?: PermissionManifest;
}

export interface SearchResult {
  ok: boolean;
  total_catalog: number;
  matched: number;
  tools: Array<{
    name: string;
    description: string;
    nokyma_binding?: string;
  }>;
}

export interface NokymaExecutorOptions {
  nokymacBin?: string;
  catalog?: string;
  allowedCaps?: string[];
  maxSteps?: number;
  maxMemBytes?: number;
  auditLog?: string;
}

export class NokymaExecutor {
  constructor(options?: NokymaExecutorOptions);
  start(): void;
  close(): Promise<void>;
  initialize(): Promise<Record<string, unknown>>;
  search(query?: string, limit?: number): Promise<SearchResult>;
  inspectPermissions(code: string, fnName?: string): Promise<ExecutorResult>;
  execute(code: string, opts?: { function?: string; dryRun?: boolean }): Promise<ExecutorResult>;
}
