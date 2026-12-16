import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { UnlockVault } from "./VaultAuth";

// Two parts of "Forgot your passphrase?" on the unlock screen that the unlock screen's own tests
// do not reach (measured from VaultAuth.test.tsx, SeveralVaults.test.tsx and the screen-reader
// tests): the recovery form clearing what was typed when the app is hidden (VaultAuth.tsx l.757;
// the five-minute clear is covered in VaultApp.test.tsx), and, with several vaults, Recover or
// Set aside pressed with no username typed (l.688-689 and l.700-705). FAKE data only.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  setLocaleOverride(null);
});

const RECOVERY_KEY = "FAKE-ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-2345";
const NEW_PASSPHRASE = "FAKE new passphrase long enough";

function unlockScreen(several = false) {
  const onRecover = vi.fn(() => Promise.resolve());
  const onReset = vi.fn(() => Promise.resolve());
  render(
    <UnlockVault
      busy={false}
      notice=""
      autoLockMinutes={5}
      severalVaults={several ? {} : undefined}
      onUnlock={vi.fn(() => Promise.resolve())}
      onRecover={onRecover}
      onReset={onReset}
      restoreBridge={{
        pickRestoreSource: vi.fn().mockResolvedValue(null),
        inspectRestore: vi.fn(),
        restore: vi.fn(),
      }}
      onRestored={vi.fn()}
    />,
  );
  fireEvent.click(screen.getByText(humanText("Forgot your passphrase?")));
  return { onRecover, onReset };
}

const field = (label: string) => screen.getByLabelText(humanText(label));

function fillRecovery() {
  fireEvent.change(field("Recovery key"), { target: { value: RECOVERY_KEY } });
  fireEvent.change(field("New passphrase"), {
    target: { value: NEW_PASSPHRASE },
  });
  fireEvent.change(field("Confirm new passphrase"), {
    target: { value: NEW_PASSPHRASE },
  });
  fireEvent.click(
    screen.getByRole("button", { name: humanText("Show recovery key") }),
  );
}

function pageBecomes(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

describe("UnlockVault: Forgot your passphrase?", () => {
  it("clears the recovery key and the new passphrase when the app is hidden, and not when it comes back", () => {
    unlockScreen();
    fillRecovery();
    expect(field("Recovery key")).toHaveAttribute("type", "text");

    pageBecomes("visible");
    expect(field("Recovery key")).toHaveValue(RECOVERY_KEY);
    expect(field("New passphrase")).toHaveValue(NEW_PASSPHRASE);

    pageBecomes("hidden");
    expect(field("Recovery key")).toHaveValue("");
    expect(field("Recovery key")).toHaveAttribute("type", "password");
    expect(field("New passphrase")).toHaveValue("");
    expect(field("Confirm new passphrase")).toHaveValue("");
  });

  it("with several vaults, opens nothing with the recovery key until a username is typed", () => {
    const { onRecover } = unlockScreen(true);
    fillRecovery();
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Open with recovery key") }),
    );
    expect(onRecover).not.toHaveBeenCalled();
    expect(field("Vault username")).toHaveFocus();
    expect(field("Vault username")).toHaveAttribute("aria-invalid", "true");
    expect(
      screen.getByText(humanText("Enter your vault username.")),
    ).toBeVisible();

    fireEvent.change(field("Vault username"), {
      target: { value: "FAKE family" },
    });
    fillRecovery();
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Open with recovery key") }),
    );
    expect(onRecover).toHaveBeenCalledWith(
      RECOVERY_KEY,
      NEW_PASSPHRASE,
      "FAKE family",
    );
  });

  it("with several vaults, sets nothing aside until a username is typed", () => {
    const { onReset } = unlockScreen(true);
    fireEvent.change(field("Type RESET MYCARLOS VAULT"), {
      target: { value: "RESET MYCARLOS VAULT" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Set vault aside") }),
    );
    expect(onReset).not.toHaveBeenCalled();
    expect(field("Vault username")).toHaveFocus();

    fireEvent.change(field("Vault username"), {
      target: { value: "FAKE family" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Set vault aside") }),
    );
    expect(onReset).toHaveBeenCalledWith("RESET MYCARLOS VAULT", "FAKE family");
  });
});
