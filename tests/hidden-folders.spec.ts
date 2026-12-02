import { expect, test, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_IDS,
  fakeCalls,
  fakeSnapshot,
  fakeUuid,
  fakeVaultWith,
  myRecords,
  refusal,
  scriptFake,
} from "./support/vaultFake";

// Hiding a folder (#574): from its own row in the folder that holds it, like hiding a document from
// its list, with a confirmation; hidden folders are listed and restored in the Hidden screen, with
// the hidden documents (Security, Hidden). The native side is faked (support/vaultFake.ts).
const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);
const RESULTS = "FAKE Results";
const CHILD = "FAKE Imaging";
const BLOODWORK = "FAKE Bloodwork.pdf";

const folder = (page: Page, name: string) =>
  page.getByRole("button", {
    name: en("library.folder.open", { name }),
    exact: true,
  });

/** The Hide button on a folder's own row (named for the folder, like Rename). */
const hideRow = (page: Page, name: string) =>
  page.getByRole("button", {
    name: en("hiddenPeople.hideFor", { name }),
    exact: true,
  });
const confirmation = (page: Page, name: string) =>
  page.getByRole("alertdialog", {
    name: en("hiddenFolders.confirm", { name }),
    exact: true,
  });
const security = (page: Page) =>
  page.getByRole("button", { name: en("security.title"), exact: true });
/** Security's entry to the Hidden screen ("Hidden", with a count and where). */
const hiddenEntry = (page: Page) =>
  page.getByRole("button", {
    name: new RegExp(`^${en("interface.HiddenDocuments.hidden")}`),
  });
const hiddenRow = (page: Page, name: string) =>
  page.getByRole("article", {
    name: en("library.folder.label", { name }),
    exact: true,
  });
/** A hidden folder's Restore button, named for the folder and where it was. */
const restoreButton = (page: Page, name: string, location: string) =>
  page.getByRole("button", {
    name: en("hiddenFolders.restoreFor", { name, location }),
    exact: true,
  });

async function addFolder(page: Page, name: string) {
  await page
    .getByRole("button", {
      name: en("interface.VaultLibrary.newFolder"),
      exact: true,
    })
    .click();
  await page.getByLabel(en("rename.label.folder"), { exact: true }).fill(name);
  await page
    .getByRole("button", {
      name: en("interface.VaultLibrary.create"),
      exact: true,
    })
    .click();
  await expect(folder(page, name)).toBeVisible();
}

async function hideFromRow(page: Page, name: string) {
  await hideRow(page, name).click();
  await confirmation(page, name)
    .getByRole("button", { name: en("hiddenFolders.hide"), exact: true })
    .click();
}

async function expectNoSidewaysScroll(page: Page) {
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true);
}

