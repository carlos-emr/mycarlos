import type { Page } from "@playwright/test";

/** The Add file button beside the heading on a phone, or in the sidebar on desktop. */
export const addButton = (page: Page) =>
  page
    .getByRole("button", { name: /^(Add file|Working…)$/ })
    .locator("visible=true")
    .first();

export const addFileDialog = (page: Page) =>
  page.getByRole("dialog", { name: "Add file", exact: true });

export const newFolderButton = (page: Page) =>
  page
    .getByRole("button", { name: "New folder", exact: true })
    .locator("visible=true");

/** Opens the chooser if it is closed. */
export async function openAddFile(page: Page) {
  const dialog = addFileDialog(page);
  if (!(await dialog.isVisible())) await addButton(page).click();
  return dialog;
}

/** Presses the named action in the Add file dialog. */
export async function chooseAdd(page: Page, name: string) {
  const dialog = await openAddFile(page);
  await dialog.getByRole("button", { name, exact: true }).click();
}

/** The Sort or View menu button, named "Sort by: …" or "View: …". */
export const toolbarButton = (page: Page, menu: "Sort by" | "View") =>
  page.getByRole("button", { name: new RegExp(`^${menu}: `) });

/** Opens the Sort or View menu and presses its choice. */
export async function chooseToolbar(
  page: Page,
  menu: "Sort by" | "View",
  name: string,
) {
  await toolbarButton(page, menu).click();
  await page.getByRole("menuitemradio", { name, exact: true }).click();
}

/** Opens the head's "…" menu and presses its item whose name starts with `name`. */
export async function chooseHead(page: Page, name: string | RegExp) {
  await page.getByRole("button", { name: /^More for / }).click();
  await page.getByRole("menuitem", { name }).click();
}
