import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { humanText } from "../test/humanText";
import { CreateVault, UnlockVault } from "./VaultAuth";

// Several vaults on one device (#357), the screens: the unlock screen asks for a Vault name (pre-filled
// "Main") and a passphrase, like a username and a password, and the screen that sets up another vault.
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
const nameBox = () => screen.getByLabelText(humanText("Vault name"));
const unlock = () => screen.getByRole("button", { name: humanText("Unlock") });

describe("the unlock screen with several vaults", () => {
  afterEach(cleanup);

  it("asks for a vault name, pre-filled Main, and a passphrase, with no list, count or link to another vault", () => {
    unlockScreen();
    expect(nameBox()).toBeVisible();
    expect(nameBox()).toHaveValue("Main");
    expect(passphrase()).toBeVisible();
    expect(
      screen.getByText(humanText(/A name is not a password/)),
    ).toBeVisible();
    // Nothing says how many vaults there are or what any is called, and nothing offers a search.
    expect(document.body.textContent).not.toMatch(/\d+ vaults?\b/);
    expect(screen.queryByRole("list")).toBeNull();
    expect(screen.queryByText(humanText("Use a different vault"))).toBeNull();
    expect(screen.queryByText(humanText(/Find my other vaults/))).toBeNull();
    expect(document.querySelector("details.other-vaults")).toBeNull();
  });

  it("is as it always was where the native side cannot open a vault by name", () => {
    unlockScreen({ severalVaults: false });
    expect(screen.queryByLabelText(humanText("Vault name"))).toBeNull();
    expect(
      screen.queryByText(humanText(/A name is not a password/)),
    ).toBeNull();
  });

  it("unlocks the vault called Main with the pre-filled name and clears the passphrase", async () => {
    const user = userEvent.setup();
    const { onUnlock } = unlockScreen();
    await user.type(passphrase(), PASS);
    await user.click(unlock());
    expect(onUnlock).toHaveBeenCalledExactlyOnceWith(PASS, "Main");
    expect(passphrase()).toHaveValue("");
    expect(nameBox()).toHaveValue("Main");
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

  it("opens the device's own vault, with no name at all, when the name box is emptied", async () => {
    const user = userEvent.setup();
    const { onUnlock } = unlockScreen();
    await user.clear(nameBox());
    await user.type(passphrase(), PASS);
    await user.click(unlock());
    // Exactly one argument: no name, not even an empty one.
    expect(onUnlock.mock.calls[0]).toEqual([PASS]);
  });

  it("shows recovery, erasing and restoring only while the name says Main or is empty, since they act on the screen's own vault", async () => {
    const user = userEvent.setup();
    unlockScreen();
    const forgot = () =>
      screen.queryByText(humanText("Forgot your passphrase?"));
    const note = () =>
      screen.queryByText(humanText(/are for the vault called Main/));
    // Main, as pre-filled: the controls are there.
    expect(forgot()).toBeVisible();
    expect(note()).toBeNull();
    // Another vault's name: they are not offered, and the screen says what they are for.
    await user.clear(nameBox());
    await user.type(nameBox(), "FAKE Garden");
    expect(forgot()).toBeNull();
    expect(screen.queryByText(humanText("Restore from a backup"))).toBeNull();
    expect(note()).toBeVisible();
    // Main in any case or with spaces, or an emptied name (the device's own vault): back.
    await user.clear(nameBox());
    await user.type(nameBox(), "  main ");
    expect(forgot()).toBeVisible();
    // Main as the native side reads it: fullwidth letters, or an invisible character inside, or
    // a next-line character (U+0085) at either end (white space to Rust, which JavaScript's trim
    // does not remove).
    for (const main of ["Ｍａｉｎ", "Ma​in", "\u0085Main", "Main\u0085"]) {
      await user.clear(nameBox());
      await user.type(nameBox(), main);
      expect(forgot()).toBeVisible();
      expect(note()).toBeNull();
    }
    await user.clear(nameBox());
    expect(forgot()).toBeVisible();
    expect(note()).toBeNull();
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
  const vaultName = () =>
    screen.getByLabelText(humanText("Name for this vault"));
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

  it("needs a name of 1 to 64 characters, and hands name, passphrase and person on", () => {
    const { onCreate } = setUp();
    fireEvent.change(person(), { target: { value: "FAKE Robin" } });
    fillPassphrases();
    expect(create()).toBeDisabled();
    fireEvent.change(vaultName(), { target: { value: "x".repeat(65) } });
    expect(
      screen.getByText(humanText("Choose a name of 1 to 64 characters.")),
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

  it("the first vault's own setup screen has no name field and no Cancel", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    expect(
      screen.queryByLabelText(humanText("Name for this vault")),
    ).toBeNull();
    expect(
      screen.queryByRole("button", { name: humanText("Cancel") }),
    ).toBeNull();
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeVisible();
  });
});
