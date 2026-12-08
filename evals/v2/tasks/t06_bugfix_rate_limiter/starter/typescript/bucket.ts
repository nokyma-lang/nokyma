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
  const available = currentTokens + elapsedSec * refillPerSec;
  return { allowed: true, remaining: available - cost };
}
