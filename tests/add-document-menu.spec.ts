import { expect, test } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  addButton,
  addFileDialog,
  chooseAdd,
  newFolderButton,
} from "./support/menus";
import {
  fakeCalls,
  fakePickFiles,
  fakeVaultWith,
  myRecords,
  sidebar,
} from "./support/vaultFake";

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

test("Add file opens a named modal, keeps keyboard focus inside, and restores focus on close", async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === "phone";
  await fakeVaultWith(page, {
    start: "unlocked",
    platform: phone ? "android" : "windows",
  });
  await page.addInitScript(() => {
    // Emulate MP4 support so the action list matches a device that can record.
    const supported = MediaRecorder.isTypeSupported.bind(MediaRecorder);
    MediaRecorder.isTypeSupported = (type: string) =>
      type.startsWith("video/mp4") || supported(type);
  });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Add file", exact: true }),
  ).toHaveCount(1);
  await expect(newFolderButton(page)).toHaveCount(1);
  const add = addButton(page);
  await expect(add).toHaveAttribute("aria-haspopup", "dialog");
  await add.press("Enter");
  const dialog = addFileDialog(page);
  await expect(dialog).toBeVisible();
  const action = (name: string) =>
    dialog.getByRole("button", { name, exact: true });
  const importFile = action(en("interface.AddMenu.importFile"));
  const takePhoto = action("Take photo");
  const recordVideo = action("Record video");
  const cancel = action(en("common.cancel"));
  await expect(importFile).toBeFocused();
  await expect(takePhoto).toBeVisible();
  await expect(recordVideo).toBeVisible();
  await expect(cancel).toBeVisible();
  await expect(action(en("interface.VaultLibrary.newFolder"))).toHaveCount(0);
  await expectNoAxeViolations(page, "the Add file dialog");
  await page.screenshot({
    path: testInfo.outputPath("add-file-chooser.png"),
    animations: "disabled",
  });

  await page.keyboard.press("Shift+Tab");
  await expect(cancel).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(importFile).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(takePhoto).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(recordVideo).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(add).toBeFocused();

  await add.click();
  await cancel.click();
  await expect(dialog).toBeHidden();
  await expect(add).toBeFocused();
  expect(await fakeCalls(page, "vault_import_any_pick")).toEqual([]);
});

test("the import adds the chosen files into the open place, and a cancelled picker changes nothing", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await chooseAdd(page, en("interface.AddMenu.importFile"));
  await expect(
    page.getByText(en("interface.VaultLibrary.noFilesSelectedNothingChanged"), {
      exact: true,
    }),
  ).toBeVisible();
  expect(await fakeCalls(page, "vault_import_picked")).toEqual([]);

  await fakePickFiles(page, ["FAKE Chooser one.pdf", "FAKE Chooser two.pdf"]);
  await chooseAdd(page, en("interface.AddMenu.importFile"));
  await expect(
    page.getByText(en("interface.notice.imported", { count: 2 }), {
      exact: true,
    }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "FAKE Chooser one.pdf", exact: true }),
  ).toBeVisible();
});

test("New folder opens its form from the library and from desktop Preferences", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  const folderName = page.getByRole("textbox", {
    name: en("rename.label.folder"),
    exact: true,
  });
  await newFolderButton(page).click();
  await expect(folderName).toBeVisible();
  await expect(addFileDialog(page)).toBeHidden();
  if (testInfo.project.name === "phone") return;

  await sidebar(page)
    .getByRole("button", { name: en("sidebar.preferences") })
    .click();
  await newFolderButton(page).click();
  await expect(myRecords(page)).toBeVisible();
  await expect(folderName).toBeVisible();
});
