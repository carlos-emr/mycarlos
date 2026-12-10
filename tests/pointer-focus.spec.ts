import { messagePattern, translate } from "./support/fluent";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { expectOnlyFakedCommands, fakeVault } from "./support/a11y";
import { addButton } from "./support/menus";

// #90 puts focus back for keyboard users (keyboard-walk.spec.ts). A click or
// tap in WebKit (macOS, iOS) does not focus the button pressed and takes focus
// from whatever had it, so after a pointer action focus is on the page itself.
// It must stay there, and the page must not scroll: no jump to the heading or
// to a control used earlier. Chromium focuses what it clicks, so the WebKit
// rule is put in before each real click (desktop) or tap (phone).
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    document.addEventListener(
      "mousedown",
      (event) => {
        const field =
          "textarea, input:not([type=button], [type=checkbox], [type=radio], [type=submit], [type=file])";
        if (event.target instanceof Element && event.target.closest(field))
          return;
        event.preventDefault();
        if (document.activeElement instanceof HTMLElement)
          document.activeElement.blur();
      },
      true,
    );
  });
});

const press = (target: Locator) =>
  test.info().project.use.hasTouch ? target.tap() : target.click();

/** Long enough for a recovery frame, and a scroll, to have happened. */
const settle = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() =>
          requestAnimationFrame(() => setTimeout(resolve, 400)),
        ),
      ),
  );

const focusOnPage = async (page: Page) =>
  expect(
    await page.evaluate(() => {
      const focused = document.activeElement;
      return !focused || focused === document.body
        ? "the page"
        : `${focused.tagName} ${focused.getAttribute("aria-label") ?? focused.textContent?.trim()}`;
    }),
    "focus after the pointer action",
  ).toBe("the page");

/** Forty more documents in an unlocked vault, in the folders given (none:
 * at the top). */
async function fortyMore(page: Page, folderIds: string[] = []) {
  await fakeVault(page, "unlocked");
  await page.addInitScript((folderIds) => {
    const internals = Reflect.get(window, "__TAURI_INTERNALS__");
    const invoke = internals.invoke;
    internals.invoke = async (command: string, args?: unknown) => {
      const result = await invoke(command, args);
      if (command === "vault_snapshot")
        for (let i = 0; i < 40; i++)
          result.records.push({
            id: `many${i}`,
            profileId: "profile",
            folderIds,
            displayName: `FAKE Many ${String(i).padStart(2, "0")}.pdf`,
            sourceLabel: "Manual import — unverified",
            mediaType: "application/pdf",
            plaintextSize: 10,
            importedAtMs: 100 + i,
            available: true,
          });
      return result;
    };
  }, folderIds);
}

/** How far down the list has been scrolled: the list's own region on a wide window (the head
 * stays in view there), the page on a phone. */
const scrolledDown = (page: Page) =>
  page.evaluate(() => {
    const region = document.querySelector(".library-list-scroll");
    return region && getComputedStyle(region).overflowY === "auto"
      ? region.scrollTop
      : window.scrollY;
  });

/** Forty more documents, scrolled down to the last of them. */
async function longList(page: Page) {
  await fortyMore(page);
  await page.goto("/");
  const heading = page.getByRole("heading", { name: "My records", level: 1 });
  await expect(heading).toBeVisible();
  const documents = page.getByRole("button", { name: /^FAKE Many \d+\.pdf$/ });
  await expect(documents).toHaveCount(40);
  const target = documents.last();
  await target.scrollIntoViewIfNeeded();
  return { heading, target };
}

const keepsPlace = async (
  page: Page,
  target: Locator,
  before: number | undefined,
) => {
  expect(
    (await target.boundingBox())?.y,
    "where the document is on screen",
  ).toBeCloseTo(before ?? NaN, 0);
  // Still scrolled down: nothing jumped back to the top or to the heading.
  expect(
    await scrolledDown(page),
    "how far the list is scrolled",
  ).toBeGreaterThan(0);
};

test("closing a document's details far down a long list keeps the place (#90)", async ({
  page,
}) => {
  const { target } = await longList(page);
  await settle(page);
  expect(await scrolledDown(page)).toBeGreaterThan(0);
  const before = (await target.boundingBox())?.y;

  await press(target);
  const details = page.getByRole("dialog");
  await expect(details).toBeVisible();
  await press(details.getByRole("button", { name: "Close document details" }));
  await expect(details).toBeHidden();
  await settle(page);

  await keepsPlace(page, target, before);
  await focusOnPage(page);
  await expectOnlyFakedCommands(page);
});

// How an action starts decides: a key that only ends it is no keyboard use.
test("Escape closing details opened with a pointer keeps the place (#90)", async ({
  page,
}) => {
  const { target } = await longList(page);
  await settle(page);
  expect(await scrolledDown(page)).toBeGreaterThan(0);
  const before = (await target.boundingBox())?.y;

  await press(target);
  const details = page.getByRole("dialog");
  await expect(details).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(details).toBeHidden();
  await settle(page);

  await keepsPlace(page, target, before);
  await focusOnPage(page);
  await expectOnlyFakedCommands(page);
});

