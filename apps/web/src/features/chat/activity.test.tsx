import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { ActivityPanel, linkCitations, SourceList } from "./activity";
import { withStep } from "./use-chat";

afterEach(cleanup);

const source = { n: 1, title: "Rates", url: "https://a.co/x", site: "a.co", quality: "trusted" };

it("links source numbers but leaves code and links alone", () => {
  expect(linkCitations("Rate is 122 [1]. See [2] and `a[1]` [1](x)", [source])).toBe(
    "Rate is 122 [\\[1\\]](<https://a.co/x>). See [2] and `a[1]` [1](x)",
  );
  expect(linkCitations("No [1]", [])).toBe("No [1]");
});

it("replaces a step with the same id", () => {
  const running = { id: "search", title: "Searching", detail: "", state: "running" as const };
  const once = withStep(null, running);
  const twice = withStep(once, { ...running, title: "Found 5", state: "done" });
  expect(twice.steps).toEqual([{ ...running, title: "Found 5", state: "done" }]);
});

it("shows the current step and opens to show all", async () => {
  const activity = {
    sources: [],
    steps: [
      { id: "route", title: "Understood the question", detail: "English", state: "done" as const },
      { id: "search", title: "Searching the internet", detail: "dollar", state: "running" as const, items: ["a.co"] },
    ],
  };
  render(<ActivityPanel activity={activity} running />);
  const toggle = screen.getByRole("button", { name: /Searching the internet…/ });
  expect(screen.queryByText("Understood the question")).toBeNull();
  await userEvent.click(toggle);
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect(screen.getByText("Understood the question")).toBeTruthy();
  expect(screen.getByText("a.co")).toBeTruthy();
});

it("keeps the sources closed until asked", async () => {
  render(<SourceList sources={[source]} />);
  expect(screen.queryByText("a.co")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: /1 source/ }));
  expect(screen.getByText("a.co")).toBeTruthy();
});
