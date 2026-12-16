import { describe, expect, it } from "vitest";
import { ANNOUNCE_DELAY_MS } from "./announce";

// A status line is read out only when its text changes while it is in the accessibility tree, so
// a message for a line that has just appeared is written a moment after it appears. The wait has
// to be real (a zero would write into a line the screen reader has not yet seen) and short (a
// long one would read the message after the patient has moved on).

describe("ANNOUNCE_DELAY_MS", () => {
  it("is a whole number of milliseconds, not zero", () => {
    expect(Number.isInteger(ANNOUNCE_DELAY_MS)).toBe(true);
    expect(ANNOUNCE_DELAY_MS).toBeGreaterThanOrEqual(100);
  });

  it("is short enough that the message is still current when it is read", () => {
    expect(ANNOUNCE_DELAY_MS).toBeLessThanOrEqual(1000);
  });
});
