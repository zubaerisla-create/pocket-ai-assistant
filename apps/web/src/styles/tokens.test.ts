import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(path.join(process.cwd(), "src/styles/tokens.css"), "utf8");

function tokens(selector: string): Record<string, string> {
  const start = css.indexOf(selector);
  if (start < 0) throw new Error(`missing ${selector}`);
  const block = css.slice(css.indexOf("{", start), css.indexOf("}", start));
  return Object.fromEntries(
    [...block.matchAll(/--([\w-]+): (#[0-9a-f]{6})/g)].map((match) => [match[1], match[2]]),
  );
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5]
    .map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a = "", b = ""): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

describe.each(['[data-theme="light"]', '[data-theme="dark"]'])("%s", (selector) => {
  const t = tokens(selector);
  const pairs = ["bg", "surface", "sidebar"].flatMap((back) =>
    ["text", "text-muted", "accent", "danger"].map((front) => [front, back] as const),
  );
  it.each([...pairs, ["on-accent", "accent"] as const])("%s on %s is readable", (front, back) => {
    expect(contrast(t[front], t[back])).toBeGreaterThanOrEqual(4.5);
  });
});

it("automatic dark matches chosen dark", () => {
  expect(tokens(":root:not([data-theme])")).toEqual(tokens('[data-theme="dark"]'));
});
