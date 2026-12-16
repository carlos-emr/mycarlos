import { expect, test, type Page } from "@playwright/test";
import {
  expectOnlyFakedCommands,
  screenReaderSmoke,
  walk,
} from "./support/a11y";
import { translate } from "./support/fluent";
import { fakeVaultWith, myRecords } from "./support/vaultFake";

// Keyboard only (#70), the screens keyboard-walk.spec.ts does not reach: Shared with me, with files
// shared to myCarlos in a library linked to a clinic (#61), the Notifications page, and Security with a linked clinic
// (Connected clinics). On each, Tab reaches every control in page order, each shows its focus and
// is not hidden, and Tab and Shift+Tab go all the way round (walk() in support/a11y.ts); the
// screen-reader smoke check reads names, headings and the words that lead each name. Each screen
// is reached from the keyboard. English only. The native side is faked.
//
// How many documents: enough that the list scrolls and the new list has a second page, and few
// enough for one Tab round. Each document is three Tab stops (Select, its name, Details), and
// walk() gives up after 150 presses, so a walk over hundreds of documents is not a walk of the
// screen but of the list. Long lists are checked in keyboard-walk-long-library.spec.ts.

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no keyboard Tab order to walk",
  );
  // A Tab round over a library of many documents takes a while on a loaded machine.
  test.setTimeout(240_000);
});

const NEW = 22;
const SEEN = 4;
/** A Notifications list shows this many a page (NOTIFICATIONS_PAGE_SIZE). */
const PAGE = 20;

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

/** Opens a sidebar or title-bar button from the keyboard: focus it, then Enter. */
async function byKeyboard(page: Page, name: string | RegExp) {
  const button = page
    .getByRole("button", { name, exact: typeof name === "string" })
    .first();
  await button.focus();
  await page.keyboard.press("Enter");
}

/** Files shared to myCarlos from outside, which the library files under Shared with me. */
const SHARED = ["FAKE Shared 1.pdf", "FAKE Shared 2.pdf", "FAKE Shared 3.pdf"];

async function openLinkedLibrary(page: Page, received: string[] = []) {
  await fakeVaultWith(page, {
    start: "unlocked",
    portal: "linked",
    newClinicDocuments: NEW,
    seenClinicDocuments: SEEN,
    received,
  });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
}

test("Shared with me, with a linked clinic's documents, works from the keyboard alone", async ({
  page,
}) => {
  await openLinkedLibrary(page, SHARED);
  // The linked clinic's documents go to My records; Shared with me holds what was shared to
  // myCarlos, added as soon as the unlocked library asks.
  await expect(
    page.getByText(
      en("interface.notice.sharedAdded", { count: SHARED.length }),
      { exact: true },
    ),
  ).toBeVisible();
  // Not anchored: with new files the name is "Shared with me, 3 new", each part in Fluent's
  // isolation marks, so it starts with U+2068, not the word.
  await byKeyboard(page, /Shared with me/);
  await expect(
    page.getByRole("heading", { level: 1, name: "Shared with me" }),
  ).toBeVisible();
  await expect(page.locator(".record-open").first()).toBeVisible();
  await walk(page, "Shared with me");
  await screenReaderSmoke(page, "Shared with me");
  await expectOnlyFakedCommands(page);
});

// fixme (#763): on its own page the bell's aria-current outline outranks :focus-visible, so focus
// changes nothing visible on it (WCAG 2.4.7); the walk reports it.
test.fixme(
  "the Notifications page, with new clinic documents waiting, works from the keyboard alone",
  async ({ page }) => {
    await openLinkedLibrary(page);
    await byKeyboard(page, /^Notifications/);
    const heading = page.getByRole("heading", {
      level: 1,
      name: "Notifications",
    });
    // Opening the page puts focus on its heading, where a screen reader starts reading.
    await expect(heading).toBeFocused();
    await expect(
      page
        .getByRole("region", { name: "New from your clinic" })
        .getByRole("listitem"),
    ).toHaveCount(PAGE);
    await walk(page, "Notifications");
    await screenReaderSmoke(page, "Notifications");
    await expectOnlyFakedCommands(page);
  },
);

test("Security with a linked clinic (Connected clinics) works from the keyboard alone", async ({
  page,
}) => {
  await openLinkedLibrary(page);
  await byKeyboard(page, "Security");
  await expect(
    page.getByRole("heading", { level: 1, name: "Security" }),
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: en("portal.title"), exact: true }),
  ).toBeVisible();
  await walk(page, "Security, a clinic linked");
  await screenReaderSmoke(page, "Security, a clinic linked");
  await expectOnlyFakedCommands(page);
});
