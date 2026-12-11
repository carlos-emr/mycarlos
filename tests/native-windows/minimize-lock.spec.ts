import { expect, test } from "@playwright/test";
import { execFile } from "node:child_process";
import { resolve } from "node:path";
import { promisify } from "node:util";
import { openInstalledApp } from "./appSession";
import { createFakeVault, eraseFakeVault, type FakeVault } from "./vault";
import { translate } from "../support/fluent";

const TITLE = "myCarlos Evaluation — sample data only";

async function changeWindowState(
  appPid: number,
  action: "minimize" | "restore",
) {
  const { stdout } = await promisify(execFile)(
    "powershell.exe",
    [
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      resolve("scripts/native-dialogs/windows.ps1"),
      "-AppPid",
      String(appPid),
      "-Title",
      TITLE,
      "-Action",
      action,
      "-TimeoutSeconds",
      "25",
    ],
    { timeout: 25_000 },
  );
  return JSON.parse(stdout) as {
    hwnd: number;
    wasMinimized: boolean;
    minimized: boolean;
  };
}

test.skip(
  process.env.MYCARLOS_WINDOWS_DIALOG_TESTS !== "1" &&
    process.env.MYCARLOS_WINDOWS_PLAYTESTS !== "1",
  "Requires installed Windows smoke with a synthetic vault",
);

test("minimizing the installed window locks the vault before restoring it", async ({
  playwright,
}, testInfo) => {
  const session = await openInstalledApp(playwright, testInfo);
  let vault: FakeVault | undefined;
  try {
    vault = await createFakeVault(session, "FAKE Minimize Lock");
    await session.page.reload();
    const lockNow = session.page.getByRole("button", {
      name: translate("en", "security.lockNow"),
      exact: true,
    });
    await expect(lockNow).toBeVisible();
    const status = () => session.call<string>("vault_status");
    expect(await status()).toBe("unlocked");

    let minimized: Awaited<ReturnType<typeof changeWindowState>> | undefined;
    try {
      minimized = await changeWindowState(session.appPid, "minimize");
      expect(minimized).toMatchObject({ wasMinimized: false, minimized: true });
      await expect
        .poll(status, {
          message: "Native vault status while the window is minimized",
        })
        .toBe("locked");
    } finally {
      const restored = await changeWindowState(session.appPid, "restore");
      if (minimized) {
        expect(restored).toEqual({
          hwnd: minimized.hwnd,
          wasMinimized: true,
          minimized: false,
        });
      }
    }

    await expect(
      session.page.getByRole("heading", {
        name: translate("en", "unlock.title"),
        exact: true,
      }),
    ).toBeVisible();
    await expect(lockNow).toHaveCount(0);
    expect(await status()).toBe("locked");
  } finally {
    try {
      if (vault) await eraseFakeVault(session, vault.firstPersonName);
    } finally {
      await session.stop();
    }
  }
});
