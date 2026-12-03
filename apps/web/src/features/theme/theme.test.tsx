import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { parseTheme } from "./theme";
import { ThemePicker } from "./theme-picker";

afterEach(cleanup);

it("rejects unknown cookie values", () => {
  expect(parseTheme("dark")).toBe("dark");
  expect(parseTheme('"><script>')).toBe("system");
  expect(parseTheme(undefined)).toBe("system");
});

it("applies and remembers the choice", async () => {
  render(<ThemePicker initial="system" />);
  const select = screen.getByLabelText("Theme");

  await userEvent.selectOptions(select, "Dark");
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(document.cookie).toContain("theme=dark");

  await userEvent.selectOptions(select, "System");
  expect(document.documentElement.dataset.theme).toBeUndefined();
});
