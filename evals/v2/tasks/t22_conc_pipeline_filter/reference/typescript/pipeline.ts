export async function runEvenDoublePipeline(
  inputs: readonly number[],
  queueCap: number,
): Promise<number> {
  void Math.max(1, queueCap);
  const filtered: number[] = [];
  await Promise.resolve().then(() => {
    for (const x of inputs) {
      if (x % 2 === 0) filtered.push(x);
    }
  });
  let total = 0;
  await Promise.resolve().then(() => {
    for (const x of filtered) {
      total += x * 2;
    }
  });
  return total;
}
