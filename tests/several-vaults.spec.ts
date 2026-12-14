import { expect, test } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  fakeCalls,
  fakeCommands,
  fakeOtherVault,
  fakeSettle,
  fakeVaultWith,
  myRecords,
  refusal,
  scriptFake,
} from "./support/vaultFake";

// Several vaults on one device (#357): the unlock screen asks for a Vault username (empty and
// required, #489) and a passphrase, with no list and no link to another vault, and
// the setup screen, which the native add reaches from an open vault (it locks it first) or from the
// lock screen. The native side is faked (support/vaultFake.ts); the real rules are Rust tests.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const nameBox = (page: import("@playwright/test").Page) =>
  page.getByLabel(en("unlock.vaultName"), { exact: true });
const passphraseBox = (page: import("@playwright/test").Page) =>
  page.getByLabel(en("passphrase.label"), { exact: true });

test("the lock screen asks for a username, empty and first, and a vault is opened by typing its username, by keyboard alone", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked" });
  await page.goto("/");
  await fakeOtherVault(page, "FAKE Garden", "FAKE garden passphrase");
  // The username is on the screen, empty and first; there is no list and no link to another vault.
  await expect(nameBox(page)).toBeVisible();
  await expect(nameBox(page)).toHaveValue("");
  await expect(nameBox(page)).toBeFocused();
  await expect(nameBox(page)).toHaveAttribute("autocomplete", "username");
  await expectNoAxeViolations(page, "the unlock screen with the name field");
  await page.keyboard.type("  fake garden ");
  await passphraseBox(page).focus();
  await page.keyboard.type("FAKE garden passphrase");
  await page.keyboard.press("Enter");
  await expect(myRecords(page)).toBeVisible();
  const named = await fakeCalls(page, "vault_unlock_named");
  expect(named).toHaveLength(1);
  expect(named[0]).toEqual({
    request: { name: "fake garden", passphrase: "FAKE garden passphrase" },
  });
});

test("nothing is tried without a username: the screen says so beside it, and Main opens a vault made before usernames", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked" });
  await page.goto("/");
  await passphraseBox(page).fill(FAKE_PASSPHRASE);
  await page.keyboard.press("Enter");
  await expect(
    page.getByText(en("unlock.vaultName.missing"), { exact: true }),
  ).toBeVisible();
  await expect(nameBox(page)).toBeFocused();
  await expect(nameBox(page)).toHaveAttribute("aria-invalid", "true");
  await expectNoAxeViolations(page, "the unlock screen asking for a username");
  expect(await fakeCalls(page, "vault_unlock_named")).toEqual([]);
  expect(await fakeCalls(page, "vault_unlock")).toEqual([]);
  // The passphrase was kept: only the username is added.
  await expect(passphraseBox(page)).toHaveValue(FAKE_PASSPHRASE);
  await page.keyboard.type("Main");
  await page.keyboard.press("Enter");
  await expect(myRecords(page)).toBeVisible();
  expect(await fakeCalls(page, "vault_unlock_named")).toEqual([
    { request: { name: "Main", passphrase: FAKE_PASSPHRASE } },
  ]);
});

test("a wrong username and a wrong passphrase are one and the same refusal, which names both", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked" });
  await page.goto("/");
  await fakeOtherVault(page, "FAKE Garden", "FAKE garden passphrase");
  const submit = page.getByRole("button", {
    name: en("unlock.submit"),
    exact: true,
  });
  await nameBox(page).fill("No such vault");
  await passphraseBox(page).fill("FAKE garden passphrase");
  await submit.click();
  // The unlock screen's one message line.
  const message = page.locator("#auth-notice");
  await expect(message).toHaveText(en("unlock.failed"));
  const wrongName = await message.innerText();
  await nameBox(page).fill("FAKE Garden");
  await passphraseBox(page).fill("wrong passphrase");
  await submit.click();
  await expect(message).toHaveText(wrongName);
  await expect(myRecords(page)).toBeHidden();
});

