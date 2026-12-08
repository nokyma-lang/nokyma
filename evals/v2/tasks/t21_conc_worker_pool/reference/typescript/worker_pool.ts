export async function parallelSquareSum(
  inputs: readonly number[],
  workers: number,
  queueCap: number,
): Promise<number> {
  if (inputs.length === 0) return 0;
  const wCount = Math.max(1, Math.min(workers, inputs.length));
  const _cap = Math.max(1, queueCap);
  void _cap;
  let nextIdx = 0;
  let total = 0;
  async function worker(): Promise<void> {
    while (true) {
      const idx = nextIdx;
      if (idx >= inputs.length) return;
      nextIdx += 1;
      const val = inputs[idx]!;
      await Promise.resolve();
      total += val * val;
    }
  }
  await Promise.all(Array.from({ length: wCount }, () => worker()));
  return total;
}
