import assert from "node:assert/strict";
import test from "node:test";
import { negotiateLocale } from "../src/locale_neg.js";

test("t18 negotiates highest q with prefix fallback", () => {
  const sup = ["en", "es", "de"];
  assert.equal(negotiateLocale("fr-CH, es-MX;q=0.9, en;q=0.8", sup, "en"), "es");
  assert.equal(negotiateLocale("es;q=0, de;q=0.5", sup, "en"), "de");
  assert.equal(negotiateLocale("ja, ko;q=0.9", sup, "en"), "en");
});