test("hides a folder from its row in the library, with its contents, and restores it from Hidden at 320px", async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 720 });
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // A subfolder, so that the folder is hidden with what is in it.
  await folder(page, RESULTS).click();
  const heading = page.getByRole("heading", { level: 1, name: RESULTS });
  await expect(heading).toBeVisible();
  const document = page.getByRole("button", { name: BLOODWORK, exact: true });
  await expect(document).toBeVisible();
  await addFolder(page, CHILD);
  // The folder's own page has no Hide of its own folder: it is done from the folder above.
  await expect(hideRow(page, RESULTS)).toHaveCount(0);
  const tabs = page.getByRole("navigation", {
    name: en("interface.VaultLibrary.section"),
    exact: true,
  });
  // Up to the top of the library, where the folder's row is.
  await page.locator("button.native-breadcrumb").click();
  await expect(myRecords(page)).toBeVisible();
  await expect(folder(page, RESULTS)).toBeVisible();

  const hide = hideRow(page, RESULTS);
  await hide.focus();
  await page.keyboard.press("Enter");
  const question = confirmation(page, RESULTS);
  await expect(question).toHaveAccessibleDescription(
    en("hiddenFolders.confirmBody"),
  );
  await expect(
    question.getByRole("button", { name: en("common.cancel"), exact: true }),
  ).toBeFocused();
  await expectNoSidewaysScroll(page);
  // Escape keeps the folder, and the focus goes back to the button that opened the question.
  await page.keyboard.press("Escape");
  await expect(question).toHaveCount(0);
  await expect(hide).toBeFocused();
  expect(await fakeCalls(page, "vault_hide_folder")).toEqual([]);
  await page.keyboard.press("Enter");
  await question
    .getByRole("button", { name: en("hiddenFolders.hide"), exact: true })
    .press("Enter");

  // The folder's row is gone, and the focus is on the heading of the place it was in.
  await expect(myRecords(page)).toBeFocused();
  await expect(folder(page, RESULTS)).toHaveCount(0);
  const search = page.getByRole("searchbox");
  await search.fill("FAKE");
  await expect(
    page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
  ).toBeVisible();
  await expect(document).toHaveCount(0);
  await expect(folder(page, CHILD)).toHaveCount(0);
  await search.clear();

  // Hidden folders are in the Hidden screen, with hidden documents, and not in a list of their own
  // in Security.
  await security(page).click();
  await expect(
    // The string was removed as unused (#591): the name is typed here, and no list carries it.
    page.getByRole("list", { name: "Hidden folders", exact: true }),
  ).toHaveCount(0);
  await hiddenEntry(page).click();
  await expect(
    page.getByRole("heading", {
      name: en("interface.HiddenDocuments.hidden"),
      level: 1,
    }),
  ).toBeVisible();
  const row = hiddenRow(page, RESULTS);
  await expect(row).toBeVisible();
  await expect(row).toContainText(en("hiddenPeople.documents", { count: 1 }));
  await expect(row).toContainText(en("interface.count.folders", { count: 1 }));
  await expectNoSidewaysScroll(page);

  // Restore is on the folder's own row (its name says which folder and where it was).
  await row.getByRole("button", { name: /^Restore/ }).press("Enter");
  await expect(row).toHaveCount(0);
  await page.getByRole("button", { name: en("hidden.backToSecurity") }).click();
  await tabs
    .getByRole("button", {
      name: en("interface.VaultLibrary.records"),
      exact: true,
    })
    .click();
  await folder(page, RESULTS).click();
  await expect(heading).toBeVisible();
  await expect(folder(page, CHILD)).toBeVisible();
  await expect(document).toBeVisible();
  for (const command of ["vault_hide_folder", "vault_restore_folder"])
    expect(await fakeCalls(page, command)).toEqual([
      { request: { folderId: FAKE_IDS.folder } },
    ]);
  await expectOnlyFakedCommands(page);
});

test("a refused hide says why and leaves the folder, its documents and the library as they were", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  const before = await fakeSnapshot(page);
  await scriptFake(page, "vault_hide_folder", {
    reject: refusal("storage", "native.error.35"),
  });
  await hideFromRow(page, RESULTS);

  await expect(
    page.getByText(en("native.error.35"), { exact: true }),
  ).toBeVisible();
  // The folder is still there, the dialog is gone, and Hide can be pressed again.
  await expect(folder(page, RESULTS)).toBeVisible();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  await expect(hideRow(page, RESULTS)).toBeEnabled();
  expect(await fakeCalls(page, "vault_hide_folder")).toEqual([
    { request: { folderId: FAKE_IDS.folder } },
  ]);
  expect((await fakeSnapshot(page)).records).toEqual(before.records);
  await expectOnlyFakedCommands(page);
});

