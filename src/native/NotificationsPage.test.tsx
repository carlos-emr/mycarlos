import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText, visibleText } from "../test/humanText";
import {
  NotificationsPage,
  type NotificationDocument,
} from "./NotificationsPage";

beforeEach(() => setLocaleOverride("en"));
afterEach(() => setLocaleOverride(null));

const DAY = 86_400_000;
/** `n` FAKE clinic documents, note 1 filed first. */
const documents = (n: number, name = "FAKE note"): NotificationDocument[] =>
  Array.from({ length: n }, (_, i) => ({
    id: `${name}-${i + 1}`,
    name: `${name} ${i + 1}.pdf`,
    filedAtMs: Date.UTC(2026, 0, 1) + i * DAY,
  }));

/** The page as the library holds it: Clear takes a document off the new list. */
function Library({
  fresh,
  seen = 0,
  needsYou = [],
  putOff = [],
}: {
  fresh: number;
  seen?: number;
  needsYou?: ReactNode[];
  putOff?: string[];
}) {
  const [waiting, setWaiting] = useState(() => documents(fresh));
  const [cleared] = useState(() => documents(seen, "FAKE seen"));
  return (
    <NotificationsPage
      focusOnOpen={false}
      needsYou={needsYou}
      putOff={putOff}
      newDocuments={{
        documents: waiting,
        onOpen: () => {},
        onClear: (id) => setWaiting((all) => all.filter((d) => d.id !== id)),
        onClearAll: () => setWaiting([]),
      }}
      cleared={{ documents: cleared, onOpen: () => {} }}
      onBack={() => {}}
    />
  );
}

const newList = () =>
  screen.getByRole("region", { name: "New from your clinic" });
const rowsOf = (element: HTMLElement) =>
  within(within(element).getAllByRole("list")[0]).queryAllByRole("listitem");
const rowNames = (element: HTMLElement) =>
  rowsOf(element).map((row) =>
    visibleText(
      row.querySelector(".native-notifications-title")?.textContent ?? "",
    ),
  );
const pager = (list: string) =>
  screen.queryByRole("navigation", { name: humanText(`${list}: pages`) });
const pageText = (list: string) =>
  visibleText(
    pager(list)?.querySelector(".native-notifications-page")?.textContent ?? "",
  );
const headingCount = (element: HTMLElement) =>
  element.querySelector(".native-notifications-count")?.textContent;

describe("Notifications page: long lists are paged", () => {
  it("with nothing waiting, says so and draws no list and no pages", () => {
    render(<Library fresh={0} />);
    expect(screen.getByText("Nothing is waiting.")).toBeVisible();
    expect(
      screen.queryByRole("region", { name: "New from your clinic" }),
    ).toBeNull();
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  it.each([1, 20])(
    "with %i new document(s), lists every one and shows no pages",
    (n) => {
      render(<Library fresh={n} />);
      expect(rowsOf(newList())).toHaveLength(n);
      expect(headingCount(newList())).toBe(String(n));
      expect(pager("New from your clinic")).toBeNull();
    },
  );

  it("with 21, shows 20, then the 21st on page 2, with the focus on the list heading", async () => {
    const user = userEvent.setup();
    render(<Library fresh={21} />);
    expect(rowsOf(newList())).toHaveLength(20);
    expect(headingCount(newList())).toBe("21");
    expect(pageText("New from your clinic")).toBe("Page 1 of 2");
    expect(
      screen.getByRole("button", { name: "Previous page" }),
    ).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Next page" }));
    expect(rowNames(newList())).toEqual(["FAKE note 21.pdf"]);
    expect(pageText("New from your clinic")).toBe("Page 2 of 2");
    expect(screen.getByRole("button", { name: "Next page" })).toBeDisabled();
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: "New from your clinic" }),
    );
    // The count stays the total, not the page.
    expect(headingCount(newList())).toBe("21");

    await user.click(screen.getByRole("button", { name: "Previous page" }));
    expect(rowNames(newList())[0]).toBe("FAKE note 1.pdf");
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: "New from your clinic" }),
    );
  });

  it("clearing the only entry of the last page shows the page before", async () => {
    const user = userEvent.setup();
    render(<Library fresh={21} />);
    await user.click(screen.getByRole("button", { name: "Next page" }));
    await user.click(
      screen.getByRole("button", {
        name: humanText("Clear, FAKE note 21.pdf"),
      }),
    );
    expect(rowsOf(newList())).toHaveLength(20);
    expect(rowNames(newList())[0]).toBe("FAKE note 1.pdf");
    expect(headingCount(newList())).toBe("20");
    expect(pager("New from your clinic")).toBeNull();
  });

  it("with 500, draws one page of 20 rows and walks the pages in order", async () => {
    const user = userEvent.setup();
    render(<Library fresh={500} />);
    expect(rowsOf(newList())).toHaveLength(20);
    expect(headingCount(newList())).toBe("500");
    expect(pageText("New from your clinic")).toBe("Page 1 of 25");
    await user.click(screen.getByRole("button", { name: "Next page" }));
    await user.click(screen.getByRole("button", { name: "Next page" }));
    expect(pageText("New from your clinic")).toBe("Page 3 of 25");
    expect(rowNames(newList())).toEqual(
      Array.from({ length: 20 }, (_, i) => `FAKE note ${41 + i}.pdf`),
    );
  });

  it("with 2,000 new and 2,000 cleared, draws one page of each and no more", () => {
    const { container } = render(<Library fresh={2000} seen={2000} />);
    expect(
      container.querySelectorAll(".native-notifications-row"),
    ).toHaveLength(40);
    expect(pageText("New from your clinic")).toBe("Page 1 of 100");
    expect(pageText("Cleared")).toBe("Page 1 of 100");
    expect(headingCount(newList())).toBe("2000");
  });

  it("clearing the last entry on a later page of 500 keeps that page while it has entries", async () => {
    const user = userEvent.setup();
    render(<Library fresh={500} />);
    for (let i = 0; i < 24; i += 1)
      await user.click(screen.getByRole("button", { name: "Next page" }));
    expect(pageText("New from your clinic")).toBe("Page 25 of 25");
    await user.click(
      screen.getByRole("button", {
        name: humanText("Clear, FAKE note 500.pdf"),
      }),
    );
    expect(pageText("New from your clinic")).toBe("Page 25 of 25");
    expect(rowsOf(newList())).toHaveLength(19);
    // Clearing the rest of that page leaves 480: the page before, full.
    for (let n = 499; n >= 481; n -= 1)
      await user.click(
        screen.getByRole("button", {
          name: humanText(`Clear, FAKE note ${n}.pdf`),
        }),
      );
    expect(pageText("New from your clinic")).toBe("Page 24 of 24");
    expect(rowNames(newList()).at(-1)).toBe("FAKE note 480.pdf");
  });
});

