// The uninstaller takes away every "Open with" and "Send to" entry the installer added (#23), and
// installing again brings them back, with the PDF default untouched both times.
//
// RUN: in the Windows CI job's "Test installed Windows navigation and confirmation dialogs" step,
// after `tauri build --bundles nsis`, so the installer is in src-tauri/target/debug/bundle/nsis.
// It uninstalls the app the job installed, so playwright.windows.config.ts runs it as its own
// project after every other spec. It always installs the app again in the same folder, in a
// `finally`, before it checks anything: a failed uninstall or a failed check still leaves the job
// with an installed app. It starts no app, so it adds one uninstall and one install to the step.
// When another spec fails, Playwright skips this project (its dependency failed), so the app the
// job installed is never removed on a run that is already red.
import { expect, test } from "@playwright/test";
import { readdir } from "node:fs/promises";
import { join, resolve } from "node:path";
import {
  ENABLED,
  PRODUCT_NAME,
  installDir,
  run,
  sameText,
  shell,
  type ShellState,
} from "./windowsShell";

test.skip(!ENABLED, "Set MYCARLOS_WINDOWS_DIALOG_TESTS=1 on a Windows runner");

test("uninstall takes every entry away; installing again brings them back and leaves the PDF default as it was", async () => {
  expect(process.platform, "Run this suite on Windows").toBe("win32");
  const folder = installDir();
  const bundle = resolve("src-tauri/target/debug/bundle/nsis");
  const setups = (await readdir(bundle)).filter((name) =>
    name.endsWith("-setup.exe"),
  );
  // Before anything is removed: the installer to put the app back is there.
  expect(setups, "one installer in the bundle folder").toHaveLength(1);
  const before = await shell<ShellState>("State");
  expect(before.offered, "the installed app offers itself to begin with").toBe(
    true,
  );

  // Both are set once the block below has run without throwing.
  let removed!: ShellState;
  let again!: ShellState;
  try {
    // `_?=` runs it in place and makes it wait; it must be the last argument, unquoted.
    await run(join(folder, "uninstall.exe"), [`/S _?=${folder}`], {
      timeout: 180_000,
      windowsVerbatimArguments: true,
    });
    removed = await shell<ShellState>("State");
  } finally {
    // Always: the job's app goes back where it was, whatever happened above.
    await run(join(bundle, setups[0]), [`/S /D=${folder}`], {
      timeout: 300_000,
      windowsVerbatimArguments: true,
    });
    again = await shell<ShellState>("State");
  }

  expect(removed.offered).toBe(false);
  expect(removed.progIdCommand).toBeNull();
  expect(removed.sendTo).toEqual([]);
  expect(removed.mentions, "HKCU\\Software\\Classes entries left").toEqual([]);
  // Uninstalling changed no default either.
  expect(removed.hkcuPdfDefault).toBe(before.hkcuPdfDefault);
  expect(removed.hkcrPdfDefault).toBe(before.hkcrPdfDefault);
  expect(removed.userChoice).toBe(before.userChoice);

  expect(again.offered).toBe(true);
  expect(sameText(again.progIdCommand, `"${again.exe}" "%1"`)).toBe(true);
  expect(again.sendTo.map((link) => link.name)).toEqual([PRODUCT_NAME]);
  // Installing set no default: what it was without myCarlos, it is with it.
  expect(again.hkcuPdfDefault).toBe(removed.hkcuPdfDefault);
  expect(again.hkcrPdfDefault).toBe(removed.hkcrPdfDefault);
  expect(again.userChoice).toBe(removed.userChoice);
});
