import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import {
  addButton,
  addFileDialog,
  chooseAdd,
  openAddFile,
} from "./support/menus";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  fakeCalls,
  fakePickFiles,
  fakePickVideo,
  fakeSettle,
  scriptFake,
  fakeVaultWith,
  myRecords,
  fillVaultUsername,
} from "./support/vaultFake";

// Adding a video: Import file in the Add file dialog picks one video, the
// vault checks it, and the page shows the progress with Cancel, the answer in words, and the new
// record. The native side is faked (support/vaultFake.ts). Rust tests cover the native implementation.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const addVideo = (page: Page) =>
  chooseAdd(page, en("interface.AddMenu.importFile"));

/** Opens the chooser and returns its import button. */
async function importItem(page: Page) {
  const dialog = await openAddFile(page);
  return dialog.getByRole("button", {
    name: en("interface.AddMenu.importFile"),
    exact: true,
  });
}

/** Waits until the fake's video import has ended (its progress is idle again), however it ended. */
async function videoImportEnded(page: Page) {
  await expect
    .poll(async () =>
      page.evaluate(async () => {
        const internals = Reflect.get(window, "__TAURI_INTERNALS__") as {
          invoke: (command: string) => Promise<{ stage: string }>;
        };
        return (await internals.invoke("vault_video_import_progress")).stage;
      }),
    )
    .toBe("idle");
}

test("the Add file dialog has a single Import file action for files and videos", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  const item = await importItem(page);
  await expect(item).toHaveCount(1);
  await expect(item).toBeEnabled();
  await expect(
    addFileDialog(page).getByRole("button", {
      name: en("interface.AddVideo.add"),
      exact: true,
    }),
  ).toHaveCount(0);
});

test("a picked video is added, said so, shown in the records, and focus returns to Add file", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await fakePickVideo(page, "FAKE clip.mp4");
  await addVideo(page);
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: en("interface.AddVideo.added") }),
  ).toBeVisible();
  await expect(page.getByText("FAKE clip.mp4").first()).toBeVisible();
  // Cancel left the page with the import; the focus did not drop to the page.
  await expect(addButton(page)).toBeFocused();
  expect(await fakeCalls(page, "vault_import_video_picked")).toHaveLength(1);
  await expectNoAxeViolations(page, "after adding a video");
});

test("a refused video says why in its own words and adds nothing", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await fakePickVideo(page, "FAKE phone.mp4", { refusal: "hevc" });
  await addVideo(page);
  await expect(page.locator(".add-video-problem")).toHaveText(
    en("interface.AddVideo.hevc"),
  );
  await expect(page.getByText("FAKE phone.mp4")).toHaveCount(0);
  await expectNoAxeViolations(page, "after a refused video");
});

test("a slow video shows a bar, Cancel stops it, and nothing is added", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await fakePickVideo(page, "FAKE long.mp4", { slow: true });
  await addVideo(page);
  const bar = page.getByRole("progressbar", {
    name: en("interface.AddVideo.progressLabel"),
  });
  await expect(bar).toBeVisible();
  // First an indeterminate bar while the file is checked, then a value as it is stored.
  await expect(bar).not.toHaveAttribute("value", /.+/);
  await expect(bar).toHaveAttribute("value", /^\d+$/, { timeout: 10000 });
  await expectNoAxeViolations(page, "while a video is being added");
  await page
    .getByRole("button", { name: en("interface.AddVideo.cancel"), exact: true })
    .click();
  await expect(
    page.getByText(en("interface.AddVideo.cancelled"), { exact: true }),
  ).toBeVisible({ timeout: 10000 });
  await expect(bar).toHaveCount(0);
  await expect(page.getByText("FAKE long.mp4")).toHaveCount(0);
  await expect(await importItem(page)).toBeEnabled();
});

test("a lock in the middle of adding a video leaves no bar, no alert and no stale answer after the next unlock", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await fakePickVideo(page, "FAKE locked.mp4", { slow: true });
  await addVideo(page);
  await expect(
    page.getByRole("progressbar", {
      name: en("interface.AddVideo.progressLabel"),
    }),
  ).toBeVisible();
  // Lock now, with the video still being added.
  await page
    .locator(".titlebar")
    .getByRole("button", { name: en("security.lockNow"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();
  // The stopped import ends (natively, a refusal of the locked vault) before the unlock: then
  // nothing of it may be left on the library. Waited for, not timed.
  await videoImportEnded(page);
  await fillVaultUsername(page);
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  await page
    .getByRole("button", { name: en("unlock.submit"), exact: true })
    .click();
  await expect(myRecords(page)).toBeVisible();
  await expect(page.getByRole("progressbar")).toHaveCount(0);
  await expect(page.locator(".add-video-problem")).toBeEmpty();
  await expect(page.locator(".add-video-result[role=status]")).toBeEmpty();
  await expect(await importItem(page)).toBeEnabled();
});

test("the import takes one video from its one picker and adds it as a video, and the video picker is not used", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await fakePickVideo(page, "FAKE new clip.mp4");
  // The one picker hands a video that is the whole pick to the video import.
  await addVideo(page);
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: en("interface.AddVideo.added") }),
  ).toBeVisible();
  await expect(page.getByText("FAKE new clip.mp4").first()).toBeVisible();
  expect(await fakeCalls(page, "vault_import_any_pick")).toHaveLength(1);
  expect(await fakeCalls(page, "vault_import_video_pick")).toEqual([]);
  expect(await fakeCalls(page, "vault_import_video_picked")).toHaveLength(1);
  expect(await fakeCalls(page, "vault_import_picked")).toEqual([]);
});

test("a video picked with a document is refused in one sentence, and nothing is added", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await fakePickVideo(page, "FAKE mixed clip.mp4");
  await fakePickFiles(page, ["FAKE mixed letter.pdf"]);
  await addVideo(page);
  await expect(
    page.getByText(en("interface.AddVideo.videoAlone"), { exact: true }),
  ).toBeVisible();
  await expect(page.getByText("FAKE mixed clip.mp4")).toHaveCount(0);
  await expect(page.getByText("FAKE mixed letter.pdf")).toHaveCount(0);
  expect(await fakeCalls(page, "vault_import_video_picked")).toEqual([]);
  expect(await fakeCalls(page, "vault_import_picked")).toEqual([]);
});

test("cancelling the open file picker never dispatches the video import and a fresh pick works", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await scriptFake(page, "vault_import_any_pick", { pending: true });
  await addVideo(page);
  await expect
    .poll(() => fakeCalls(page, "vault_import_any_pick"))
    .toHaveLength(1);
  await fakeSettle(page, "vault_import_any_pick", { resolve: null });
  await expect(
    page.getByText(en("interface.VaultLibrary.noFilesSelectedNothingChanged"), {
      exact: true,
    }),
  ).toBeVisible();
  expect(await fakeCalls(page, "vault_import_video_picked")).toEqual([]);
  await fakePickVideo(page, "FAKE retry.mp4");
  await addVideo(page);
  await expect(page.getByText("FAKE retry.mp4").first()).toBeVisible();
  expect(await fakeCalls(page, "vault_import_video_picked")).toHaveLength(1);
});
