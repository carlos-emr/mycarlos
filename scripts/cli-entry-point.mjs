import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** Whether Node was asked to run this file directly, including through a symlink. */
export function isCliEntryPoint(moduleUrl) {
  const entry = process.argv[1];
  if (!entry) return false;
  try {
    return (
      realpathSync.native(entry) ===
      realpathSync.native(fileURLToPath(moduleUrl))
    );
  } catch {
    // An importing program can have an arbitrary command-line argument here.
    return false;
  }
}
