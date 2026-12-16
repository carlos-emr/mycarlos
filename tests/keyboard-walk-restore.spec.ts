import { expect, test, type Page } from "@playwright/test";
import {
  expectOnlyFakedCommands,
  screenReaderSmoke,
  walk,
} from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  FAKE_VAULT_USERNAME,
  fakeVaultWith,
} from "./support/vaultFake";

// Keyboard only (#70), Restore from a backup at the unlock screen, past the point
// keyboard-walk.spec.ts reaches (the form folded open, nothing chosen). Every step is a key: a
// backup chosen, a check the backup refuses, a check that asks the patient to agree to setting
// another vault aside, and that agreement given. At each the whole screen is walked (Tab reaches
// every control in page order, shows its focus, is not hidden, and Tab and Shift+Tab go all the
// way round: walk() in support/a11y.ts), and the form gets the screen-reader smoke check. The
// restore itself is not pressed: backup-and-restore.spec.ts covers what it does. The native side
// is faked. English only.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no keyboard Tab order to walk",
  );
});

async function press(page: Page, name: string) {
  await page
    .locator("form.restore-backup")
    .getByRole("button", { name, exact: true })
    .focus();
  await page.keyboard.press("Enter");
}

test("restoring another vault's backup works from the keyboard alone, at every step", async ({
  page,
}) => {
  test.slow();
  await fakeVaultWith(page, {
    start: "locked",
    backup: { replaces: "otherVault", documents: ["FAKE Other.pdf"] },
  });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();
  await page.getByLabel(en("unlock.vaultName"), { exact: true }).focus();
  await page.keyboard.type(FAKE_VAULT_USERNAME);

  await page.getByText(en("restore.summary"), { exact: true }).focus();
  await page.keyboard.press("Enter");
  const form = page.locator("form.restore-backup");
  await press(page, en("restore.choose"));
  await expect(form.getByRole("status")).toHaveText(en("restore.chosen"));
  await walk(page, "restore, a backup chosen");
  // The whole screen: the restore form has no heading of its own, it sits under "Unlock your
  // vault".
  await screenReaderSmoke(page, "restore, a backup chosen");

  // A passphrase the backup was not made with: refused, in the form.
  const secret = form.getByLabel(en("restore.passphrase.label"), {
    exact: true,
  });
  await secret.focus();
  await page.keyboard.type("FAKE not the backup's passphrase");
  await press(page, en("restore.check"));
  await expect(form.getByRole("alert")).toHaveText(en("unlock.restoreFailed"));
  await walk(page, "restore, the check refused");
  await screenReaderSmoke(page, "restore, the check refused");

  // The backup's own passphrase: what restoring does is said, and the patient must agree first.
  await secret.focus();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.type(FAKE_PASSPHRASE);
  await press(page, en("restore.check"));
  await expect(form.getByRole("status")).toContainText(
    en("restore.consequence.otherVault"),
  );
  const agree = form.getByRole("checkbox", {
    name: en("restore.agree.erase"),
    exact: true,
  });
  const restore = form.getByRole("button", {
    name: en("restore.submit"),
    exact: true,
  });
  await expect(restore).toBeDisabled();
  await walk(page, "restore, agreement asked");
  await screenReaderSmoke(page, "restore, agreement asked");

  // Space agrees; Restore backup is then a Tab stop too.
  await agree.focus();
  await page.keyboard.press("Space");
  await expect(agree).toBeChecked();
  await expect(restore).toBeEnabled();
  const stops = await walk(page, "restore, agreed");
  expect(stops, "Restore backup is reached by Tab once agreed").toContainEqual(
    expect.stringContaining(en("restore.submit")),
  );
  await expectOnlyFakedCommands(page);
});
