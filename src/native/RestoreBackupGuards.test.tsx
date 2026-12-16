import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride, translate } from "../i18n";
import { humanText } from "../test/humanText";
import { RestoreBackup } from "./RestoreBackup";

// Two guards of the restore screen that its own tests do not reach (measured from
// RestoreBackup.test.tsx: lines 199-205 and 237): a Check made while the vault's username is not
// a valid name, and a second Restore that lands before the first has been drawn as busy.
// FAKE data only.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => {
  cleanup();
  setLocaleOverride(null);
});

const SECRET = "FAKE-river-azimuth-cobalt-sparrow-934";

function bridgeWith(restore = vi.fn().mockResolvedValue(true)) {
  return {
    pickRestoreSource: vi.fn().mockResolvedValue("FAKE-pick"),
    inspectRestore: vi.fn().mockResolvedValue({
      replaces: "nothing" as const,
      differsFromThisDevice: false,
      documentCount: 2,
      leftOut: 0,
    }),
    restore,
  };
}

async function choose(user: ReturnType<typeof userEvent.setup>) {
  await user.click(
    screen.getByRole("button", { name: humanText("Choose backup file…") }),
  );
  await user.type(
    await screen.findByLabelText(humanText("Backup passphrase")),
    SECRET,
  );
}

describe("RestoreBackup: its guards", () => {
  it("checks nothing while the username is not a valid name: it says so and sends the patient to the field", async () => {
    const user = userEvent.setup();
    const bridge = bridgeWith();
    const onInvalidVaultName = vi.fn();
    render(
      <RestoreBackup
        bridge={bridge}
        onRestored={vi.fn()}
        vaultName={null}
        onInvalidVaultName={onInvalidVaultName}
      />,
    );
    await choose(user);
    await user.click(
      screen.getByRole("button", { name: humanText("Check backup") }),
    );
    expect(onInvalidVaultName).toHaveBeenCalledTimes(1);
    expect(bridge.inspectRestore).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveHumanTextContent(
      translate("en", "unlock.vaultName.missing"),
    );
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    expect(
      screen.queryByRole("button", { name: humanText("Restore backup") }),
    ).toBeNull();
  });

  it("restores once when Restore is pressed twice before the screen shows it is busy", async () => {
    const user = userEvent.setup();
    let finish!: (done: boolean) => void;
    const restore = vi.fn(
      () => new Promise<boolean>((done) => (finish = done)),
    );
    const onRestored = vi.fn();
    render(
      <RestoreBackup bridge={bridgeWith(restore)} onRestored={onRestored} />,
    );
    await choose(user);
    await user.click(
      screen.getByRole("button", { name: humanText("Check backup") }),
    );
    const button = await screen.findByRole("button", {
      name: humanText("Restore backup"),
    });
    // Both presses inside one act: React draws nothing between them, so the second meets the
    // button still enabled, as a fast double press can on a slow device.
    await act(async () => {
      fireEvent.click(button);
      fireEvent.click(button);
    });
    expect(restore).toHaveBeenCalledTimes(1);
    await act(async () => finish(true));
    expect(onRestored).toHaveBeenCalledTimes(1);
  });
});
