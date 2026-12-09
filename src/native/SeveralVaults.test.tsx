import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { humanText } from "../test/humanText";
import { CreateVault, UnlockVault } from "./VaultAuth";

// Several vaults on one device (#357), the screens: the unlock screen asks for a Vault username (empty,
// and required, #489) and a passphrase, and the screens that set up a vault ask for its username.
// There is no list, no count and no "use a different vault" link (Ben, 30 Nov). FAKE values only.

const PASS = "river-azimuth-cobalt-sparrow-934";
const restoreBridge = {
  pickRestoreSource: vi.fn().mockResolvedValue(null),
  inspectRestore: vi.fn(),
  restore: vi.fn(),
};

function unlockScreen(
  options: { severalVaults?: boolean; setUp?: boolean } = {},
) {
  const onUnlock = vi.fn().mockResolvedValue(undefined);
  const onSetUp = vi.fn();
  render(
    <UnlockVault
      busy={false}
      notice=""
      autoLockMinutes={5}
      onUnlock={onUnlock}
      onRecover={vi.fn()}
      onReset={vi.fn()}
      restoreBridge={restoreBridge}
      onRestored={vi.fn()}
      severalVaults={
        options.severalVaults === false
          ? undefined
          : { onSetUp: options.setUp === false ? undefined : onSetUp }
      }
    />,
  );
  return { onUnlock, onSetUp };
}

const passphrase = () => screen.getByLabelText(humanText("Passphrase"));
const nameBox = () => screen.getByLabelText(humanText("Vault username"));
const unlock = () => screen.getByRole("button", { name: humanText("Unlock") });

