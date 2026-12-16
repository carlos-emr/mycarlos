import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import {
  NotificationsPage,
  type NotificationDocument,
} from "./NotificationsPage";

// The Notifications page's scrolling list and its rows' Open, by themselves. The browser journey
// (tests/notifications-bell.spec.ts) presses PageDown, Home and End on a long list; these are the
// rest of what the list's own key handling decides: PageUp, keys held with a modifier, keys
// pressed on a row's button, a list too short to scroll, and what Open hands the library.
// FAKE data only.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => {
  cleanup();
  setLocaleOverride(null);
});

const DAY = 86_400_000;
const documents = (n: number): NotificationDocument[] =>
  Array.from({ length: n }, (_, i) => ({
    id: `FAKE-${i + 1}`,
    name: `FAKE note ${i + 1}.pdf`,
    filedAtMs: Date.UTC(2026, 0, 1) + i * DAY,
  }));

/** The page with `n` new documents; its list given a height (the app's style sheet is not
 * loaded here), so that 20 rows scroll inside a 200 px list. */
function page(n: number, { height = 200 }: { height?: number } = {}) {
  const onOpen = vi.fn();
  render(
    <NotificationsPage
      focusOnOpen={false}
      needsYou={[]}
      newDocuments={{
        documents: documents(n),
        onOpen,
        onClear: vi.fn(),
        onClearAll: vi.fn(),
      }}
      cleared={{ documents: [], onOpen: vi.fn() }}
      onBack={vi.fn()}
    />,
  );
  const list = screen.getByRole("region", { name: "Notifications" });
  list.style.height = `${height}px`;
  list.style.overflowY = "auto";
  return { list, onOpen };
}

/** Presses `key` on `target`; whether the page took it (prevented its default). */
const press = (
  target: HTMLElement,
  key: string,
  modifiers: Partial<
    Record<"altKey" | "ctrlKey" | "metaKey" | "shiftKey", boolean>
  > = {},
) => !fireEvent.keyDown(target, { key, ...modifiers });

describe("Notifications page: the list's own page keys", () => {
  it("moves a page at a time, keeping an eighth of the last page in view, and goes to the ends", () => {
    const { list } = page(20);
    expect(list.scrollHeight).toBeGreaterThan(list.clientHeight * 2);
    const step = list.clientHeight * 0.875;
    const bottom = list.scrollHeight - list.clientHeight;

    expect(press(list, "PageDown")).toBe(true);
    expect(list.scrollTop).toBeCloseTo(step, 0);
    expect(press(list, "PageDown")).toBe(true);
    expect(list.scrollTop).toBeCloseTo(Math.min(2 * step, bottom), 0);
    expect(press(list, "PageUp")).toBe(true);
    expect(list.scrollTop).toBeCloseTo(step, 0);
    expect(press(list, "End")).toBe(true);
    expect(list.scrollTop).toBeCloseTo(bottom, 0);
    expect(press(list, "Home")).toBe(true);
    expect(list.scrollTop).toBe(0);
  });

  it("leaves a key held with a modifier, and any other key, to the browser", () => {
    const { list } = page(20);
    for (const modifier of [
      "altKey",
      "ctrlKey",
      "metaKey",
      "shiftKey",
    ] as const)
      expect(press(list, "End", { [modifier]: true })).toBe(false);
    expect(press(list, "ArrowDown")).toBe(false);
    expect(press(list, " ")).toBe(false);
    expect(list.scrollTop).toBe(0);
  });

  it("leaves a page key pressed on a row's button to that button", () => {
    const { list } = page(20);
    const open = screen.getByRole("button", {
      name: humanText("Open, FAKE note 1.pdf"),
    });
    expect(press(open, "End")).toBe(false);
    expect(list.scrollTop).toBe(0);
  });

  it("leaves the keys alone when the list has nothing to scroll", () => {
    const { list } = page(1, { height: 2000 });
    expect(list.scrollHeight).toBeLessThanOrEqual(list.clientHeight);
    expect(press(list, "PageDown")).toBe(false);
    expect(press(list, "End")).toBe(false);
  });
});

describe("Notifications page: a row's Open", () => {
  it("hands the library that document's id, and only that one", () => {
    const { onOpen } = page(3);
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Open, FAKE note 2.pdf") }),
    );
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onOpen).toHaveBeenCalledWith("FAKE-2");
  });
});
