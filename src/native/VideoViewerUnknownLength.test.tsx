import { fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { BIG_SKIP_SECONDS, SKIP_SECONDS, VideoViewer } from "./VideoViewer";

// FAKE address and name. Nothing real plays: the element's clock and length are set by the test.
const URL = "mycarlos-video://localhost/" + "0".repeat(64);

beforeEach(() => {
  setLocaleOverride("en");
  vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(() =>
    Promise.resolve(),
  );
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(
    () => undefined,
  );
  vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(
    () => undefined,
  );
});
afterEach(() => {
  vi.restoreAllMocks();
  setLocaleOverride(null);
});

function open(duration: number, start = 30) {
  const view = render(
    <VideoViewer
      name="FAKE Video.mp4"
      url={URL}
      onPlaying={vi.fn()}
      onClose={vi.fn()}
    />,
  );
  const video = view.container.ownerDocument.querySelector("video")!;
  let time = start;
  Object.defineProperty(video, "currentTime", {
    configurable: true,
    get: () => time,
    set: (value: number) => {
      time = value;
    },
  });
  Object.defineProperty(video, "duration", {
    configurable: true,
    get: () => duration,
  });
  return {
    time: () => time,
    key: (name: string) => fireEvent.keyDown(video, { key: name }),
  };
}

// A video whose length the browser does not know yet reports NaN (before its metadata has
// loaded) or Infinity (a stream): a key must still do something sensible, never write NaN.
describe("the video player before it knows how long the video is", () => {
  it.each([
    ["not loaded yet", Number.NaN],
    ["a stream with no end", Number.POSITIVE_INFINITY],
  ])("skips forward without a limit when the length is %s", (_why, length) => {
    const { key, time } = open(length);
    key("ArrowRight");
    expect(time()).toBe(30 + SKIP_SECONDS);
    key("l");
    expect(time()).toBe(30 + SKIP_SECONDS + BIG_SKIP_SECONDS);
  });

  it.each([
    ["not loaded yet", Number.NaN],
    ["a stream with no end", Number.POSITIVE_INFINITY],
  ])(
    "still never skips back before the start when the length is %s",
    (_why, length) => {
      const { key, time } = open(length, 2);
      key("ArrowLeft");
      expect(time()).toBe(0);
      key("j");
      expect(time()).toBe(0);
    },
  );

  it.each([
    ["not loaded yet", Number.NaN],
    ["a stream with no end", Number.POSITIVE_INFINITY],
  ])(
    "leaves the position alone on End when the length is %s",
    (_why, length) => {
      const { key, time } = open(length);
      key("End");
      expect(time()).toBe(30);
    },
  );

  it("goes to the very end on End once the length is known", () => {
    const { key, time } = open(95.5);
    key("End");
    expect(time()).toBe(95.5);
  });

  it("stops a skip at the end of a known length, by less than the full step if need be", () => {
    const { key, time } = open(100, 100 - SKIP_SECONDS / 2);
    key("ArrowRight");
    expect(time()).toBe(100);
  });
});