describe("the unlock screen with several vaults", () => {
  afterEach(cleanup);

  it("asks for a vault username, empty and first, and a passphrase, with no list, count or link to another vault", () => {
    unlockScreen();
    expect(nameBox()).toBeVisible();
    expect(nameBox()).toHaveValue("");
    expect(nameBox()).toHaveFocus();
    // A password manager can fill it, as the username of the passphrase beside it.
    expect(nameBox()).toHaveAttribute("autocomplete", "username");
    expect(nameBox()).toHaveAttribute("aria-required", "true");
    expect(passphrase()).toBeVisible();
    expect(screen.getByText(humanText(/It is not a password/))).toBeVisible();
    // No vault is special: nothing on the screen names one.
    expect(document.body.textContent).not.toMatch(/\bMain\b/);
    // Nothing says how many vaults there are or what any is called, and nothing offers a search.
    expect(document.body.textContent).not.toMatch(/\d+ vaults?\b/);
    expect(screen.queryByRole("list")).toBeNull();
    expect(screen.queryByText(humanText("Use a different vault"))).toBeNull();
    expect(screen.queryByText(humanText(/Find my other vaults/))).toBeNull();
    expect(document.querySelector("details.other-vaults")).toBeNull();
  });

  it("is as it always was where the native side cannot open a vault by name", () => {
    unlockScreen({ severalVaults: false });
    expect(screen.queryByLabelText(humanText("Vault username"))).toBeNull();
    expect(screen.queryByText(humanText(/It is not a password/))).toBeNull();
    expect(passphrase()).toHaveFocus();
  });

  it("sends nothing without a username: says so beside the field, keeps the passphrase and goes to the field", async () => {
    const user = userEvent.setup();
    const { onUnlock } = unlockScreen();
    await user.type(passphrase(), PASS);
    await user.click(unlock());
    expect(onUnlock).not.toHaveBeenCalled();
    const missing = screen.getByRole("alert");
    expect(missing).toHaveTextContent("Enter your vault username.");
    expect(nameBox()).toHaveAttribute("aria-invalid", "true");
    expect(nameBox().getAttribute("aria-describedby")).toContain(missing.id);
    expect(nameBox()).toHaveFocus();
    expect(passphrase()).toHaveValue(PASS);
    // Spaces alone are no username either.
    await user.type(nameBox(), "   ");
    await user.click(unlock());
    expect(onUnlock).not.toHaveBeenCalled();
    // Typing one takes the message away, and Unlock sends both.
    await user.type(nameBox(), "Main");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(nameBox()).not.toHaveAttribute("aria-invalid");
    await user.click(unlock());
    expect(onUnlock).toHaveBeenCalledExactlyOnceWith(PASS, "Main");
    expect(passphrase()).toHaveValue("");
  });

  it("unlocks the vault of the name typed, without its spaces, clears the passphrase and keeps the name for another try", async () => {
    const user = userEvent.setup();
    const { onUnlock } = unlockScreen();
    await user.clear(nameBox());
    await user.type(nameBox(), "  FAKE Garden  ");
    await user.type(passphrase(), PASS);
    await user.click(unlock());
    expect(onUnlock).toHaveBeenCalledExactlyOnceWith(PASS, "FAKE Garden");
    expect(passphrase()).toHaveValue("");
    // After a wrong passphrase only the passphrase has to be typed again.
    expect(nameBox()).toHaveValue("  FAKE Garden  ");
  });

  it("shows recovery, erasing and restoring whatever username is typed, since they act on the vault whose username it is (#489)", async () => {
    const user = userEvent.setup();
    unlockScreen();
    const offered = () => {
      expect(
        screen.getByText(humanText("Forgot your passphrase?")),
      ).toBeVisible();
      expect(
        screen.getByText(humanText("Restore from a backup")),
      ).toBeVisible();
      // No note that they are for Main only: the typed username chooses the vault natively.
      expect(
        screen.queryByText(humanText(/are for the vault called Main/)),
      ).toBeNull();
    };
    // Empty, as the screen starts.
    offered();
    // Another vault's username, Main in any case or with spaces, and the forms the native side
    // reads as Main (fullwidth letters, an invisible character inside, a next-line character at
    // either end): the controls stay, with nothing hidden or shown by what is typed, so the screen
    // says nothing about which usernames exist.
    for (const typed of [
      "FAKE Garden",
      "  main ",
      "Ｍａｉｎ",
      "Ma​in",
      "\u0085Main",
      "Main\u0085",
    ]) {
      await user.clear(nameBox());
      await user.type(nameBox(), typed);
      offered();
    }
    await user.clear(nameBox());
    offered();
  });

  it("keeps the name typed after a submit so only the passphrase has to be typed again", async () => {
    const user = userEvent.setup();
    unlockScreen();
    await user.clear(nameBox());
    await user.type(nameBox(), "FAKE Garden");
    await user.type(passphrase(), PASS);
    await user.click(unlock());
    expect(nameBox()).toHaveValue("FAKE Garden");
    expect(passphrase()).toHaveValue("");
  });

  it("offers 'Set up a new vault' on the lock screen, and nothing to find or name other vaults", async () => {
    const user = userEvent.setup();
    const { onSetUp } = unlockScreen();
    await user.click(
      screen.getByRole("button", { name: humanText("Set up a new vault…") }),
    );
    expect(onSetUp).toHaveBeenCalledTimes(1);
  });

  it("offers no set-up button where the native side cannot add a vault", () => {
    unlockScreen({ setUp: false });
    expect(
      screen.queryByRole("button", { name: humanText("Set up a new vault…") }),
    ).toBeNull();
  });
});

