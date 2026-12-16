import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText, visibleText } from "../test/humanText";
import {
  NotificationsPage,
  type NotificationDocument,
} from "./NotificationsPage";

// NotificationsPage.tsx l.108, which its own tests do not reach: the Cleared list shrinking under
// the page shown (its last entry gone elsewhere, such as the document deleted in the library while
// the page is open). The page before is shown, and the page asked for follows it, so the list does
// not jump back to the later page when it grows again.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => setLocaleOverride(null));

const DAY = 86_400_000;
const seen = (n: number): NotificationDocument[] =>
  Array.from({ length: n }, (_, i) => ({
    id: `FAKE seen-${i + 1}`,
    name: `FAKE seen ${i + 1}.pdf`,
    filedAtMs: Date.UTC(2026, 0, 1) + i * DAY,
  }));
const page = (documents: NotificationDocument[]) => (
  <NotificationsPage
    focusOnOpen={false}
    needsYou={[]}
    putOff={[]}
    newDocuments={{
      documents: [],
      onOpen: () => {},
      onClear: () => {},
      onClearAll: () => {},
    }}
    cleared={{ documents, onOpen: () => {} }}
    onBack={() => {}}
  />
);
const cleared = () =>
  document.querySelector<HTMLDetailsElement>(".native-notifications-cleared")!;
const pageText = () =>
  visibleText(
    screen
      .getByRole("navigation", { name: humanText("Cleared: pages") })
      .querySelector(".native-notifications-page")?.textContent ?? "",
  );
const firstRow = () =>
  visibleText(
    within(within(cleared()).getAllByRole("list")[0])
      .getAllByRole("listitem")[0]
      .querySelector(".native-notifications-title")?.textContent ?? "",
  );

describe("Notifications page: the Cleared list shrinks under its page", () => {
  it("shows the page before, and stays there when the list grows again", async () => {
    const user = userEvent.setup();
    const { rerender } = render(page(seen(41)));
    await user.click(cleared().querySelector("summary")!);
    const next = () =>
      within(
        screen.getByRole("navigation", { name: humanText("Cleared: pages") }),
      ).getByRole("button", { name: "Next page" });
    await user.click(next());
    await user.click(next());
    expect(pageText()).toBe("Page 3 of 3");
    expect(firstRow()).toBe("FAKE seen 1.pdf");
    // The oldest is gone: 40, two full pages.
    rerender(page(seen(41).slice(1)));
    expect(pageText()).toBe("Page 2 of 2");
    expect(firstRow()).toBe("FAKE seen 21.pdf");
    // One more arrives: page 2 of 3 still, not back to page 3.
    rerender(page(seen(41)));
    expect(pageText()).toBe("Page 2 of 3");
    expect(firstRow()).toBe("FAKE seen 21.pdf");
  });
});
