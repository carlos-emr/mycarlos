import { describe, expect, it } from "vitest";
import { needsYouCount, notificationCount } from "./notificationCount";

const quiet = {
  detailsReminder: false,
  backupReminder: false,
  recoveryKeyMissing: false,
  newDocuments: 0,
};

describe("what the Notifications bell counts", () => {
  it("is zero when nothing waits", () => {
    expect(notificationCount(quiet)).toBe(0);
    expect(needsYouCount(quiet)).toBe(0);
  });

  it("counts each reminder once and each new document once", () => {
    expect(
      notificationCount({
        detailsReminder: true,
        backupReminder: true,
        recoveryKeyMissing: true,
        newDocuments: 4,
      }),
    ).toBe(7);
    expect(needsYouCount({ ...quiet, backupReminder: true })).toBe(1);
    expect(notificationCount({ ...quiet, newDocuments: 3 })).toBe(3);
  });

  it("never goes below zero, whatever the count of new documents says", () => {
    expect(notificationCount({ ...quiet, newDocuments: -2 })).toBe(0);
  });
});
