export function formatLogLine(level: string, message: string, secretKey: string, secretVal: string): string {
  return `{"level":"${level}","msg":"${message}","${secretKey}":"${secretVal}"}`;
}