describe("setting up another vault", () => {
  afterEach(cleanup);

  const setUp = (
    onCreate = vi.fn().mockResolvedValue(undefined),
    fromLockScreen = false,
  ) => {
    const onCancel = vi.fn();
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
        newVault={{ onCancel, fromLockScreen }}
      />,
    );
    return { onCreate, onCancel };
  };
  const fillPassphrases = () => {
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i)))
      fireEvent.change(field, { target: { value: PASS } });
  };
  const person = () =>
    screen.getByLabelText(humanText("Whose records will you keep here?"));
  const vaultName = () => screen.getByLabelText(humanText("Vault username"));
  const create = () =>
    screen.getByRole("button", { name: humanText("Set up vault") });

  it("says what it does, that other vaults are not touched, and that the name is not a password", () => {
    setUp();
    expect(
      screen.getByRole("heading", { name: humanText("Set up a new vault") }),
    ).toBeVisible();
    expect(
      screen.getByText(
        humanText(
          "Your other vaults are not touched: each keeps its own passphrase and recovery key.",
        ),
      ),
    ).toBeVisible();
    expect(
      screen.getByText(
        humanText(/It is not a password: anyone who holds this device/),
      ),
    ).toBeVisible();
    expect(
      screen.getByText(
        humanText(
          "Choosing Set up vault locks this vault, then opens the new one.",
        ),
      ),
    ).toBeVisible();
    // Another vault is not restored from here.
    expect(screen.queryByText(humanText(/Restore/))).toBeNull();
  });

  it("says, from an open vault, that this vault is locked first and that the device asks for a confirmation", () => {
    setUp();
    expect(
      screen.getByText(humanText(/This vault is locked first/)),
    ).toBeVisible();
    expect(
      screen.getByText(
        humanText(
          "Choosing Set up vault first asks this device to confirm, in a window of its own that this app cannot click. Nothing is created unless you agree there.",
        ),
      ),
    ).toBeVisible();
  });

  it("says, from the lock screen, that the device asks for a confirmation and does not claim a vault is locked first", () => {
    setUp(undefined, true);
    expect(
      screen.getByText(
        humanText(
          "A new vault on this device has its own passphrase, recovery key and people.",
        ),
      ),
    ).toBeVisible();
    expect(screen.queryByText(humanText(/locked first/))).toBeNull();
    expect(
      screen.queryByText(humanText(/locks this vault, then opens/)),
    ).toBeNull();
    expect(
      screen.getByText(humanText(/asks this device to confirm/)),
    ).toBeVisible();
    // Still says the other vaults are not touched.
    expect(
      screen.getByText(humanText(/Your other vaults are not touched/)),
    ).toBeVisible();
  });

  it("needs a username of 1 to 64 characters, and hands username, passphrase and person on", () => {
    const { onCreate } = setUp();
    expect(vaultName()).toHaveAttribute("autocomplete", "username");
    fireEvent.change(person(), { target: { value: "FAKE Robin" } });
    fillPassphrases();
    expect(create()).toBeDisabled();
    fireEvent.change(vaultName(), { target: { value: "x".repeat(65) } });
    expect(
      screen.getByText(humanText("Choose a username of 1 to 64 characters.")),
    ).toBeVisible();
    expect(create()).toBeDisabled();
    fireEvent.change(vaultName(), { target: { value: "  FAKE Garden " } });
    expect(create()).toBeEnabled();
    fireEvent.click(create());
    expect(onCreate).toHaveBeenCalledExactlyOnceWith(
      "FAKE Robin",
      PASS,
      undefined,
      "FAKE Garden",
    );
  });

  it("can be cancelled, which sets nothing up", () => {
    const { onCreate, onCancel } = setUp();
    fireEvent.click(screen.getByRole("button", { name: humanText("Cancel") }));
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onCreate).not.toHaveBeenCalled();
  });

  it("the first vault's own setup screen has no username field where vaults are not opened by one, and no Cancel", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    expect(screen.queryByLabelText(humanText("Vault username"))).toBeNull();
    expect(
      screen.queryByRole("button", { name: humanText("Cancel") }),
    ).toBeNull();
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeVisible();
  });

  it("the first vault's setup screen asks for its username where vaults are opened by one, and hands it on", () => {
    const onCreate = vi.fn().mockResolvedValue(undefined);
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
        askVaultName
      />,
    );
    const createVault = () =>
      screen.getByRole("button", { name: humanText("Create vault") });
    // Still the first vault's screen: no Cancel, and nothing about other vaults.
    expect(
      screen.queryByRole("button", { name: humanText("Cancel") }),
    ).toBeNull();
    expect(screen.queryByText(humanText(/other vaults/))).toBeNull();
    fireEvent.change(person(), { target: { value: "FAKE Robin" } });
    fillPassphrases();
    // Required: Create waits for it.
    expect(vaultName()).toBeRequired();
    expect(createVault()).toBeDisabled();
    fireEvent.change(vaultName(), { target: { value: " FAKE Robin " } });
    expect(createVault()).toBeEnabled();
    fireEvent.click(createVault());
    expect(onCreate).toHaveBeenCalledExactlyOnceWith(
      "FAKE Robin",
      PASS,
      undefined,
      "FAKE Robin",
    );
  });
});
