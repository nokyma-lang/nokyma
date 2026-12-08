export interface BucketStep {
  readonly allowed: boolean;
  readonly remaining: number;
}

export function consumeBucket(
  currentTokens: number,
  capacity: number,
  refillPerSec: number,
  elapsedSec: number,
  cost: number,
): BucketStep {
  const eff = Math.max(0, elapsedSec);
  const available = Math.min(capacity, currentTokens + eff * refillPerSec);
  if (cost <= 0 || available < cost) {
    return { allowed: false, remaining: available };
  }
  return { allowed: true, remaining: available - cost };
}
