import { fireEvent, screen, within } from "@testing-library/react";
import type { UserEvent } from "@testing-library/user-event";
import { humanText } from "./humanText";

/** A menu item's name: its words, a pattern, or a matcher such as `humanText(...)` gives. */
type ItemName = string | RegExp | ((name: string) => boolean);

const addButton = () =>
  screen.getByRole("button", { name: humanText("Add file") });

function openChooser() {
  if (!screen.queryByRole("dialog", { name: humanText("Add file") }))
    fireEvent.click(addButton());
  return within(screen.getByRole("dialog", { name: humanText("Add file") }));
}

/** Opens a menu button's menu if it is not open, and returns the item named `name`, now. */
function openAndFind(trigger: HTMLElement, name: ItemName) {
  if (trigger.getAttribute("aria-expanded") !== "true")
    fireEvent.click(trigger);
  const accessibleName = typeof name === "string" ? humanText(name) : name;
  return (
    screen.queryByRole("menuitem", { name: accessibleName }) ??
    screen.getByRole("menuitemradio", { name: accessibleName })
  );
}

/** Find an action at the current location. File sources open in the chooser. */
export function addChoiceNow(name: ItemName) {
  const where = name === "New folder" ? screen : openChooser();
  return where.getByRole("button", {
    name: typeof name === "string" ? humanText(name) : name,
  });
}

export async function importChoice() {
  await screen.findByRole("button", { name: humanText("Add file") });
  return importChoiceNow();
}
export const importChoiceNow = () => addChoiceNow("Import file");

/** An item of the head's "…" menu (rename, details, hide). */
export const headMenuItemNow = (name: string | RegExp) =>
  openAndFind(
    screen.getByRole("button", { name: humanText(/^More for /) }),
    name,
  );

/** An item of the Sort or View menu: `menu` is "Sort by" or "View". */
export const toolbarMenuItemNow = (menu: "Sort by" | "View", name: string) =>
  openAndFind(
    screen.getByRole("button", { name: humanText(new RegExp(`^${menu}: `)) }),
    name,
  );

export function queryAddChoice(name: string | RegExp) {
  return openChooser().queryByRole("button", {
    name: typeof name === "string" ? humanText(name) : name,
  });
}

export async function chooseAdd(user: UserEvent, name: string) {
  if (name === "New folder") {
    await user.click(
      await screen.findByRole("button", { name: humanText(name) }),
    );
    return;
  }
  const dialog = screen.queryByRole("dialog", { name: humanText("Add file") });
  if (!dialog)
    await user.click(
      await screen.findByRole("button", { name: humanText("Add file") }),
    );
  await user.click(
    within(
      screen.getByRole("dialog", { name: humanText("Add file") }),
    ).getByRole("button", { name: humanText(name) }),
  );
}

/** With a `userEvent` user: opens the Sort or View menu and presses its choice `name`. */
export async function chooseToolbar(
  user: UserEvent,
  menu: "Sort by" | "View",
  name: string,
) {
  await user.click(
    await screen.findByRole("button", {
      name: humanText(new RegExp(`^${menu}: `)),
    }),
  );
  await user.click(
    await screen.findByRole("menuitemradio", { name: humanText(name) }),
  );
}