describe("Notifications page: the Cleared list", () => {
  const cleared = () =>
    document.querySelector<HTMLDetailsElement>(
      ".native-notifications-cleared",
    )!;
  const summary = () => cleared().querySelector("summary")!;

  it("pages the documents newest first, and starts again at page 1 when reopened", async () => {
    const user = userEvent.setup();
    render(<Library fresh={0} seen={45} />);
    expect(headingCount(summary() as unknown as HTMLElement)).toBe("45");
    await user.click(summary());
    expect(cleared().open).toBe(true);
    expect(rowNames(cleared())[0]).toBe("FAKE seen 45.pdf");
    expect(rowsOf(cleared())).toHaveLength(20);
    expect(pageText("Cleared")).toBe("Page 1 of 3");

    await user.click(
      within(pager("Cleared")!).getByRole("button", { name: "Next page" }),
    );
    expect(pageText("Cleared")).toBe("Page 2 of 3");
    expect(rowNames(cleared())[0]).toBe("FAKE seen 25.pdf");
    expect(document.activeElement).toBe(summary());

    await user.click(summary());
    expect(cleared().open).toBe(false);
    await user.click(summary());
    expect(pageText("Cleared")).toBe("Page 1 of 3");
    expect(rowNames(cleared())[0]).toBe("FAKE seen 45.pdf");
  });

  it("keeps the put-off reminders above its documents, on every page and not counted in the pages", async () => {
    const user = userEvent.setup();
    const line = "Backup reminder: back on 1/15/2027";
    render(<Library fresh={0} seen={21} putOff={[line]} />);
    expect(headingCount(summary() as unknown as HTMLElement)).toBe("22");
    await user.click(summary());
    expect(rowsOf(cleared())).toHaveLength(21);
    expect(pageText("Cleared")).toBe("Page 1 of 2");
    await user.click(
      within(pager("Cleared")!).getByRole("button", { name: "Next page" }),
    );
    expect(rowNames(cleared())).toEqual([line, "FAKE seen 1.pdf"]);
  });
});

describe("Notifications page: a put-off reminder that comes back", () => {
  const backupNote = (
    <div key="backup" role="note" aria-label="Backup">
      <p>FAKE: make a backup.</p>
      <button type="button">Not now</button>
    </div>
  );

  it("moves from Cleared to Needs you, beside a long paged list", () => {
    const line = "Backup reminder: back on 1/15/2027";
    const { rerender } = render(<Library fresh={500} putOff={[line]} />);
    expect(screen.queryByRole("region", { name: "Needs you" })).toBeNull();
    expect(screen.getByText(line)).toBeInTheDocument();

    // The snooze ends: the library passes the reminder in Needs you and no longer in Cleared.
    rerender(<Library fresh={500} needsYou={[backupNote]} putOff={[]} />);
    const needs = screen.getByRole("region", { name: "Needs you" });
    expect(within(needs).getByRole("note", { name: "Backup" })).toBeVisible();
    expect(screen.queryByText(line)).toBeNull();
    // Reminders are few and never paged; the documents keep their pages.
    expect(
      screen.queryByRole("navigation", { name: humanText("Needs you: pages") }),
    ).toBeNull();
    expect(pageText("New from your clinic")).toBe("Page 1 of 25");
  });
});
