import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PortalLinkSummary, SnapshotCapture } from "../vault";
import {
  CHECK_DELAYS_MS,
  type ApprovalPoll,
  type CheckChange,
  useApprovalPolling,
} from "./useApprovalPolling";

// A check's failure that comes back after the vault was read again (useApprovalPolling.ts l.414-419,
// which the clinic view's tests do not reach). The check began against one capture of the vault;
// if a newer capture has been taken since, the failure belongs to the older state and is not
// shown over the newer one. A failure that says it came after the newer capture is shown. FAKE
// data only.

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

const LINK: PortalLinkSummary = {
  id: "FAKE-link",
  portalBase: "https://portal.example.invalid",
  deviceName: "FAKE phone",
  profileId: "p1",
  clinicName: "FAKE clinic",
  fingerprints: [],
  incomplete: false,
  deviceKeyId: "FAKE-key",
  deviceFingerprint: "FAKE-fingerprint",
  approvalRequested: true,
  clinicApproved: false,
  approvalStatus: "pending",
};

const capture = (sequence: number, epoch = "FAKE-epoch"): SnapshotCapture => ({
  epoch,
  sequence,
});

/** Opens the hook at capture 1, lets the first check start, and returns a way to end it. */
async function firstCheckRunning() {
  let finish!: (outcome: ApprovalPoll) => void;
  const poll = vi.fn(
    () => new Promise<ApprovalPoll>((done) => (finish = done)),
  );
  const onChange = vi.fn<(change: CheckChange) => void>();
  const view = renderHook(
    ({ now }: { now: SnapshotCapture }) =>
      useApprovalPolling({
        links: [LINK],
        capture: now,
        poll,
        enabled: true,
        busy: false,
        onChange,
      }),
    { initialProps: { now: capture(1) } },
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(CHECK_DELAYS_MS[0]);
  });
  expect(poll).toHaveBeenCalledExactlyOnceWith("FAKE-link");
  return {
    onChange,
    readAgain: (now: SnapshotCapture) => view.rerender({ now }),
    end: async (outcome: ApprovalPoll) => {
      await act(async () => {
        finish(outcome);
        await vi.advanceTimersByTimeAsync(0);
      });
    },
  };
}

describe("useApprovalPolling: a failed check against an older capture", () => {
  it("is shown when the vault was not read again meanwhile", async () => {
    const { onChange, end } = await firstCheckRunning();
    await end({ error: new Error("FAKE fault") });
    expect(onChange).toHaveBeenCalledOnce();
    const [change] = onChange.mock.calls[0];
    expect(change.after.live?.kind).toBe("failed");
    expect(change.afterCapture).toEqual(capture(1));
  });

  it("is not shown when the vault was read again while it ran", async () => {
    const { onChange, readAgain, end } = await firstCheckRunning();
    readAgain(capture(2));
    await end({ error: new Error("FAKE fault") });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("is shown when it says it came after the newer capture", async () => {
    const { onChange, readAgain, end } = await firstCheckRunning();
    readAgain(capture(2));
    await end({ error: new Error("FAKE fault"), afterCapture: capture(2) });
    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0].afterCapture).toEqual(capture(2));
  });

  it("is not shown when it came after a capture of another run of the vault", async () => {
    const { onChange, readAgain, end } = await firstCheckRunning();
    readAgain(capture(2));
    await end({
      error: new Error("FAKE fault"),
      afterCapture: capture(9, "FAKE-other-epoch"),
    });
    expect(onChange).not.toHaveBeenCalled();
  });
});
