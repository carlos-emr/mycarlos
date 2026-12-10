import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_IDS,
  FAKE_PASSPHRASE,
  fakeCalls,
  fakeVaultWith,
  fillVaultUsername,
} from "./support/vaultFake";

// Restoring a backup by vault username (#489). A new device, or a fresh install after a lost one,
// has no vault: the set-up screen restores the backup as the device's first vault, opened from
// then on by the username typed there, whatever it was called before. On the unlock screen a
// backup goes into the vault of the typed username, and a username no vault has gets the same
// answer as a wrong passphrase, so a chosen backup cannot be used to learn which usernames exist.
// The native side is faked (support/vaultFake.ts); the native rules are tested in Rust.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "these flows are checked on the desktop project only; the vault screens' phone layout is covered by large-text-accessibility.spec.ts",
  );
});

const BACKUP_PASSPHRASE = "FAKE backup passphrase from the lost laptop";
const USERNAME = "FAKE Alex";
const RESTORED = "FAKE Restored letter.pdf";

const myRecords = (page: Page) =>
  page.getByRole("heading", { name: en("sidebar.myRecords"), exact: true });

async function unlockAs(page: Page, username: string, passphrase: string) {
  await fillVaultUsername(page, username);
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(passphrase);
  await page.getByRole("button", { name: en("unlock.submit") }).click();
}

test("a new device restores its backup from the first screen as its first vault, opened by the username typed there", async ({
  page,
}, info) => {
  await fakeVaultWith(page, {
    start: "absent",
    backup: {
      replaces: "nothing",
      documents: [RESTORED],
      passphrase: BACKUP_PASSPHRASE,
    },
  });
  await page.goto("/");
  await page
    .getByRole("button", { name: en("comfort.continue"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("create.title"), exact: true }),
  ).toBeVisible();

  // The restore is folded under the set-up form, and says which username the vault will have.
  await page.getByText(en("restore.summary"), { exact: true }).click();
  const form = page.locator("form.restore-backup");
  await expect(
    form.getByText(en("restore.namedHere"), { exact: true }),
  ).toBeVisible();
  await form
    .getByRole("button", { name: en("restore.choose"), exact: true })
    .click();
  await expect(form.getByRole("status")).toHaveText(en("restore.chosen"));
  const secret = form.getByLabel(en("restore.passphrase.label"), {
    exact: true,
  });
  const check = form.getByRole("button", {
    name: en("restore.check"),
    exact: true,
  });
  await secret.fill(BACKUP_PASSPHRASE);

  // No username yet: said in the form, the focus goes to the username, and nothing is sent.
  const username = page.getByLabel(en("newVault.name.label"), { exact: true });
  await check.click();
  await expect(form.getByRole("alert")).toHaveText(
    en("unlock.vaultName.missing"),
  );
  await expect(username).toBeFocused();
  expect(await fakeCalls(page, "vault_restore_inspect")).toEqual([]);

  // With one, the backup is checked: it replaces nothing on this device.
  await username.fill(USERNAME);
  await check.click();
  await expect(form.getByRole("status")).toContainText(
    en("restore.consequence.nothing"),
  );
  await expectNoAxeViolations(page, "set-up screen restore, checked");
  await form
    .getByRole("button", { name: en("restore.submit"), exact: true })
    .click();

  // The check and the restore both carry the username (the app's tracked bridge once dropped it
  // from the restore).
  expect(
    (await fakeCalls(page, "vault_restore_inspect")).map(
      (call) => (call.request as { name?: string }).name,
    ),
  ).toEqual([USERNAME]);

  // Restored, locked: the unlock screen. The username went with the restore.
  await expect(
    page.getByRole("heading", { name: en("unlock.title"), exact: true }),
  ).toBeVisible();
  expect(await fakeCalls(page, "vault_restore")).toEqual([
    {
      locale: "en",
      request: {
        pickId: FAKE_IDS.restorePick,
        passphrase: BACKUP_PASSPHRASE,
        replace: false,
        localDate: expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/),
        name: USERNAME,
      },
    },
  ]);
  await page.screenshot({ path: info.outputPath("restored-first-vault.png") });

  // "Main" is no username of this device's vault; the typed one opens it, with the backup's
  // passphrase, on the backup's documents.
  await unlockAs(page, "Main", BACKUP_PASSPHRASE);
  await expect(
    page.getByText(en("unlock.failed"), { exact: true }),
  ).toBeVisible();
  await unlockAs(page, " fake alex ", BACKUP_PASSPHRASE);
  await expect(myRecords(page)).toBeVisible();
  await expect(
    page.getByRole("button", { name: RESTORED, exact: true }),
  ).toBeVisible();
  await expectOnlyFakedCommands(page);
});

test("on the unlock screen, a username no vault has gets the answer a wrong passphrase gets, and nothing is restored", async ({
  page,
}) => {
  await fakeVaultWith(page, {
    start: "locked",
    backup: {
      replaces: "sameVault",
      documents: [RESTORED],
      passphrase: BACKUP_PASSPHRASE,
    },
  });
  await page.goto("/");
  await fillVaultUsername(page, "FAKE nobody");
  await page.getByText(en("restore.summary"), { exact: true }).click();
  const form = page.locator("form.restore-backup");
  await form
    .getByRole("button", { name: en("restore.choose"), exact: true })
    .click();
  const secret = form.getByLabel(en("restore.passphrase.label"), {
    exact: true,
  });
  const check = form.getByRole("button", {
    name: en("restore.check"),
    exact: true,
  });
  const oneAnswer = en("unlock.restoreFailed");

  // The right backup passphrase with an unknown username, and a wrong one with the right
  // username: the same words.
  await secret.fill(BACKUP_PASSPHRASE);
  await check.click();
  await expect(form.getByRole("alert")).toHaveText(oneAnswer);
  await fillVaultUsername(page);
  await secret.fill("FAKE not the backup passphrase");
  await check.click();
  await expect(form.getByRole("alert")).toHaveText(oneAnswer);
  await expect(
    form.getByRole("button", { name: en("restore.submit"), exact: true }),
  ).toHaveCount(0);
  expect(
    (await fakeCalls(page, "vault_restore_inspect")).map(
      (call) => (call.request as { name?: string }).name,
    ),
  ).toEqual(["FAKE nobody", "Main"]);
  expect(await fakeCalls(page, "vault_restore")).toEqual([]);

  // Nothing changed: the vault still opens with its own passphrase.
  await unlockAs(page, "Main", FAKE_PASSPHRASE);
  await expect(myRecords(page)).toBeVisible();
  await expectOnlyFakedCommands(page);
});
