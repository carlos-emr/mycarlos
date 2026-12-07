import { humanValue } from "../test/humanText";
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from "vitest";
import {
  ZOOM_LEVELS,
  normalizeZoom,
  readTypedZoom,
  readZoom,
  startZoom,
  wheelTurn,
  zoomAfter,
  zoomPercent,
  zoomRequestOfKey,
} from "./zoom";

const KEY = "mycarlos.zoom.v1";
const SMALLEST = ZOOM_LEVELS[0];
const LARGEST = ZOOM_LEVELS[ZOOM_LEVELS.length - 1];

function start(mac = false) {
  const setZoom = vi.fn().mockResolvedValue(undefined);
  const zoom = startZoom(setZoom, mac);
  onTestFinished(zoom.stop);
  return { setZoom, zoom };
}

const press = (
  key: string,
  modifiers: KeyboardEventInit = { ctrlKey: true },
) => {
  const event = new KeyboardEvent("keydown", {
    key,
    cancelable: true,
    bubbles: true,
    ...modifiers,
  });
  window.dispatchEvent(event);
  return event;
};

// Changes are applied one after another, each once the one before settles.
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

const wheel = (deltaY: number, ctrlKey = true, deltaMode = 0) => {
  const event = new WheelEvent("wheel", {
    deltaY,
    deltaMode,
    ctrlKey,
    cancelable: true,
    bubbles: true,
  });
  window.dispatchEvent(event);
  return event;
};

