// Windows's side of "Open with" and "Send to" (#23) for the native Windows tests: the registry,
// ShellExecuteEx with the ProgID and the Send To shortcut, asked through
// scripts/windows-shell/receive.ps1. Shared by open-with-send-to.spec.ts and
// uninstall-reinstall.spec.ts.
import { execFile } from "node:child_process";
import { dirname, resolve } from "node:path";
import { promisify } from "node:util";

export const ENABLED = process.env.MYCARLOS_WINDOWS_DIALOG_TESTS === "1";
export const PROG_ID = "ca.carlos.mycarlos.pdf";
export const PRODUCT_NAME = "myCarlos Evaluation";

export interface ShellState {
  progIdCommand: string | null;
  friendlyName: string | null;
  offered: boolean;
  hkcuPdfDefault: string | null;
  hkcrPdfDefault: string | null;
  userChoice: string | null;
  sendTo: { link: string; name: string; target: string }[];
  mentions: string[];
  exe: string;
}

export const run = promisify(execFile);

/** The folder of the app the CI job installed (MYCARLOS_WINDOWS_APP). */
export function installDir(): string {
  const app = process.env.MYCARLOS_WINDOWS_APP;
  if (!app) throw new Error("Set MYCARLOS_WINDOWS_APP to the installed app");
  return dirname(app);
}

export async function shell<T>(
  action: string,
  paths: string[] = [],
): Promise<T> {
  const { stdout } = await run(
    "powershell.exe",
    [
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      resolve("scripts/windows-shell/receive.ps1"),
      "-Action",
      action,
      "-InstallDir",
      installDir(),
      ...paths,
    ],
    { timeout: 120_000, maxBuffer: 4 * 1024 * 1024 },
  );
  return JSON.parse(stdout) as T;
}

export const sameText = (a: string | null | undefined, b: string) =>
  (a ?? "").toLowerCase() === b.toLowerCase();
