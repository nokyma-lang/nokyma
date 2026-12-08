import { extractParam, matchRoute } from "./matcher.js";

export function parseQueryValue(path: string, key: string): string {
  const idx = path.indexOf("?");
  if (idx < 0) return "";
  const query = path.slice(idx + 1);
  for (const pair of query.split("&")) {
    const eq = pair.indexOf("=");
    if (eq > 0 && pair.slice(0, eq) === key) {
      return pair.slice(eq + 1);
    }
  }
  return "";
}

export function resolvePetRequest(path: string): string {
  if (!matchRoute("/pets/:id", path)) {
    return "not_found";
  }
  const id = extractParam("/pets/:id", path, "id");
  const lang = parseQueryValue(path, "lang") || "en";
  return `pet:${id}:${lang}`;
}