describe("zoom", () => {
  beforeEach(() => window.localStorage.clear());
  // Other test files share this storage.
  afterEach(() => window.localStorage.removeItem("mycarlos.zoom.v1"));

  it("takes the size there is that is nearest, and the ordinary one outside them", () => {
    expect(normalizeZoom(1)).toBe(1);
    expect(normalizeZoom("1.25")).toBe(1.25);
    expect(normalizeZoom(1.4)).toBe(1.5);
    expect(normalizeZoom(SMALLEST)).toBe(SMALLEST);
    expect(normalizeZoom(LARGEST)).toBe(LARGEST);
    // A kept value outside the sizes is damaged, not a wish for an end.
    expect(normalizeZoom(0.1)).toBe(1);
    expect(normalizeZoom(99)).toBe(1);
    for (const not of ["", "big", NaN, Infinity, -2, 0, null, undefined, {}])
      expect(normalizeZoom(not), String(not)).toBe(1);
  });

  it("never goes below a size that can be read, and has the usual ones", () => {
    expect(SMALLEST).toBe(0.8);
    expect(LARGEST).toBe(4);
    for (const usual of [1, 1.1, 1.25, 1.5, 2])
      expect(ZOOM_LEVELS).toContain(usual);
    expect(zoomPercent(1.25)).toBe("125%");
  });

  it("steps through the sizes and stops at each end", () => {
    let level = 1;
    const seen = [level];
    for (let step = 0; step < 20; step += 1) {
      level = zoomAfter(level, "in");
      seen.push(level);
    }
    expect(seen.slice(0, 5)).toEqual([1, 1.1, 1.25, 1.5, 1.75]);
    expect(level).toBe(LARGEST);
    for (let step = 0; step < 20; step += 1) level = zoomAfter(level, "out");
    expect(level).toBe(SMALLEST);
    expect(zoomAfter(2.5, "reset")).toBe(1);
  });

  it("takes Ctrl, or Cmd on a Mac, with plus, minus and 0", () => {
    const key = (key: string, modifiers: object, mac = false, code = "") =>
      zoomRequestOfKey(
        {
          key,
          code,
          ctrlKey: false,
          metaKey: false,
          altKey: false,
          ...modifiers,
        },
        mac,
      );
    expect(key("+", { ctrlKey: true })).toBe("in");
    expect(key("=", { ctrlKey: true })).toBe("in");
    expect(key("-", { ctrlKey: true })).toBe("out");
    expect(key("0", { ctrlKey: true })).toBe("reset");
    expect(key("+", { metaKey: true }, true)).toBe("in");
    // The 0 key by its place: some layouts give it another sign.
    expect(key("à", { ctrlKey: true }, false, "Digit0")).toBe("reset");
    expect(key("=", { ctrlKey: true }, false, "Digit0")).toBe("reset");
    expect(key("0", { ctrlKey: true }, false, "Numpad0")).toBe("reset");
    // The keypad's 0 with Num Lock off is Insert: Ctrl with it copies.
    expect(key("Insert", { ctrlKey: true }, false, "Numpad0")).toBeNull();
    // Not the other platform's key, not with Alt, not alone, not other keys.
    expect(key("+", { metaKey: true })).toBeNull();
    expect(key("+", { ctrlKey: true }, true)).toBeNull();
    expect(key("+", { ctrlKey: true, altKey: true })).toBeNull();
    expect(key("+", {})).toBeNull();
    expect(key("p", { ctrlKey: true })).toBeNull();
  });

  it("takes a platform that throws at once as a refusal, and goes on", async () => {
    const setZoom = vi
      .fn<(level: number) => Promise<void>>()
      .mockImplementationOnce(() => {
        throw new Error("FAKE synchronous failure");
      })
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    zoom.request("in");
    await vi.waitFor(() => expect(zoom.level()).toBe(1));
    zoom.request("in");
    await vi.waitFor(() => expect(setZoom).toHaveBeenCalledTimes(2));
    expect(setZoom).toHaveBeenLastCalledWith(1.1);
    await vi.waitFor(() =>
      expect(window.localStorage.getItem("mycarlos.zoom.v1")).toBe("1.1"),
    );
  });

  it("changes nothing at the start when no size was kept", async () => {
    const { setZoom, zoom } = start();
    await zoom.ready;
    expect(setZoom).not.toHaveBeenCalled();
    expect(readZoom()).toBe(1);
    expect(zoom.level()).toBe(1);
  });

  it("keeps the size for the next start, and goes on from it", async () => {
    const { setZoom } = start();
    expect(press("+").defaultPrevented).toBe(true);
    press("+");
    await settled();
    expect(setZoom.mock.calls).toEqual([[1.1], [1.25]]);
    expect(window.localStorage.getItem(KEY)).toBe("1.25");

    // The app is closed and opened again.
    const next = start();
    await next.zoom.ready;
    expect(next.setZoom.mock.calls).toEqual([[1.25]]);
    expect(next.zoom.level()).toBe(1.25);
    next.zoom.request("in");
    await settled();
    expect(next.setZoom).toHaveBeenLastCalledWith(1.5);
  });

  it("is ready only once the size kept is applied", async () => {
    window.localStorage.setItem(KEY, "2");
    let applied!: () => void;
    const setZoom = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          applied = resolve;
        }),
    );
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    let ready = false;
    void zoom.ready.then(() => {
      ready = true;
    });
    await Promise.resolve();
    expect(ready).toBe(false);
    applied();
    await zoom.ready;
    expect(ready).toBe(true);
  });

  it("tells whoever shows the size of every change", () => {
    const { zoom } = start();
    const listener = vi.fn();
    const end = zoom.subscribe(listener);
    press("+");
    zoom.request("in");
    zoom.request("reset");
    // At the ordinary size already: nothing changes.
    zoom.request("reset");
    expect(listener).toHaveBeenCalledTimes(3);
    end();
    press("+");
    expect(listener).toHaveBeenCalledTimes(3);
  });

  it("leaves other keys alone", () => {
    const { setZoom } = start();
    expect(press("p").defaultPrevented).toBe(false);
    expect(press("+", {}).defaultPrevented).toBe(false);
    expect(setZoom).not.toHaveBeenCalled();
  });

  it("takes one notch of the wheel for one step, and scrolls without Ctrl", async () => {
    const { setZoom } = start();
    expect(wheel(-100).defaultPrevented).toBe(true);
    expect(wheel(100).defaultPrevented).toBe(true);
    expect(wheel(100, false).defaultPrevented).toBe(false);
    await settled();
    expect(setZoom.mock.calls).toEqual([[1.1], [1]]);
  });

  it("does not race to the largest size on a touchpad", async () => {
    const { setZoom } = start();
    // A pinch or a two-finger scroll: many small turns.
    for (let turn = 0; turn < 30; turn += 1) wheel(-4);
    await settled();
    expect(setZoom.mock.calls).toEqual([[1.1]]);
    // A turn the other way starts again, and does not undo at once.
    wheel(60);
    wheel(-60);
    wheel(60);
    await settled();
    expect(setZoom.mock.calls).toEqual([[1.1]]);
  });

  it("takes one notch for one step at every size, as the page counts it or rounded", async () => {
    for (const [index, at] of ZOOM_LEVELS.entries()) {
      for (const way of ["in", "out"] as const) {
        const next = ZOOM_LEVELS[index + (way === "in" ? 1 : -1)];
        if (next === undefined) continue;
        for (const round of [false, true]) {
          window.localStorage.setItem(KEY, String(at));
          const setZoom = vi.fn().mockResolvedValue(undefined);
          const zoom = startZoom(setZoom, false);
          try {
            await zoom.ready;
            // The page reports a notch in its own pixels: fewer of them the
            // larger it is. Chromium keeps them as 32-bit floats; some
            // browsers round them.
            const notch = (way === "in" ? -100 : 100) / at;
            wheel(round ? Math.round(notch) : Math.fround(notch));
            await settled();
            expect(zoom.level(), `${at} ${way} rounded=${round}`).toBe(next);
          } finally {
            zoom.stop();
          }
        }
      }
    }
  });

  it("counts a wheel reported in lines or in pages the same way", async () => {
    const { zoom } = start();
    // Three lines are one notch of an ordinary mouse.
    wheel(-3, true, 1);
    await settled();
    expect(zoom.level()).toBe(1.1);
    // A page is one step.
    wheel(-1, true, 2);
    await settled();
    expect(zoom.level()).toBe(1.25);
    // Two lines are not yet a notch.
    wheel(-2, true, 1);
    await settled();
    expect(zoom.level()).toBe(1.25);
  });

  it("starts adding the wheel up again after a pause", async () => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const { setZoom } = start();
    wheel(-60);
    vi.advanceTimersByTime(1500);
    wheel(-60);
    await vi.advanceTimersByTimeAsync(0);
    expect(setZoom).not.toHaveBeenCalled();
    // Without the pause the two add up to a step.
    wheel(-60);
    await vi.advanceTimersByTimeAsync(0);
    expect(setZoom).toHaveBeenCalledOnce();
  });

  it("shows the ordinary size when the platform refuses the one kept", async () => {
    window.localStorage.setItem(KEY, "2");
    const setZoom = vi
      .fn()
      .mockRejectedValueOnce(new Error("FAKE not allowed"))
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    await zoom.ready;
    expect(zoom.level()).toBe(1);
    // The size kept is not overwritten: the next start tries it again.
    expect(readZoom()).toBe(2);
  });

  it("gives up on a size the platform never applies, and goes on", async () => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const setZoom = vi
      .fn()
      .mockReturnValueOnce(new Promise<void>(() => {}))
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    press("+");
    expect(zoom.level()).toBe(1.1);
    await vi.advanceTimersByTimeAsync(3000);
    expect(zoom.level()).toBe(1);
    press("+");
    await vi.advanceTimersByTimeAsync(0);
    expect(setZoom.mock.calls).toEqual([[1.1], [1.1]]);
    expect(zoom.level()).toBe(1.1);
    expect(readZoom()).toBe(1.1);
  });

  it("shows a size the platform applies after it was given up on", async () => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    let late!: () => void;
    const setZoom = vi
      .fn()
      .mockReturnValueOnce(
        new Promise<void>((resolve) => {
          late = resolve;
        }),
      )
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    press("+");
    await vi.advanceTimersByTimeAsync(3000);
    expect(zoom.level()).toBe(1);
    late();
    await vi.advanceTimersByTimeAsync(0);
    expect(zoom.level()).toBe(1.1);
    expect(readZoom()).toBe(1.1);
    // Ctrl+0 then has something to undo.
    press("0");
    await vi.advanceTimersByTimeAsync(0);
    expect(setZoom).toHaveBeenLastCalledWith(1);
  });

  it("opens at the ordinary size when the kept one cannot be read", () => {
    const get = vi
      .spyOn(Storage.prototype, "getItem")
      .mockImplementation(() => {
        throw new Error("FAKE storage is unavailable");
      });
    onTestFinished(() => get.mockRestore());
    expect(readZoom()).toBe(1);
    const { setZoom, zoom } = start();
    expect(zoom.level()).toBe(1);
    expect(setZoom).not.toHaveBeenCalled();
  });

  it("keeps a size asked for while the one kept was being refused", async () => {
    window.localStorage.setItem(KEY, "2");
    let refuse!: (error: Error) => void;
    const setZoom = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<void>((_, reject) => {
            refuse = reject;
          }),
      )
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    press("+");
    expect(zoom.level()).toBe(2.5);
    refuse(new Error("FAKE not allowed"));
    await zoom.ready;
    await vi.waitFor(() => expect(setZoom).toHaveBeenLastCalledWith(2.5));
    expect(zoom.level()).toBe(2.5);
  });

  it("applies changes one after another, in order", async () => {
    const order: number[] = [];
    let release!: () => void;
    const setZoom = vi.fn((level: number) => {
      order.push(level);
      return level === 1.1
        ? new Promise<void>((resolve) => {
            release = resolve;
          })
        : Promise.resolve();
    });
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    zoom.request("in");
    zoom.request("in");
    await vi.waitFor(() => expect(order).toEqual([1.1]));
    // The second waits for the first.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(order).toEqual([1.1]);
    release();
    await vi.waitFor(() => expect(order).toEqual([1.1, 1.25]));
  });

  it("leaves Ctrl with the wheel to the system on a Mac", () => {
    const { setZoom } = start(true);
    expect(wheel(-100).defaultPrevented).toBe(false);
    expect(setZoom).not.toHaveBeenCalled();
  });

  it("stops at its limits", async () => {
    window.localStorage.setItem(KEY, String(LARGEST));
    const { setZoom, zoom } = start();
    await zoom.ready;
    press("+");
    expect(setZoom.mock.calls).toEqual([[LARGEST]]);
  });

  it("ignores a kept size that is not one", () => {
    for (const kept of ["enormous", "99", "0.1"]) {
      window.localStorage.setItem(KEY, kept);
      const { setZoom, zoom } = start();
      expect(setZoom, kept).not.toHaveBeenCalled();
      expect(zoom.level(), kept).toBe(1);
      zoom.stop();
    }
  });

  it("carries on when the platform refuses, or nothing can be stored", async () => {
    window.localStorage.setItem(KEY, "1.5");
    const set = vi
      .spyOn(Storage.prototype, "setItem")
      .mockImplementation(() => {
        throw new Error("FAKE storage is unavailable");
      });
    onTestFinished(() => set.mockRestore());
    const setZoom = vi.fn().mockRejectedValue(new Error("FAKE not allowed"));
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    await zoom.ready;
    // Refused: the ordinary size is shown, and the keys go on from it.
    press("+");
    press("+");
    await vi.waitFor(() =>
      expect(setZoom.mock.calls).toEqual([[1.5], [1.1], [1.25]]),
    );
  });

  it("restores the confirmed size after a refused reset and lets it be retried", async () => {
    window.localStorage.setItem(KEY, "4");
    const setZoom = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("FAKE reset refused"))
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    await zoom.ready;
    zoom.request("reset");
    await settled();
    expect(zoom.level()).toBe(4);
    expect(readZoom()).toBe(4);
    zoom.request("reset");
    await settled();
    expect(setZoom.mock.calls).toEqual([[4], [1], [1]]);
    expect(zoom.level()).toBe(1);
    expect(readZoom()).toBe(1);
  });

  it("does not replace a newer queued size when an earlier request fails", async () => {
    let refuse!: (error: Error) => void;
    const setZoom = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<void>((_, reject) => {
            refuse = reject;
          }),
      )
      .mockResolvedValue(undefined);
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    zoom.request("in");
    zoom.request("in");
    await settled();
    refuse(new Error("FAKE first request refused"));
    await settled();
    expect(setZoom.mock.calls).toEqual([[1.1], [1.25]]);
    expect(zoom.level()).toBe(1.25);
    expect(readZoom()).toBe(1.25);
  });

  it("falls back to the last successful queued size if later requests fail", async () => {
    const setZoom = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValue(new Error("FAKE request refused"));
    const zoom = startZoom(setZoom, false);
    onTestFinished(zoom.stop);
    zoom.request("in");
    zoom.request("in");
    zoom.request("in");
    await settled();
    expect(zoom.level()).toBe(1.1);
    expect(readZoom()).toBe(1.1);
  });

  it("handles nothing once it is stopped", () => {
    const setZoom = vi.fn().mockResolvedValue(undefined);
    startZoom(setZoom, false).stop();
    expect(press("+").defaultPrevented).toBe(false);
    expect(wheel(-100).defaultPrevented).toBe(false);
    expect(setZoom).not.toHaveBeenCalled();
  });
});

