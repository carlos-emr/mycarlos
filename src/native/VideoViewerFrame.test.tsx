import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { VideoViewer } from "./VideoViewer";

// Parts of the video player that its own tests do not reach (VideoViewer.tsx l.169, 296, 450,
// 481 and 530): a press inside the player is not a press on the backdrop; the full-screen button
// follows the frame's real state and, while full, leaves; a scrubber arrow with a modifier is
// left to the system; a length the file gives only later turns the scrubber on. Nothing plays:
// the element's methods are stubbed, and its clock is a getter. FAKE data only.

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
  cleanup();
  vi.restoreAllMocks();
  delete (document as { fullscreenElement?: Element }).fullscreenElement;
  delete (document as { exitFullscreen?: unknown }).exitFullscreen;
  setLocaleOverride(null);
});

function open(duration = 100) {
  const onClose = vi.fn();
  render(
    <VideoViewer
      name="FAKE Video.mp4"
      url={URL}
      onPlaying={vi.fn()}
      onClose={onClose}
    />,
  );
  const video = document.querySelector("video")!;
  let time = 30;
  let length = duration;
  Object.defineProperty(video, "currentTime", {
    configurable: true,
    get: () => time,
    set: (value: number) => {
      time = value;
    },
  });
  Object.defineProperty(video, "duration", {
    configurable: true,
    get: () => length,
  });
  fireEvent.loadedMetadata(video);
  return {
    onClose,
    video,
    time: () => time,
    lengthBecomes: (value: number) => {
      length = value;
      fireEvent.durationChange(video);
    },
  };
}

const fullScreen = () =>
  screen.getByRole("button", { name: "Full screen (f)" });

describe("VideoViewer: the frame", () => {
  it("is closed by a press on the backdrop, and not by a press inside the player", () => {
    const { onClose } = open();
    fireEvent.mouseDown(screen.getByRole("dialog"));
    fireEvent.mouseDown(screen.getByRole("slider", { name: "Position" }));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.mouseDown(document.querySelector(".dialog-backdrop")!);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("shows full screen as on while the frame is, and its button then leaves it", () => {
    open();
    const frame = document.querySelector<HTMLElement>(".video-frame")!;
    const enter = vi.fn().mockResolvedValue(undefined);
    frame.requestFullscreen = enter;
    const exit = vi.fn().mockResolvedValue(undefined);
    document.exitFullscreen = exit;
    let current: Element | null = null;
    Object.defineProperty(document, "fullscreenElement", {
      configurable: true,
      get: () => current,
    });
    expect(fullScreen()).toHaveAttribute("aria-pressed", "false");

    current = frame;
    act(() => {
      document.dispatchEvent(new Event("fullscreenchange"));
    });
    expect(fullScreen()).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(fullScreen());
    expect(exit).toHaveBeenCalledOnce();
    expect(enter).not.toHaveBeenCalled();

    current = null;
    act(() => {
      document.dispatchEvent(new Event("fullscreenchange"));
    });
    expect(fullScreen()).toHaveAttribute("aria-pressed", "false");
  });
});

describe("VideoViewer: the scrubber", () => {
  it("leaves an arrow with Ctrl, Alt or Meta to the system", () => {
    const { time } = open();
    const scrubber = screen.getByRole("slider", { name: "Position" });
    scrubber.focus();
    for (const modifier of ["ctrlKey", "altKey", "metaKey"] as const) {
      expect(
        fireEvent.keyDown(scrubber, { key: "ArrowRight", [modifier]: true }),
        modifier,
      ).toBe(true);
      expect(time(), modifier).toBe(30);
    }
    expect(fireEvent.keyDown(scrubber, { key: "ArrowRight" })).toBe(false);
    expect(time()).toBe(31);
  });

  it("turns on when the file gives its length only later", () => {
    const { lengthBecomes } = open(Infinity);
    const scrubber = screen.getByRole("slider", { name: "Position" });
    expect(scrubber).toBeDisabled();
    lengthBecomes(100);
    expect(scrubber).toBeEnabled();
    const bar = screen.getByRole("group", { name: "Player controls" });
    expect(bar.querySelectorAll(".video-time")[1].textContent).toBe("1:40");
  });
});
