// "Open with" and "Send to" on the INSTALLED Windows app (#23, design section 1.4): the installer
// offers myCarlos as an extra app for PDFs and never as the default, a file reaches the running
// app (or starts it) through Windows's own shell, and it waits for the patient behind the vault.
// That the uninstaller takes every entry away is uninstall-reinstall.spec.ts, which runs after
// every other spec (its own project in playwright.windows.config.ts).
//
// RUN: in the Windows CI job's "Test installed Windows navigation and confirmation dialogs" step
// (MYCARLOS_WINDOWS_DIALOG_TESTS=1, MYCARLOS_WINDOWS_APP = the app the job installed). A debug
// build is needed: every app started here keeps its data in a fresh test folder.
//
// Windows's side (the registry, ShellExecuteEx with the ProgID, the Send To shortcut) is done by
// scripts/windows-shell/receive.ps1. What it cannot show: the menus themselves in Explorer or
// Outlook (TESTING.md has the hands-on check). FAKE files only.
import { expect, test } from "@playwright/test";
import { copyFile, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { openInstalledApp, type AppSession } from "./appSession";
import { createFakeVault, FAKE_PASSPHRASE, SAMPLES, snapshot } from "./vault";
import {
  ENABLED,
  PROG_ID,
  PRODUCT_NAME,
  sameText,
  shell,
  type ShellState,
} from "./windowsShell";

test.describe.configure({ mode: "serial" });
test.skip(!ENABLED, "Set MYCARLOS_WINDOWS_DIALOG_TESTS=1 on a Windows runner");

interface Waiting {
  files: {
    id: string;
    name: string;
    needsConfirm: boolean;
    sealed: boolean;
  }[];
}
interface Accepted {
  imported: string[];
  notPdf: string[];
  unreadable: string[];
}

let work: string;
/** FAKE copies with names that need quoting (spaces, non-ASCII, brackets), and one that is not a
 * PDF though it is named like one. */
let files: { first: string; second: string; third: string; notPdf: string };
let installed: ShellState;

const waiting = (session: AppSession) => session.call<Waiting>("received_list");

/** Waits until the waiting list holds `count` files, and returns it. */
async function waitFor(session: AppSession, count: number) {
  let last: Waiting = { files: [] };
  await expect
    .poll(
      async () => {
        last = await waiting(session);
        return last.files.length;
      },
      { timeout: 30_000 },
    )
    .toBe(count);
  return last;
}

/** Waits for a process to end (a second start of myCarlos hands its files over and quits). */
async function waitForExit(pid: number) {
  const deadline = Date.now() + 30_000;
  while (pid > 0 && Date.now() < deadline) {
    try {
      process.kill(pid, 0);
    } catch {
      return;
    }
    await new Promise((done) => setTimeout(done, 250));
  }
  if (pid > 0) throw new Error(`process ${pid} did not end in 30 s`);
  await new Promise((done) => setTimeout(done, 5_000));
}

/** An app with an empty test folder and a new FAKE vault, unlocked. */
async function appWithVault(
  playwright: Parameters<typeof openInstalledApp>[0],
  testInfo: Parameters<typeof openInstalledApp>[1],
) {
  const session = await openInstalledApp(playwright, testInfo);
  try {
    expect(
      session.testHomeHonoured,
      "Needs a debug build that keeps its data in the test folder",
    ).toBe(true);
    await createFakeVault(session);
    return session;
  } catch (error) {
    await session.stop();
    throw error;
  }
}

async function accept(session: AppSession, ids: string[]) {
  return session.call<Accepted>("received_accept", { request: { ids } });
}

test.beforeAll(async () => {
  expect(process.platform, "Run this suite on Windows").toBe("win32");
  work = await mkdtemp(join(tmpdir(), "mycarlos-open-with-"));
  files = {
    first: join(work, "FAKE José 结果 bloodwork.pdf"),
    second: join(work, "FAKE cardiology letter (copy).pdf"),
    third: join(work, "FAKE imaging report.pdf"),
    notPdf: join(work, "FAKE not a document.pdf"),
  };
  await copyFile(
    join(SAMPLES, "FAKE_Avery_Patient_Bloodwork.pdf"),
    files.first,
  );
  await copyFile(
    join(SAMPLES, "FAKE_Avery_Patient_Cardiology_Letter.pdf"),
    files.second,
  );
  await copyFile(
    join(SAMPLES, "FAKE_Morgan_Patient_Imaging_Report.pdf"),
    files.third,
  );
  await writeFile(files.notPdf, "FAKE text that only has a PDF's name\n");
});

test.afterAll(async () => {
  if (work) await rm(work, { recursive: true, force: true });
});

test("the installer offers myCarlos in Open with and Send to, and leaves the PDF default alone", async () => {
  installed = await shell<ShellState>("State");
  expect(installed.offered, ".pdf\\OpenWithProgids names the ProgID").toBe(
    true,
  );
  expect(
    sameText(installed.progIdCommand, `"${installed.exe}" "%1"`),
    `the open command: ${installed.progIdCommand}`,
  ).toBe(true);
  expect(installed.friendlyName).toBe(PRODUCT_NAME);
  expect(installed.sendTo.map((link) => link.name)).toEqual([PRODUCT_NAME]);
  expect(sameText(installed.sendTo[0].target, installed.exe)).toBe(true);
  // Never the default: not in HKCU's .pdf, not in the merged view Windows reads, not Explorer's
  // choice.
  for (const value of [
    installed.hkcuPdfDefault,
    installed.hkcrPdfDefault,
    installed.userChoice,
  ])
    expect(value ?? "").not.toBe(PROG_ID);
  // The scan the uninstall test relies on finds the entries while they are there.
  expect(
    installed.mentions.some((key) => key.toLowerCase().includes(PROG_ID)),
    JSON.stringify(installed.mentions),
  ).toBe(true);
});

test("Open with a FAKE PDF while myCarlos runs unlocked: it waits for the patient's yes, then goes in", async ({
  playwright,
}, testInfo) => {
  const session = await appWithVault(playwright, testInfo);
  try {
    expect((await waiting(session)).files).toEqual([]);
    const opened = await shell<{ error: number; pid: number }>("OpenWith", [
      files.first,
    ]);
    expect(opened.error, "ShellExecuteEx with the ProgID").toBe(0);
    await waitForExit(opened.pid);
    const [file] = (await waitFor(session, 1)).files;
    expect(file).toMatchObject({
      name: basename(files.first),
      needsConfirm: true,
      sealed: false,
    });
    const before = (await snapshot(session)).records.length;
    const done = await accept(session, [file.id]);
    expect(done.imported).toHaveLength(1);
    expect((await snapshot(session)).records).toHaveLength(before + 1);
    expect((await waiting(session)).files).toEqual([]);
  } finally {
    await session.stop();
  }
});

test("Send to several files while myCarlos is unlocked: each waits, and the one that is not a PDF is refused", async ({
  playwright,
}, testInfo) => {
  const session = await appWithVault(playwright, testInfo);
  try {
    const sent = await shell<{ link: string; pid: number }>("SendTo", [
      files.first,
      files.second,
      files.notPdf,
    ]);
    expect(sent.link).toBe(PRODUCT_NAME);
    await waitForExit(sent.pid);
    const listed = (await waitFor(session, 3)).files;
    expect(listed.map((file) => file.name).sort()).toEqual(
      [files.first, files.second, files.notPdf].map((f) => basename(f)).sort(),
    );
    expect(listed.every((file) => file.needsConfirm && !file.sealed)).toBe(
      true,
    );
    const before = (await snapshot(session)).records.length;
    const done = await accept(
      session,
      listed.map((file) => file.id),
    );
    // Checked from the bytes (%PDF-), not the name: the text file is named and left out.
    expect(done.imported).toHaveLength(2);
    expect(done.notPdf).toEqual([basename(files.notPdf)]);
    expect((await snapshot(session)).records).toHaveLength(before + 2);
  } finally {
    await session.stop();
  }
});

test("Send to several files while myCarlos is locked: sealed with no names shown, offered after unlock", async ({
  playwright,
}, testInfo) => {
  const session = await appWithVault(playwright, testInfo);
  try {
    // An unlocked ask makes the vault's inbox key, as the page's first ask after an unlock does.
    expect((await waiting(session)).files).toEqual([]);
    await session.call("vault_lock");
    expect(await session.call("vault_status")).toBe("locked");
    const sent = await shell<{ link: string; pid: number }>("SendTo", [
      files.second,
      files.third,
      files.notPdf,
    ]);
    await waitForExit(sent.pid);
    // While locked, nothing that names a file reaches the page. (`every` also holds for an empty
    // list: that the files did arrive while locked is shown after unlock, where they are `sealed`.)
    const locked = await waiting(session);
    expect(locked.files.every((file) => file.name === "")).toBe(true);
    for (const path of [files.second, files.third, files.notPdf])
      expect(JSON.stringify(locked)).not.toContain(basename(path));

    await session.call("vault_unlock", {
      request: { passphrase: FAKE_PASSPHRASE },
    });
    const offered = (await waitFor(session, 2)).files;
    // The two PDFs, from the sealed inbox; the text file was never kept.
    expect(offered.map((file) => file.name).sort()).toEqual(
      [files.second, files.third].map((f) => basename(f)).sort(),
    );
    expect(offered.every((file) => file.sealed && file.needsConfirm)).toBe(
      true,
    );
    const done = await accept(
      session,
      offered.map((file) => file.id),
    );
    expect(done.imported).toHaveLength(2);
  } finally {
    await session.stop();
  }
});

test("Open with starts myCarlos when it is not running: the file waits behind the vault", async ({
  playwright,
}, testInfo) => {
  // The command line the ProgID's command makes: the program, then the file.
  const session = await openInstalledApp(playwright, testInfo, [files.first]);
  try {
    expect(session.testHomeHonoured).toBe(true);
    const before = await waitFor(session, 1);
    expect(before.files[0].name, "no vault is open: no name").toBe("");
    await createFakeVault(session);
    const [file] = (await waitFor(session, 1)).files;
    expect(file).toMatchObject({
      name: basename(files.first),
      needsConfirm: true,
    });
    expect((await accept(session, [file.id])).imported).toHaveLength(1);
  } finally {
    await session.stop();
  }
});