describe("how far one wheel event turns", () => {
  const PIXEL = 0;
  const LINE = 1;
  const PAGE = 2;

  it("counts pixels in the screen's, so a notch is the same at every size", () => {
    expect(wheelTurn({ deltaY: 100, deltaMode: PIXEL }, 1)).toBe(100);
    expect(wheelTurn({ deltaY: 100, deltaMode: PIXEL }, 1.5)).toBe(150);
    expect(wheelTurn({ deltaY: -40, deltaMode: PIXEL }, 0.5)).toBe(-20);
    expect(wheelTurn({ deltaY: 0, deltaMode: PIXEL }, 2)).toBe(0);
  });

  it("counts three lines as one step, whatever the size", () => {
    expect(wheelTurn({ deltaY: 3, deltaMode: LINE }, 1)).toBe(100);
    expect(wheelTurn({ deltaY: 3, deltaMode: LINE }, 2)).toBe(100);
    expect(wheelTurn({ deltaY: -6, deltaMode: LINE }, 1)).toBe(-200);
  });

  it("counts a page as one step in its direction, however far it says", () => {
    expect(wheelTurn({ deltaY: 1, deltaMode: PAGE }, 1)).toBe(100);
    expect(wheelTurn({ deltaY: 5, deltaMode: PAGE }, 2)).toBe(100);
    expect(wheelTurn({ deltaY: -2, deltaMode: PAGE }, 1)).toBe(-100);
    expect(wheelTurn({ deltaY: 0, deltaMode: PAGE }, 1)).toBe(0);
  });
});