for (const entry of ["library", "security"] as const) {
  test(`Lock now from ${entry} returns to the common unlock screen`, async ({
    page,
  }) => {
    await fakeVaultWith(page, { start: "unlocked" });
    await page.goto("/");
    await expect(myRecords(page)).toBeVisible();
    await expect(
      page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
    ).toBeVisible();
    if (entry === "security") {
      await fakeOtherVault(page, "FAKE Garden", "FAKE garden passphrase");
      await page
        .getByRole("button", { name: en("security.title"), exact: true })
        .click();
    }
    const controls = page.locator(
      entry === "library" ? ".titlebar" : ".native-auto-lock-heading",
    );
    const lock = controls.getByRole("button", {
      name: en("security.lockNow"),
      exact: true,
    });
    await expect(lock).toHaveCount(1);
    await expect(
      controls.getByRole("button", { name: "Sign out", exact: true }),
    ).toHaveCount(0);
    await lock.click();

    const submit = page.getByRole("button", {
      name: en("unlock.submit"),
      exact: true,
    });
    await expect(
      page.getByRole("heading", { name: en("unlock.title"), exact: true }),
    ).toBeVisible();
    await expect(submit).toBeVisible();
    await expect(page.locator("#auth-notice")).toHaveText(en("notice.locked"));
    // The same screen as any other lock: the username (empty, first) and the passphrase, nothing
    // highlighted.
    await expect(nameBox(page)).toHaveValue("");
    await expect(nameBox(page)).toBeFocused();
    await expect(page.locator("[data-highlighted]")).toHaveCount(0);
    await expect(
      page.getByText("FAKE Letter.pdf", { exact: true }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("button", {
        name: en("security.newVault.button"),
        exact: true,
      }),
    ).toBeVisible();
    expect(await fakeCalls(page, "vault_lock")).toHaveLength(1);

    if (entry === "security") {
      await nameBox(page).fill("FAKE Garden");
      await passphraseBox(page).fill("FAKE garden passphrase");
      await submit.click();
      expect(await fakeCalls(page, "vault_unlock_named")).toEqual([
        {
          request: {
            name: "FAKE Garden",
            passphrase: "FAKE garden passphrase",
          },
        },
      ]);
    } else {
      await nameBox(page).fill("Main");
      await passphraseBox(page).fill(FAKE_PASSPHRASE);
      await submit.click();
      await expect(
        page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
      ).toBeVisible();
    }

    await expect(myRecords(page)).toBeVisible();
  });
}

test("Lock now conceals the vault while pending and opens the common unlock screen after a retry", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await scriptFake(page, "vault_lock", { pending: true });
  await page
    .locator(".titlebar")
    .getByRole("button", { name: en("security.lockNow"), exact: true })
    .click();

  await expect(
    page.getByText(
      en("interface.VaultApp.vaultContentIsHiddenWhileMyCarlosFinishes"),
      { exact: true },
    ),
  ).toBeVisible();
  await expect(myRecords(page)).toHaveCount(0);
  await expect(page.getByText("FAKE Letter.pdf", { exact: true })).toHaveCount(
    0,
  );
  await expect(nameBox(page)).toHaveCount(0);
  expect(await fakeCalls(page, "vault_lock")).toHaveLength(1);

  await fakeSettle(page, "vault_lock", {
    reject: refusal("storage", "native.error.01"),
  });
  const retry = page.getByRole("button", {
    name: en("interface.VaultApp.tryLockingAgain"),
    exact: true,
  });
  await expect(retry).toBeVisible();
  await expect(page.getByRole("alert")).toContainText(
    en("interface.VaultApp.myCarlosCouldNotLockTheVaultIts"),
  );
  await expect(myRecords(page)).toHaveCount(0);
  await expect(nameBox(page)).toHaveCount(0);
  await retry.click();

  await expect(page.locator("#auth-notice")).toHaveText(en("notice.locked"));
  await expect(nameBox(page)).toHaveValue("");
  await expect(passphraseBox(page)).toBeVisible();
  await expect(page.locator("[data-highlighted]")).toHaveCount(0);
  expect(await fakeCalls(page, "vault_lock")).toHaveLength(2);
});

test("another vault is set up from Security, asked of the open vault, and the page never locks first", async ({
  page,
}) => {
  test.skip(
    test.info().project.name === "phone",
    "the sidebar's Security entry is laid out differently on a phone",
  );
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // From an open vault it is in Security (the lock screen's own button is covered by the
  // component tests, as the confirmation is the device's and the fake agrees to it).
  await page
    .getByRole("button", { name: en("security.title") })
    .first()
    .click();
  await page
    .getByRole("button", { name: en("security.newVault.button"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("newVault.title"), exact: true }),
  ).toBeVisible();
  await expectNoAxeViolations(page, "the setup screen for another vault");
  await page
    .getByLabel(en("newVault.name.label"), { exact: true })
    .fill("FAKE Garden");
  await page
    .getByLabel(en("create.profile.label"), { exact: true })
    .fill("FAKE Robin");
  for (const box of await page.getByLabel(/passphrase/i).all())
    await box.fill("FAKE garden passphrase 934");
  await page
    .getByRole("button", { name: en("newVault.submit"), exact: true })
    .click();
  await expect(
    page.getByText(en("notice.newVaultReady"), { exact: true }),
  ).toBeVisible();
  const commands = await fakeCommands(page);
  expect(commands).toContain("vault_add_vault");
  // The native add locks the open vault; the page does not lock first.
  expect(commands).not.toContain("vault_lock");
  const added = await fakeCalls(page, "vault_add_vault");
  expect(added).toEqual([
    {
      locale: "en",
      request: {
        name: "FAKE Garden",
        passphrase: "FAKE garden passphrase 934",
        initialProfileName: "FAKE Robin",
      },
    },
  ]);
});
