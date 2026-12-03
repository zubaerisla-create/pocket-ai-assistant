import { expect, it } from "vitest";
import { contentSecurityPolicy } from "./csp";

it("is strict in production", () => {
  const policy = contentSecurityPolicy("abc", false);
  expect(policy).toContain("'nonce-abc'");
  expect(policy).not.toContain("unsafe");
  expect(policy).toContain("frame-ancestors 'none'");
});