describe("a size typed as a percent", () => {
  it.each([
    ["100", 1, ""],
    ["125%", 1.25, ""],
    [" 400 % ", 4, ""],
    ["80", 0.8, ""],
    ["130", 1.25, "130% is between zoom levels, so it is 125%."],
    ["112.5", 1.1, "112.5% is between zoom levels, so it is 110%."],
    ["79", 0.8, "The smallest zoom is 80%."],
    ["0", 0.8, "The smallest zoom is 80%."],
    ["401", 4, "The largest zoom is 400%."],
    ["10000", 4, "The largest zoom is 400%."],
  ])("reads %j as %s", (typed, level, note) => {
    expect(humanValue(readTypedZoom(typed))).toEqual(
      humanValue({ level, note }),
    );
  });

  it("caps a run of digits too long for a number at the largest size", () => {
    expect(humanValue(readTypedZoom("9".repeat(400)))).toEqual(
      humanValue({
        level: 4,
        note: "The largest zoom is 400%.",
      }),
    );
  });

  it.each([
    "",
    " ",
    "%",
    "abc",
    "1e3",
    "-120",
    "12,5",
    "0x7d",
    "Infinity",
    "NaN",
    "125 125",
  ])("refuses %j", (typed) => {
    expect(humanValue(readTypedZoom(typed))).toEqual(
      humanValue({
        error: "Type a number from 80 to 400.",
      }),
    );
  });
});