test("a subfolder is hidden from its parent's page, and Hidden says where each folder was", async ({
  page,
}) => {
  const secondPerson = "FAKE Second Patient";
  await page.setViewportSize({ width: 320, height: 720 });
  await fakeVaultWith(page, {
    start: "unlocked",
    people: [{ displayName: secondPerson }],
    hiddenFolders: [RESULTS],
  });
  await page.goto("/");
  await page.getByRole("button", { name: secondPerson, exact: true }).click();
  await addFolder(page, CHILD);
  await folder(page, CHILD).click();
  await addFolder(page, RESULTS);
  // Hidden from CHILD's own page, where its row is; the focus goes to that page's heading.
  await hideFromRow(page, RESULTS);
  await expect(
    page.getByRole("heading", { name: CHILD, level: 1 }),
  ).toBeFocused();
  // Back at the person's top, CHILD (which held it) is hidden from its row there.
  await page
    .getByRole("button", { name: secondPerson, exact: true })
    .first()
    .click();
  await hideFromRow(page, CHILD);
  await expect(
    page.getByRole("heading", { name: secondPerson, level: 1 }),
  ).toBeFocused();

  // Security was opened from this person's page, so Hidden is about this person: the other person's
  // hidden folder of the same name (the setup's) is not among them.
  await security(page).click();
  await hiddenEntry(page).click();
  await expect(hiddenRow(page, CHILD)).toBeVisible();
  // RESULTS was hidden first, and went into the hiding of CHILD, which holds it: it is listed when
  // CHILD is back, and not before.
  await expect(hiddenRow(page, RESULTS)).toHaveCount(0);
  await restoreButton(page, CHILD, secondPerson).click();
  await expect(hiddenRow(page, CHILD)).toHaveCount(0);
  // With CHILD back, RESULTS was in it.
  await expect(
    restoreButton(page, RESULTS, `${secondPerson} / ${CHILD}`),
  ).toBeVisible();
  await restoreButton(page, RESULTS, `${secondPerson} / ${CHILD}`).click();
  await expect(hiddenRow(page, RESULTS)).toHaveCount(0);
  expect(await fakeCalls(page, "vault_restore_folder")).toEqual([
    { request: { folderId: fakeUuid(303) } },
    { request: { folderId: fakeUuid(304) } },
  ]);
  await expectOnlyFakedCommands(page);
});

test("counts a missing document in a hidden folder without naming it", async ({
  page,
}) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    hiddenFolders: [RESULTS],
    missingFiles: [BLOODWORK],
  });
  await page.goto("/");
  const banner = page.getByRole("alert").filter({
    hasText: en("interface.VaultLibrary.changesArePaused"),
  });
  await banner
    .getByRole("button", {
      name: en("interface.VaultLibrary.hideDamagedDocuments"),
      exact: true,
    })
    .click();
  const damaged = page.getByRole("alertdialog", {
    name: en("interface.hideDamaged.title", { count: 1 }),
    exact: true,
  });
  await expect(damaged).toContainText(
    en("hiddenFolders.damagedToo", { count: 1 }),
  );
  await expect(damaged).not.toContainText(BLOODWORK);
  await expect(damaged).not.toContainText(RESULTS);
  await damaged
    .getByRole("button", {
      name: en("interface.RecordDetails.hide"),
      exact: true,
    })
    .click();
  await expect(banner).toHaveCount(0);
  expect(await fakeCalls(page, "vault_hide_unavailable_records")).toEqual([
    {
      request: {
        confirmed: [],
        hiddenPeopleDocuments: 0,
        hiddenFolderDocuments: 1,
      },
    },
  ]);
  await expectOnlyFakedCommands(page);
});

test("discloses that hidden folders stay hidden before saving a handover", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", hiddenFolders: [RESULTS] });
  await page.goto("/");
  await security(page).click();
  await page
    .getByRole("button", { name: en("handover.export.button"), exact: true })
    .click();
  const dialog = page.getByRole("dialog");
  const next = dialog.getByRole("button", {
    name: en("handover.export.continue"),
    exact: true,
  });
  await next.click();
  await dialog.getByLabel(en("handover.export.keySaved")).check();
  await next.click();
  await expect(dialog).toContainText(
    en("hiddenFolders.handover", { count: 1 }),
  );
  await expect(dialog).not.toContainText(RESULTS);
  await expect(
    dialog.getByRole("button", { name: en("handover.export.chooseWhere") }),
  ).toBeVisible();
  expect(await fakeCalls(page, "vault_profile_export_pick")).toEqual([]);
  await expectOnlyFakedCommands(page);
});
