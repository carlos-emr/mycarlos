import { expect, test, type Locator, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import { atLargeText } from "./support/textSize";
import {
  FAKE_CLINIC_DOCUMENT,
  fakeVaultWith,
  sidebar,
} from "./support/vaultFake";

// Details of a clinic document waiting in Shared with me has every action the dialog can offer
// (#724): Move to and Move, File under, Hide, the reading aid, Read, Prepare text for an AI and
// Save a copy. None may be cut off, overlap or need sideways scrolling, and each row of buttons
// fills the dialog's width. FAKE data only.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);

const ACTIONS = [
  en("fileUnder.button"),
  en("interface.RecordDetails.hide"),
  en("readingAid.open"),
  en("interface.RecordDetails.read"),
  en("interface.RecordDetails.anonymizeText"),
  en("interface.RecordDetails.saveACopyToThisComputer"),
];

async function openFullDetails(page: Page) {
  await fakeVaultWith(page, {
    start: "unlocked",
    portal: "linked",
    readingAid: true,
    clinicPatient: { name: "FAKE Maya J Example", birthDate: "2015-04-17" },
    people: [{ displayName: "FAKE Maya" }],
  });
  await page.goto("/");
  // A narrow window swaps the sidebar's buttons for a Section menu.
  const menu = page.getByRole("combobox", { name: "Section" });
  const button = sidebar(page).getByRole("button", {
    name: en("interface.LibrarySidebar.sharedWithMe"),
    exact: true,
  });
  await expect(menu.or(button).first()).toBeVisible();
  if (await menu.isVisible()) await menu.selectOption("shared");
  else await button.click();
  await page
    .getByRole("button", { name: en("portal.check"), exact: true })
    .click();
  await page
    .getByRole("button", { name: FAKE_CLINIC_DOCUMENT, exact: true })
    .click();
  const details = page.getByRole("dialog", {
    name: FAKE_CLINIC_DOCUMENT,
    exact: true,
  });
  await expect(details).toBeVisible();
  return details;
}

/** The action row's buttons as rows, top to bottom, and what is wrong with them. */
function measure(details: Locator) {
  return details.locator("footer").evaluate((footer) => {
    const dialog = footer.closest<HTMLElement>(".record-dialog")!;
    const box = footer.getBoundingClientRect();
    const style = getComputedStyle(footer);
    const start = box.left + parseFloat(style.paddingLeft);
    const end = box.right - parseFloat(style.paddingRight);
    const buttons = [
      ...footer.querySelectorAll<HTMLElement>(":scope > button"),
    ].map((button) => {
      const rect = button.getBoundingClientRect();
      return {
        name: button.textContent!.trim(),
        left: rect.left,
        right: rect.right,
        top: rect.top,
        bottom: rect.bottom,
        cut:
          button.scrollWidth > button.clientWidth + 1 ||
          button.scrollHeight > button.clientHeight + 1,
      };
    });
    const rows: (typeof buttons)[] = [];
    for (const button of buttons) {
      const row = rows.find((r) => Math.abs(r[0].top - button.top) < 2);
      if (row) row.push(button);
      else rows.push([button]);
    }
    const problems: string[] = [];
    if (dialog.scrollWidth > dialog.clientWidth + 1)
      problems.push("the dialog scrolls sideways");
    for (const button of buttons) {
      if (button.cut) problems.push(`${button.name}: words cut off`);
      if (button.left < start - 1 || button.right > end + 1)
        problems.push(`${button.name}: outside the row`);
      for (const other of buttons)
        if (
          other !== button &&
          other.left < button.right - 1 &&
          button.left < other.right - 1 &&
          other.top < button.bottom - 1 &&
          button.top < other.bottom - 1
        )
          problems.push(`${button.name}: overlaps ${other.name}`);
    }
    for (const row of rows) {
      const names = row.map((button) => button.name).join(", ");
      const left = Math.min(...row.map((button) => button.left));
      const right = Math.max(...row.map((button) => button.right));
      if (left > start + 2 || right < end - 2)
        problems.push(`the row "${names}" leaves a gap at one end`);
    }
    return {
      problems,
      names: buttons.map((button) => button.name),
      rows: rows.length,
      moveTo: footer.querySelector("select")!.getBoundingClientRect().width,
    };
  });
}

async function expectTidy(details: Locator) {
  const found = await measure(details);
  expect(found.names).toEqual(ACTIONS);
  expect(found.problems).toEqual([]);
  expect(found.moveTo, "the Move to list's width").toBeGreaterThanOrEqual(150);
  return found;
}

test("Every Details action fits at the usual text size", async ({
  page,
  isMobile,
}, testInfo) => {
  const details = await openFullDetails(page);
  const found = await expectTidy(details);
  // On a computer's window all the actions under Move to are one row.
  if (!isMobile) expect(found.rows).toBe(1);
  await testInfo.attach("details", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await expectOnlyFakedCommands(page);
});

test("Every Details action fits at 200% text size", async ({
  page,
}, testInfo) => {
  await atLargeText(page);
  const details = await openFullDetails(page);
  await expectTidy(details);
  await details.locator("footer").scrollIntoViewIfNeeded();
  await testInfo.attach("details at 200%", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await expectOnlyFakedCommands(page);
});

test("Every Details action fits in a narrower computer window", async ({
  page,
  isMobile,
}) => {
  test.skip(isMobile, "the phone project has its own narrow window");
  await page.setViewportSize({ width: 720, height: 800 });
  const details = await openFullDetails(page);
  await expectTidy(details);
  await expectOnlyFakedCommands(page);
});