describe("setting a size", () => {
  beforeEach(() => window.localStorage.clear());
  afterEach(() => window.localStorage.removeItem(KEY));

  it("goes to the nearest size there is, within the ends, and keeps it", async () => {
    const { setZoom, zoom } = start();
    zoom.set(1.3);
    expect(zoom.level()).toBe(1.25);
    zoom.set(9);
    expect(zoom.level()).toBe(LARGEST);
    zoom.set(0.1);
    expect(zoom.level()).toBe(SMALLEST);
    await vi.waitFor(() => expect(setZoom).toHaveBeenLastCalledWith(SMALLEST));
    await vi.waitFor(() =>
      expect(window.localStorage.getItem(KEY)).toBe(String(SMALLEST)),
    );
  });

  it("tells listeners once per change, and not for the size it has", () => {
    const { setZoom, zoom } = start();
    const told = vi.fn();
    zoom.subscribe(told);
    zoom.set(1);
    expect(told).not.toHaveBeenCalled();
    expect(setZoom).not.toHaveBeenCalled();
    zoom.set(2);
    expect(told).toHaveBeenCalledTimes(1);
  });

  it("changes nothing for what is not a size", async () => {
    const { setZoom, zoom } = start();
    const told = vi.fn();
    zoom.set(2);
    await vi.waitFor(() => expect(setZoom).toHaveBeenCalledTimes(1));
    zoom.subscribe(told);
    zoom.set(Number.NaN);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(zoom.level()).toBe(2);
    expect(told).not.toHaveBeenCalled();
    expect(setZoom).toHaveBeenCalledTimes(1);
  });

  it("is applied in order with the keys", async () => {
    const { setZoom, zoom } = start();
    zoom.set(2);
    zoom.request("in");
    expect(zoom.level()).toBe(2.5);
    await vi.waitFor(() => expect(setZoom).toHaveBeenCalledTimes(2));
    expect(setZoom.mock.calls.map(([level]) => level)).toEqual([2, 2.5]);
  });
});
