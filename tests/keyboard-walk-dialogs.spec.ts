import { expect, test } from "@playwright/test";
import {
  dialogByKeyboard,
  expectOnlyFakedCommands,
  fakeVault,
  screenReaderSmoke,
  walk,
} from "./support/a11y";
import { addButton } from "./support/menus";

// Keyboard only (#70): dialogs the keyboard walks in keyboard-walk.spec.ts do not open. Each opens
// from the keyboard, takes the focus, keeps Tab and Shift+Tab inside it all the way round, shows
// the focus at every stop, names every control for a screen reader, and closes on Escape with the
// focus back where the patient was (dialogByKeyboard and walk() in support/a11y.ts, whose own
// controls are in a11y-helpers.spec.ts). The native side is faked. English only.

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no keyboard Tab order to walk",
  );
});

test("the Add file dialog works from the keyboard alone, and gives the focus back", async ({
  page,
}) => {
  await fakeVault(page, "unlocked");
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "My records" })).toBeVisible();
  await dialogByKeyboard(page, addButton(page), /^Add file$/);
  await expectOnlyFakedCommands(page);
});

// fixme (#763): Rename from the details opens the dialog inside a vault run, so its File name field
// is disabled (busy) when it mounts; the first focus goes to Cancel and stays there.
test.fixme(
  "renaming a document from its details works from the keyboard alone, and the details come back with the focus in them",
  async ({ page }) => {
    await fakeVault(page, "unlocked");
    await page.goto("/");
    await expect(
      page.getByRole("heading", { name: "My records" }),
    ).toBeVisible();
    const letter = page.getByRole("button", {
      name: "FAKE Letter.pdf",
      exact: true,
    });
    await letter.focus();
    await page.keyboard.press("Enter");
    const details = page.getByRole("dialog", { name: "FAKE Letter.pdf" });
    await expect(details).toBeVisible();
    await details.getByRole("button", { name: "Rename document" }).focus();
    await page.keyboard.press("Enter");

    // The rename takes the place of the details while it is open.
    const rename = page.getByRole("dialog", { name: "Rename document" });
    await expect(rename).toBeVisible();
    await expect(rename.getByLabel("File name")).toBeFocused();
    await walk(page, "Rename document", "[role=dialog]");
    await screenReaderSmoke(page, "Rename document", rename);

    // Escape closes only the rename: the details come back, with the focus inside them, not on
    // the page, and a second Escape closes them and gives the focus back to the document.
    await page.keyboard.press("Escape");
    await expect(rename).toBeHidden();
    await expect(details).toBeVisible();
    await expect
      .poll(
        () =>
          details.evaluate((element) =>
            element.contains(document.activeElement),
          ),
        { message: "the focus is back inside the details" },
      )
      .toBe(true);
    await page.keyboard.press("Escape");
    await expect(details).toBeHidden();
    await expect(letter).toBeFocused();
    await expectOnlyFakedCommands(page);
  },
);
