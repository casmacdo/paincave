import { describe, expect, it } from "vitest";

import en from "../locales/en.json";
import frCa from "../locales/fr-CA.json";

function flatten(value: unknown, prefix = ""): string[] {
  if (typeof value !== "object" || value === null) {
    return prefix ? [prefix] : [];
  }
  const record = value as Record<string, unknown>;
  return Object.entries(record).flatMap(([key, child]) => {
    const next = prefix ? `${prefix}.${key}` : key;
    return typeof child === "object" && child !== null
      ? flatten(child, next)
      : [next];
  });
}

describe("localization", () => {
  it("keeps fr-CA and en key sets identical", () => {
    const frKeys = flatten(frCa).sort();
    const enKeys = flatten(en).sort();

    expect(frKeys).toEqual(enKeys);
    expect(frKeys.length).toBeGreaterThan(0);
  });
});