test("a key that keeps the vault open after pointer use keeps the place (#90)", async ({
  page,
}) => {
  await page.clock.install();
  const { target } = await longList(page);
  await page.clock.runFor(1000);
  await press(target);
  const details = page.getByRole("dialog");
  await press(details.getByRole("button", { name: "Close document details" }));
  await expect(details).toBeHidden();
  await page.clock.runFor(1000);
  expect(await scrolledDown(page)).toBeGreaterThan(0);
  const before = (await target.boundingBox())?.y;

  // Idle until the warning, 30 seconds before the five-minute lock. Any key
  // keeps the vault open; Shift is the one least like keyboard use.
  await page.clock.runFor(4.5 * 60_000 + 1000);
  const warning = page.getByRole("alertdialog");
  await expect(warning).toBeVisible();
  await page.keyboard.press("Shift");
  await expect(warning).toBeHidden();
  await page.clock.runFor(1000);

  await keepsPlace(page, target, before);
  await focusOnPage(page);
  await expectOnlyFakedCommands(page);
});

test("after typing in Search, pointer actions leave focus on the page (#90)", async ({
  page,
}) => {
  await fakeVault(page, "unlocked");
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "My records", level: 1 }),
  ).toBeVisible();
  const search = page.getByRole("searchbox", {
    name: translate("en", "interface.search.all", { location: "My records" }),
  });
  await press(search);
  await expect(search).toBeFocused();
  await page.keyboard.type("Letter");

  // The Add document menu: press the button, then its import item.
  const importer = addButton(page);
  await press(importer);
  await press(
    page.getByRole("menuitem", {
      name: "Import PDFs, pictures or videos",
      exact: true,
    }),
  );
  await expect(
    page.getByText(
      messagePattern("en", "interface.notice.imported", { count: 1 }),
    ),
  ).toBeVisible();
  await expect(importer).toBeEnabled();
  await settle(page);
  await focusOnPage(page);

  await press(
    page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
  );
  const details = page.getByRole("dialog", { name: "FAKE Letter.pdf" });
  await expect(details).toBeVisible();
  await press(details.getByRole("button", { name: "Close document details" }));
  await expect(details).toBeHidden();
  await settle(page);
  await focusOnPage(page);
  await expectOnlyFakedCommands(page);
});

// Opening a folder or place is not an in-page action: it may put focus on the
// new page's heading for every input, mouse and touch included, so a screen
// reader says where the user now is. Either that heading or the page itself
// is fine; any other control is not. Left on the page, nothing may scroll it;
// on the heading, the page may only scroll as far as showing that heading.
// The folder is long, so a scroll away from its heading would hide it.
test("opening a folder with a pointer leaves focus on the new heading or the page (#90)", async ({
  page,
}) => {
  await fortyMore(page, ["letters"]);
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "My records", level: 1 }),
  ).toBeVisible();
  const opener = page.getByRole("button", {
    name: translate("en", "library.folder.open", { name: "FAKE Letters" }),
  });
  // A tap scrolls the folder into view first (phone): measure from there.
  await opener.scrollIntoViewIfNeeded();
  await settle(page);
  // What scrolls the page: on a wide window the pane beside the sidebar (the window holds
  // still), on a narrow one the window.
  const scrolled = () =>
    page.evaluate(() => {
      const pane = document.querySelector<HTMLElement>(".library-main");
      const own = pane && getComputedStyle(pane).overflowY === "auto";
      const scroller = own
        ? pane
        : (document.scrollingElement ?? document.documentElement);
      return {
        y: scroller.scrollTop,
        furthest: scroller.scrollHeight - scroller.clientHeight,
      };
    });
  const before = (await scrolled()).y;
  await press(opener);
  const heading = page.getByRole("heading", { name: "FAKE Letters", level: 1 });
  await expect(heading).toBeVisible();
  await settle(page);

  const focus = await page.evaluate(() => {
    const focused = document.activeElement;
    if (!focused || focused === document.body) return "the page";
    if (focused.matches("h1"))
      return `the heading ${focused.textContent?.trim()}`;
    return `${focused.tagName} ${focused.getAttribute("aria-label") ?? focused.textContent?.trim()}`;
  });
  expect(focus, "focus after opening the folder").toMatch(
    /^(the page|the heading FAKE Letters)$/,
  );
  if (focus === "the page") {
    const after = await scrolled();
    // A shorter new page can't stay scrolled as far down, and that's all.
    expect(after.y, "page scroll").toBeCloseTo(
      Math.min(before, after.furthest),
      0,
    );
  } else await expect(heading).toBeInViewport();
  await expectOnlyFakedCommands(page);
});

// Main's behaviour, kept: the recovery key setup's opener, the unlock screen,
// is gone when it closes, so it asks for the heading however it was used.
test("putting off the recovery key offer with a pointer focuses the heading", async ({
  page,
}) => {
  await fakeVault(page, "locked", { recoveryKey: false });
  await page.goto("/");
  await page.getByLabel("Vault username", { exact: true }).fill("Main");
  await press(page.getByLabel("Passphrase", { exact: true }));
  await page.keyboard.type("FAKE passphrase for the fake");
  await press(page.getByRole("button", { name: "Unlock", exact: true }));
  const offer = page.getByRole("dialog");
  await expect(offer).toBeVisible();
  await press(offer.getByRole("button", { name: "Set up later" }));
  await expect(offer).toBeHidden();
  await expect(
    page.getByRole("heading", { name: "My records", level: 1 }),
  ).toBeFocused();
  await expectOnlyFakedCommands(page);
});
