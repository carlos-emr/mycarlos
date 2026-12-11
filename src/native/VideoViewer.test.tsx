import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
  waitFor,
} from "@testing-library/react";
import { StrictMode } from "react";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { Icon } from "../Icon";
import { LOCALES, setLocaleOverride } from "../i18n";
import { humanText, visibleText } from "../test/humanText";
import {
  BIG_SKIP_SECONDS,
  SKIP_SECONDS,
  VideoViewer,
  clock,
} from "./VideoViewer";

const AXE = {
  runOnly: {
    type: "tag" as const,
    values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"],
  },
};
const URL = "mycarlos-video://localhost/" + "0".repeat(64);

let play: ReturnType<typeof vi.spyOn>;
let pause: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  setLocaleOverride("en");
  // Nothing real plays: the element's own methods are watched, not run.
  play = vi
    .spyOn(HTMLMediaElement.prototype, "play")
    .mockImplementation(() => Promise.resolve());
  pause = vi
    .spyOn(HTMLMediaElement.prototype, "pause")
    .mockImplementation(() => undefined);
  vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(
    () => undefined,
  );
});
afterEach(() => vi.restoreAllMocks());

function open(onPlaying = vi.fn(), onClose = vi.fn()) {
  const view = render(
    <VideoViewer
      name="FAKE Video, 20 Nov 2026, 3.05 PM.mp4"
      url={URL}
      onPlaying={onPlaying}
      onClose={onClose}
    />,
  );
  const video = view.container.ownerDocument.querySelector("video")!;
  // The element's clock, which a real file would supply.
  let time = 30;
  Object.defineProperty(video, "currentTime", {
    configurable: true,
    get: () => time,
    set: (value: number) => {
      time = value;
    },
  });
  Object.defineProperty(video, "duration", {
    configurable: true,
    get: () => 100,
  });
  return { ...view, video, onPlaying, onClose, time: () => time };
}

describe("VideoViewer", () => {
  it("never plays by itself and never repeats, with the bar under it as its controls", () => {
    const { video } = open();
    expect(video.autoplay).toBe(false);
    expect(video.loop).toBe(false);
    // The player's own controls are off: the bar under the picture is the player's.
    expect(video.controls).toBe(false);
    expect(video.preload).toBe("metadata");
    expect(video.getAttribute("src")).toBe(URL);
    expect(play).not.toHaveBeenCalled();
    expect(
      screen.getByRole("dialog", {
        name: "FAKE Video, 20 Nov 2026, 3.05 PM.mp4",
      }),
    ).toBeVisible();
    expect(visibleText(video.getAttribute("aria-label") ?? "")).toBe(
      "Video player: FAKE Video, 20 Nov 2026, 3.05 PM.mp4",
    );
  });

  it("is played from the keyboard: space, arrows, J and L, volume, mute, home and end", () => {
    const { video, time } = open();
    const key = (name: string, target: Element = video) =>
      fireEvent.keyDown(target, { key: name });
    key(" ");
    expect(play).toHaveBeenCalledTimes(1);
    Object.defineProperty(video, "paused", {
      configurable: true,
      value: false,
    });
    key(" ");
    expect(pause).toHaveBeenCalledTimes(1);
    key("k");
    expect(pause).toHaveBeenCalledTimes(2);
    key("ArrowRight");
    expect(time()).toBe(30 + SKIP_SECONDS);
    key("ArrowLeft");
    expect(time()).toBe(30);
    key("l");
    expect(time()).toBe(30 + BIG_SKIP_SECONDS);
    key("j");
    expect(time()).toBe(30);
    key("Home");
    expect(time()).toBe(0);
    key("ArrowLeft"); // never before the start
    expect(time()).toBe(0);
    key("End");
    expect(time()).toBe(100);
    key("ArrowRight"); // never past the end
    expect(time()).toBe(100);
    video.volume = 0.5;
    key("ArrowUp");
    expect(video.volume).toBeCloseTo(0.6);
    key("ArrowDown");
    key("ArrowDown");
    expect(video.volume).toBeCloseTo(0.4);
    key("m");
    expect(video.muted).toBe(true);
    key("M");
    expect(video.muted).toBe(false);
  });

  it("keeps the visible volume slider in sync with shortcuts and media volume changes", () => {
    const { video } = open();
    const slider = screen.getByRole("slider", { name: "Volume" });
    expect(slider).toHaveValue("1");
    fireEvent.change(slider, { target: { value: "0.25" } });
    expect(video.volume).toBe(0.25);

    fireEvent.keyDown(video, { key: "ArrowUp" });
    expect(video.volume).toBeCloseTo(0.35);
    expect(slider).toHaveValue("0.35");

    video.volume = 0.6;
    video.muted = true;
    fireEvent(video, new Event("volumechange"));
    expect(slider).toHaveValue("0.6");
    expect(screen.getByRole("button", { name: "Unmute (m)" })).toBeVisible();
  });

  it("uses the user-triggered system speaker chooser without asking for microphone access", async () => {
    const prototype = HTMLMediaElement.prototype as HTMLMediaElement & {
      setSinkId?: (sinkId: string) => Promise<void>;
    };
    const previousSink = Object.getOwnPropertyDescriptor(
      prototype,
      "setSinkId",
    );
    const previousMedia = Object.getOwnPropertyDescriptor(
      navigator,
      "mediaDevices",
    );
    const setSinkId = vi.fn(async (_id: string) => {});
    const getUserMedia = vi.fn();
    const selectAudioOutput = vi.fn(
      async () => ({ deviceId: "FAKE-speaker" }) as MediaDeviceInfo,
    );
    Object.defineProperty(prototype, "setSinkId", {
      configurable: true,
      value: setSinkId,
    });
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: {
        enumerateDevices: vi.fn(async () => []),
        getUserMedia,
        selectAudioOutput,
      },
    });
    try {
      open();
      fireEvent.click(screen.getByRole("button", { name: "Choose speaker" }));
      await waitFor(() =>
        expect(setSinkId).toHaveBeenCalledWith("FAKE-speaker"),
      );
      expect(selectAudioOutput).toHaveBeenCalledTimes(1);
      expect(getUserMedia).not.toHaveBeenCalled();

      selectAudioOutput.mockRejectedValueOnce(
        new DOMException("chooser closed", "NotAllowedError"),
      );
      fireEvent.click(screen.getByRole("button", { name: "Choose speaker" }));
      await waitFor(() => expect(selectAudioOutput).toHaveBeenCalledTimes(2));
      expect(
        screen.queryByRole("status", {
          name: "Could not change the speaker. The current output is unchanged.",
        }),
      ).toBeNull();
    } finally {
      if (previousSink)
        Object.defineProperty(prototype, "setSinkId", previousSink);
      else delete (prototype as { setSinkId?: unknown }).setSinkId;
      if (previousMedia)
        Object.defineProperty(navigator, "mediaDevices", previousMedia);
      else delete (navigator as { mediaDevices?: unknown }).mediaDevices;
    }
  });

  it("offers only already-enumerated outputs when the system picker is unavailable", async () => {
    const prototype = HTMLMediaElement.prototype as HTMLMediaElement & {
      setSinkId?: (sinkId: string) => Promise<void>;
    };
    const previousSink = Object.getOwnPropertyDescriptor(
      prototype,
      "setSinkId",
    );
    const previousMedia = Object.getOwnPropertyDescriptor(
      navigator,
      "mediaDevices",
    );
    const setSinkId = vi
      .fn(async (_id: string) => {})
      .mockRejectedValueOnce(new DOMException("denied", "NotAllowedError"));
    const getUserMedia = vi.fn();
    Object.defineProperty(prototype, "setSinkId", {
      configurable: true,
      value: setSinkId,
    });
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: {
        enumerateDevices: vi.fn(async () => [
          { deviceId: "default", kind: "audiooutput", label: "Default" },
          {
            deviceId: "FAKE-speaker",
            kind: "audiooutput",
            label: "FAKE Speakers",
          },
          {
            deviceId: "FAKE-microphone",
            kind: "audioinput",
            label: "FAKE Mic",
          },
        ]),
        getUserMedia,
      },
    });
    try {
      open();
      const chooser = await screen.findByRole("combobox", {
        name: "Choose speaker",
      });
      expect(
        within(chooser).getByRole("option", { name: "FAKE Speakers" }),
      ).toBeVisible();
      expect(
        within(chooser).queryByRole("option", { name: "FAKE Mic" }),
      ).toBeNull();
      fireEvent.change(chooser, { target: { value: "FAKE-speaker" } });
      await screen.findByRole("status");
      expect(setSinkId).toHaveBeenCalledWith("FAKE-speaker");
      expect(screen.getByRole("status")).toHaveTextContent(
        "Could not change the speaker. The current output is unchanged.",
      );
      expect(getUserMedia).not.toHaveBeenCalled();
    } finally {
      if (previousSink)
        Object.defineProperty(prototype, "setSinkId", previousSink);
      else delete (prototype as { setSinkId?: unknown }).setSinkId;
      if (previousMedia)
        Object.defineProperty(navigator, "mediaDevices", previousMedia);
      else delete (navigator as { mediaDevices?: unknown }).mediaDevices;
    }
  });

  it("leaves a button its own keys and ignores shortcuts that carry a modifier", () => {
    const { video } = open();
    fireEvent.keyDown(screen.getByRole("button", { name: "Close" }), {
      key: " ",
    });
    expect(play).not.toHaveBeenCalled();
    fireEvent.keyDown(video, { key: "ArrowRight", ctrlKey: true });
    fireEvent.keyDown(video, { key: " ", altKey: true });
    expect(play).not.toHaveBeenCalled();
  });

  it("says it is playing only while it actually is, not while paused or buffering", () => {
    const { video, onPlaying } = open();
    fireEvent(video, new Event("waiting"));
    fireEvent(video, new Event("progress"));
    fireEvent(video, new Event("canplay"));
    expect(onPlaying).not.toHaveBeenCalled();
    fireEvent(video, new Event("playing"));
    fireEvent(video, new Event("playing"));
    expect(onPlaying.mock.calls).toEqual([[true]]);
    // Stuck waiting for data is not playing either; it says so again when it
    // goes on. `stalled` can fire while it still plays from its buffer: not
    // the same.
    fireEvent(video, new Event("waiting"));
    fireEvent(video, new Event("playing"));
    fireEvent(video, new Event("stalled"));
    expect(onPlaying.mock.calls.map(([playing]) => playing)).toEqual([
      true,
      false,
      true,
    ]);
    onPlaying.mockClear();
    fireEvent(video, new Event("pause"));
    expect(onPlaying.mock.calls).toEqual([[false]]);
    onPlaying.mockClear();
    fireEvent(video, new Event("playing"));
    fireEvent(video, new Event("ended"));
    expect(onPlaying.mock.calls).toEqual([[true], [false]]);
  });

  it("lets go of the lock and drops its address when it closes while playing (a lock closes it)", () => {
    const { video, onPlaying, unmount } = open();
    fireEvent(video, new Event("playing"));
    unmount();
    expect(onPlaying).toHaveBeenLastCalledWith(false);
    // Nothing is left asking the vault for more.
    expect(video.getAttribute("src")).toBeNull();
    expect(pause).toHaveBeenCalled();
  });

  it("keeps its address and its video when the library draws it again", () => {
    const first = vi.fn();
    const second = vi.fn();
    const view = render(
      <VideoViewer
        name="FAKE.mp4"
        url={URL}
        onPlaying={first}
        onClose={vi.fn()}
      />,
    );
    const video = view.container.ownerDocument.querySelector("video")!;
    // The library draws again with a new function each time.
    view.rerender(
      <VideoViewer
        name="FAKE.mp4"
        url={URL}
        onPlaying={second}
        onClose={vi.fn()}
      />,
    );
    view.rerender(
      <VideoViewer
        name="FAKE.mp4"
        url={URL}
        onPlaying={second}
        onClose={vi.fn()}
      />,
    );
    expect(video.getAttribute("src")).toBe(URL);
    expect(pause).not.toHaveBeenCalled();
    // The newest callback is the one told.
    fireEvent(video, new Event("playing"));
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledWith(true);
    view.unmount();
    expect(video.getAttribute("src")).toBeNull();
    expect(second).toHaveBeenLastCalledWith(false);
  });

  it("is not left blank by React's development double mount", () => {
    const view = render(
      <StrictMode>
        <VideoViewer name="FAKE.mp4" url={URL} onClose={vi.fn()} />
      </StrictMode>,
    );
    const video = view.container.ownerDocument.querySelector("video")!;
    expect(video.getAttribute("src")).toBe(URL);
  });

  it("closes on Escape and on its button", () => {
    const { onClose } = open();
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("says when the video cannot be played", () => {
    const { video, onPlaying } = open();
    fireEvent(video, new Event("playing"));
    fireEvent(video, new Event("error"));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "This video could not be played.",
    );
    expect(onPlaying).toHaveBeenLastCalledWith(false);
  });

  it("takes the focus itself when a press lands where nothing else does, so the player's keys keep working there", () => {
    const { video } = open();
    const dialog = screen.getByRole("dialog");
    // Not a tab stop, but a press on the title or the padding focuses it.
    expect(dialog.getAttribute("tabindex")).toBe("-1");
    dialog.focus();
    expect(document.activeElement).toBe(dialog);
    // The keys reach the player from there (the event's target is the dialog itself).
    fireEvent.keyDown(dialog, { key: "k" });
    expect(play).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(dialog, { key: "m" });
    expect(video.muted).toBe(true);
  });

  it("moves the focus to Close when a failure takes away the control that had it, and leaves it on the picture", () => {
    const { video } = open();
    // On a control of the bar, which the failure removes: the focus would drop to the page behind.
    screen.getByRole("button", { name: "Mute (m)" }).focus();
    fireEvent(video, new Event("error"));
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    cleanup();
    // On the picture itself, which stays: it keeps the focus.
    const second = open();
    second.video.focus();
    fireEvent(second.video, new Event("error"));
    expect(second.video).toHaveFocus();
  });

  it("names every key on a button, and has no accessibility violations", async () => {
    open();
    // The bar (play or pause, mute, full screen) and the slim row (skip, jump, volume).
    const bar = screen.getByRole("group", { name: "Player controls" });
    const slim = screen.getByRole("group", { name: "Skip, jump and volume" });
    const labels = (group: HTMLElement) =>
      within(group)
        .getAllByRole("button")
        .map((button) => visibleText(button.getAttribute("aria-label") ?? ""));
    const keys = (group: HTMLElement) =>
      within(group)
        .getAllByRole("button")
        .map((button) => button.getAttribute("aria-keyshortcuts"));
    // The buttons are icons only: the label is the accessible name and the tooltip, never drawn.
    expect(labels(bar)).toEqual([
      "Play/Pause (k)",
      "Mute (m)",
      "Full screen (f)",
    ]);
    expect(keys(bar)).toEqual(["k Space", "m", "f"]);
    // No button for the arrows' 5 s skip (the keys still do it, below): only the 10 s buttons.
    expect(labels(slim)).toEqual([
      "Back 10 s (j)",
      "Forward 10 s (l)",
      "To the start (Home)",
      "To the end (End)",
      "Volume down (↓)",
      "Volume up (↑)",
    ]);
    expect(keys(slim)).toEqual([
      "j",
      "l",
      "Home",
      "End",
      "ArrowDown",
      "ArrowUp",
    ]);
    for (const button of [
      ...within(bar).getAllByRole("button"),
      ...within(slim).getAllByRole("button"),
    ])
      expect(button.getAttribute("title"), "tooltip").toBe(
        button.getAttribute("aria-label"),
      );
    // The arrows' skip has no button, so a line says it (and the keys themselves work: see the
    // keyboard test). Nothing else claims a key the buttons do not have.
    expect(
      screen.getByText(humanText("The ← and → keys skip 5 s")),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /5 s/ }),
      "no 5 second button",
    ).toBeNull();
    expect(await axe.run(document.body, AXE)).toHaveProperty("violations", []);
  });

  it("puts an icon on every button, drawing only, and the label is the name", () => {
    open();
    const buttons = [
      ...within(
        screen.getByRole("group", { name: "Player controls" }),
      ).getAllByRole("button"),
      ...within(
        screen.getByRole("group", { name: "Skip, jump and volume" }),
      ).getAllByRole("button"),
    ];
    // Three in the bar (play or pause, mute, full screen) and six in the slim row.
    expect(buttons).toHaveLength(9);
    for (const button of buttons) {
      const label = button.getAttribute("aria-label") ?? "";
      const icons = button.querySelectorAll("svg.icon");
      expect(icons, label).toHaveLength(1);
      expect(icons[0].getAttribute("aria-hidden")).toBe("true");
      // Drawn: the icon and the key in brackets. The key is drawing only (the name is the label,
      // which already says it), so a screen reader does not hear it twice.
      const hint = button.querySelectorAll(".video-key");
      expect(hint, label).toHaveLength(1);
      expect(hint[0].getAttribute("aria-hidden")).toBe("true");
      expect(button.textContent ?? "", label).toBe(hint[0].textContent);
      expect(visibleText(label)).not.toBe("");
    }
  });

  it("shows each button's key in brackets, as it is printed on the key", () => {
    open();
    const hint = (name: string) =>
      screen
        .getByRole("button", { name: humanText(name) })
        .querySelector(".video-key")!.textContent;
    expect(hint("Play/Pause (k)")).toBe("(K)");
    expect(hint("Back 10 s (j)")).toBe("(J)");
    expect(hint("Forward 10 s (l)")).toBe("(L)");
    expect(hint("To the start (Home)")).toBe("(Home)");
    expect(hint("To the end (End)")).toBe("(End)");
    expect(hint("Volume down (↓)")).toBe("(↓)");
    expect(hint("Volume up (↑)")).toBe("(↑)");
    expect(hint("Mute (m)")).toBe("(M)");
    expect(hint("Full screen (f)")).toBe("(F)");
    // The line about the arrows (no button of their own) is still there.
    expect(
      screen.getByText(humanText("The ← and → keys skip 5 s")),
    ).toBeInTheDocument();
  });

  it("has a scrubber that says where the video is and moves it, with the two times beside it", () => {
    const { video, time } = open();
    fireEvent.loadedMetadata(video);
    const scrub = screen.getByRole("slider", { name: "Position" });
    expect(scrub).toHaveAttribute("max", "100");
    // (Fluent wraps each value in invisible direction marks, which visibleText removes.)
    const said = () => visibleText(scrub.getAttribute("aria-valuetext") ?? "");
    expect(said()).toBe("0:30 of 1:40");
    // The two times are drawn (the slider's value text says them to a screen reader).
    const bar = screen.getByRole("group", { name: "Player controls" });
    expect(
      Array.from(bar.querySelectorAll(".video-time")).map((t) => t.textContent),
    ).toEqual(["0:30", "1:40"]);
    fireEvent.change(scrub, { target: { value: "75" } });
    expect(time()).toBe(75);
    expect(said()).toBe("1:15 of 1:40");
    // It follows the video as it plays.
    video.currentTime = 42;
    fireEvent.timeUpdate(video);
    expect(scrub).toHaveValue("42");
  });

  it("reaches a fractional or whole-second end and resets for replay, seeking and a new video", () => {
    const { video, rerender, onClose } = open();
    const scrub = screen.getByRole("slider", { name: "Position" });
    for (const duration of [2.375, 100]) {
      Object.defineProperty(video, "duration", {
        configurable: true,
        value: duration,
      });
      video.currentTime = duration - 0.0625;
      fireEvent.loadedMetadata(video);
      expect(scrub).toHaveValue(String(duration - 0.0625));
      fireEvent.ended(video);
      expect(scrub).toHaveAttribute("max", String(duration));
      expect(scrub).toHaveValue(String(duration));

      fireEvent.change(scrub, { target: { value: "1.125" } });
      expect(video.currentTime).toBe(1.125);
      expect(scrub).toHaveValue("1.125");
      fireEvent.ended(video);
      video.currentTime = 0.5625;
      fireEvent.seeking(video);
      expect(scrub).toHaveValue("0.5625");
      fireEvent.ended(video);
      video.currentTime = 0;
      fireEvent.play(video);
      expect(scrub).toHaveValue("0");
    }

    fireEvent.ended(video);
    rerender(
      <VideoViewer
        name="FAKE second video"
        url={URL.slice(0, -1) + "1"}
        onClose={onClose}
      />,
    );
    expect(scrub).toBeDisabled();
    expect(scrub).toHaveValue("0");
  });

  it("shows no length and a scrubber that is off until the length is known", () => {
    const { video } = open();
    Object.defineProperty(video, "duration", {
      configurable: true,
      get: () => Infinity,
    });
    fireEvent.loadedMetadata(video);
    const scrub = screen.getByRole("slider", { name: "Position" });
    expect(scrub).toBeDisabled();
    expect(visibleText(scrub.getAttribute("aria-valuetext") ?? "")).toBe(
      "0:30 of --:--",
    );
    const bar = screen.getByRole("group", { name: "Player controls" });
    expect(bar.querySelectorAll(".video-time")[1].textContent).toBe("--:--");
  });

  it("writes a time as minutes and seconds, with hours only when there are some", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(5.9)).toBe("0:05");
    expect(clock(65)).toBe("1:05");
    expect(clock(3600)).toBe("1:00:00");
    expect(clock(3725)).toBe("1:02:05");
    expect(clock(Number.NaN)).toBe("--:--");
    expect(clock(Infinity)).toBe("--:--");
    expect(clock(-1)).toBe("--:--");
  });

  it("plays or pauses with a press on the picture", () => {
    const { video } = open();
    fireEvent.click(video);
    expect(play).toHaveBeenCalledTimes(1);
  });

  it("goes full screen from its button and from F, and has no button where it cannot", () => {
    const request = vi.fn().mockResolvedValue(undefined);
    const frame = () => document.querySelector<HTMLElement>(".video-frame")!;
    const { unmount } = open();
    frame().requestFullscreen = request;
    fireEvent.click(screen.getByRole("button", { name: "Full screen (f)" }));
    expect(request).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document.querySelector("video")!, { key: "f" });
    expect(request).toHaveBeenCalledTimes(2);
    unmount();
    // Where neither the element API nor WebKit's video call exists, there is no button.
    const enabled = Object.getOwnPropertyDescriptor(
      Document.prototype,
      "fullscreenEnabled",
    );
    Object.defineProperty(document, "fullscreenEnabled", {
      configurable: true,
      get: () => false,
    });
    try {
      open();
      expect(
        screen.queryByRole("button", { name: "Full screen (f)" }),
      ).toBeNull();
    } finally {
      delete (document as { fullscreenEnabled?: boolean }).fullscreenEnabled;
      if (enabled)
        Object.defineProperty(Document.prototype, "fullscreenEnabled", enabled);
    }
  });

  it("shows Pause while playing and Play while not, and Unmute while muted, from the video's own events", () => {
    const { video } = open();
    const drawn = (name: "play" | "pause" | "volume" | "volume-off") =>
      render(<Icon name={name} />).container.innerHTML;
    const iconOf = (label: string) =>
      screen
        .getByRole("button", { name: humanText(label) })
        .querySelector("svg.icon")!.outerHTML;
    expect(iconOf("Play/Pause (k)")).toBe(drawn("play"));
    fireEvent.play(video);
    expect(iconOf("Play/Pause (k)")).toBe(drawn("pause"));
    fireEvent.pause(video);
    expect(iconOf("Play/Pause (k)")).toBe(drawn("play"));
    fireEvent.play(video);
    fireEvent.ended(video);
    expect(iconOf("Play/Pause (k)")).toBe(drawn("play"));
    // The mute button's name is its action and its icon shows the state: a speaker with sound while
    // the sound is on, a struck-through one once it is muted.
    expect(iconOf("Mute (m)")).toBe(drawn("volume"));
    video.muted = true;
    fireEvent(video, new Event("volumechange"));
    expect(iconOf("Unmute (m)")).toBe(drawn("volume-off"));
  });

  it("tells a screen reader whether the video is playing, with one name for Play/Pause", () => {
    const { video } = open();
    const button = () =>
      screen.getByRole("button", { name: humanText("Play/Pause (k)") });
    expect(button().getAttribute("aria-pressed")).toBe("false");
    fireEvent.play(video);
    expect(button().getAttribute("aria-pressed")).toBe("true");
    fireEvent.pause(video);
    expect(button().getAttribute("aria-pressed")).toBe("false");
    // Mute says its action in its name, so it carries no pressed state as well.
    expect(
      screen
        .getByRole("button", { name: humanText("Mute (m)") })
        .hasAttribute("aria-pressed"),
    ).toBe(false);
  });

  it("keeps Space and the player's letters while the scrubber has the focus, and its arrows, Home and End", () => {
    const { video } = open();
    const scrubber = screen.getByRole("slider", { name: "Position" });
    scrubber.focus();
    play.mockClear();
    // Space and K play or pause, from the scrubber too.
    expect(fireEvent.keyDown(scrubber, { key: " " })).toBe(false);
    expect(fireEvent.keyDown(scrubber, { key: "k" })).toBe(false);
    expect(play).toHaveBeenCalledTimes(2);
    // M, J, L and F reach the player.
    video.muted = false;
    fireEvent.keyDown(scrubber, { key: "m" });
    expect(video.muted).toBe(true);
    const before = video.currentTime;
    fireEvent.keyDown(scrubber, { key: "l" });
    expect(video.currentTime).toBe(before + BIG_SKIP_SECONDS);
    fireEvent.loadedMetadata(video);
    const volume = video.volume;
    for (const [key, seconds] of [
      ["ArrowLeft", -1],
      ["ArrowRight", 1],
      ["ArrowUp", 1],
      ["ArrowDown", -1],
    ] as const) {
      const time = video.currentTime;
      expect(fireEvent.keyDown(scrubber, { key })).toBe(false);
      expect(video.currentTime).toBe(time + seconds);
      expect(video.volume).toBe(volume);
    }
    for (const key of ["Home", "End"])
      expect(fireEvent.keyDown(scrubber, { key })).toBe(true);
  });

  it("takes the full-screen button away when the web view cannot do it after all", async () => {
    const { unmount } = open();
    const frame = document.querySelector<HTMLElement>(".video-frame")!;
    // A request the web view refuses (an Android web view without full-screen support).
    frame.requestFullscreen = vi.fn().mockRejectedValue(new Error("refused"));
    fireEvent.click(screen.getByRole("button", { name: "Full screen (f)" }));
    await vi.waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "Full screen (f)" }),
      ).toBeNull(),
    );
    unmount();
    // WebKit's video-only call throws before the metadata is loaded: that is not "cannot". No error
    // escapes, and the button stays, to work a moment later.
    open();
    const video = document.querySelector("video") as HTMLVideoElement & {
      webkitEnterFullscreen?: () => void;
    };
    const second = document.querySelector<HTMLElement>(".video-frame")!;
    (second as { requestFullscreen?: unknown }).requestFullscreen = undefined;
    const enter = vi.fn(() => {
      throw new Error("InvalidStateError");
    });
    video.webkitEnterFullscreen = enter;
    expect(() =>
      fireEvent.click(screen.getByRole("button", { name: "Full screen (f)" })),
    ).not.toThrow();
    expect(enter).toHaveBeenCalledTimes(1);
    expect(
      screen.getByRole("button", { name: "Full screen (f)" }),
    ).toBeVisible();
  });

  it("falls back to the video-only player when the frame's full screen is refused, and keeps the button", async () => {
    // The viewer the test before left open would hide this one from the accessibility tree.
    cleanup();
    open();
    const video = document.querySelector("video") as HTMLVideoElement & {
      webkitEnterFullscreen?: () => void;
    };
    const frame = document.querySelector<HTMLElement>(".video-frame")!;
    frame.requestFullscreen = vi.fn().mockRejectedValue(new Error("refused"));
    const enter = vi.fn();
    video.webkitEnterFullscreen = enter;
    fireEvent.click(screen.getByRole("button", { name: "Full screen (f)" }));
    // The refusal is a rejected promise: a few microtasks, not a wait (the address plays nothing,
    // and its failed load, a task later, would take the controls away).
    for (let turn = 0; turn < 5; turn++) await Promise.resolve();
    expect(enter).toHaveBeenCalledTimes(1);
    expect(
      screen.getByRole("button", { name: "Full screen (f)" }),
    ).toBeVisible();
  });

  it("leaves full screen when the viewer goes away (a lock closes it)", () => {
    const { unmount } = open();
    const video = document.querySelector("video") as HTMLVideoElement & {
      webkitExitFullscreen?: () => void;
    };
    const leave = vi.fn();
    video.webkitExitFullscreen = leave;
    const exit = vi.fn().mockResolvedValue(undefined);
    document.exitFullscreen = exit;
    Object.defineProperty(document, "fullscreenElement", {
      configurable: true,
      get: () => document.querySelector(".video-frame"),
    });
    try {
      unmount();
      expect(exit).toHaveBeenCalledTimes(1);
      expect(leave).toHaveBeenCalledTimes(1);
    } finally {
      delete (document as { fullscreenElement?: Element }).fullscreenElement;
      delete (document as { exitFullscreen?: unknown }).exitFullscreen;
    }
  });

  it("works with the focus on any control of the player, not only on the video", () => {
    const { video, time } = open();
    const playButton = screen.getByRole("button", { name: "Play/Pause (k)" });
    playButton.focus();
    for (const [name, expected] of [
      ["ArrowRight", 30 + SKIP_SECONDS],
      ["ArrowLeft", 30],
      ["l", 30 + BIG_SKIP_SECONDS],
      ["j", 30],
    ] as const) {
      fireEvent.keyDown(playButton, { key: name });
      expect(time()).toBe(expected);
    }
    fireEvent.keyDown(playButton, { key: "k" });
    expect(play).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(screen.getByRole("button", { name: "Close" }), {
      key: "m",
    });
    expect(video.muted).toBe(true);
    // A key handled here is not also handled by the button it came from.
    const clicked = vi.fn();
    playButton.addEventListener("click", clicked);
    fireEvent.keyDown(playButton, { key: "k" });
    expect(clicked).not.toHaveBeenCalled();
  });

  it("leaves Space and Enter on a focused button to that button alone: one press, one action", () => {
    const { video } = open();
    const playButton = screen.getByRole("button", { name: "Play/Pause (k)" });
    for (const key of [" ", "Enter"]) {
      const event = new KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      });
      playButton.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(false);
    }
    expect(play).not.toHaveBeenCalled();
    // The button's own action, once.
    fireEvent.click(playButton);
    expect(play).toHaveBeenCalledTimes(1);
    expect(video.paused).toBe(true);
  });

  it("never acts on a key typed in a text field, or outside the player", () => {
    const { video, time } = open();
    const field = document.createElement("input");
    screen.getByRole("dialog").appendChild(field);
    field.focus();
    for (const key of [" ", "k", "m", "ArrowRight", "j", "Home"]) {
      const event = new KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      });
      field.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(false);
    }
    expect(play).not.toHaveBeenCalled();
    expect(video.muted).toBe(false);
    expect(time()).toBe(30);
    // Single-key shortcuts belong to the focused player and nothing wider (WCAG 2.1.4).
    fireEvent.keyDown(document.body, { key: "k" });
    fireEvent.keyDown(document.body, { key: "m" });
    expect(play).not.toHaveBeenCalled();
    expect(video.muted).toBe(false);
  });

  it("has a button for each key that does what the key does", () => {
    const { video, time } = open();
    const press = (name: string) =>
      fireEvent.click(screen.getByRole("button", { name: humanText(name) }));
    press("Play/Pause (k)");
    expect(play).toHaveBeenCalledTimes(1);
    Object.defineProperty(video, "paused", {
      configurable: true,
      value: false,
    });
    press("Play/Pause (k)");
    expect(pause).toHaveBeenCalledTimes(1);
    press("Forward 10 s (l)");
    expect(time()).toBe(30 + BIG_SKIP_SECONDS);
    press("Back 10 s (j)");
    expect(time()).toBe(30);
    press("To the end (End)");
    expect(time()).toBe(100);
    press("To the start (Home)");
    expect(time()).toBe(0);
    video.volume = 0.5;
    press("Volume up (↑)");
    expect(video.volume).toBeCloseTo(0.6);
    press("Volume down (↓)");
    press("Volume down (↓)");
    expect(video.volume).toBeCloseTo(0.4);
    press("Mute (m)");
    expect(video.muted).toBe(true);
    // The button says what it will do next.
    fireEvent(video, new Event("volumechange"));
    press("Unmute (m)");
    expect(video.muted).toBe(false);
  });

  it("says Unmute or Mute from the video's real state, not from counting its own presses", () => {
    const { video } = open();
    const mute = () =>
      screen.getByRole("button", { name: humanText("Mute (m)") });
    expect(mute()).toBeVisible();
    // Muted by something other than the button (the browser's own control, say).
    video.muted = true;
    fireEvent(video, new Event("volumechange"));
    expect(
      screen.getByRole("button", { name: humanText("Unmute (m)") }),
    ).toBeVisible();
    // A volume change that leaves it muted does not flip the label back.
    fireEvent(video, new Event("volumechange"));
    expect(
      screen.getByRole("button", { name: humanText("Unmute (m)") }),
    ).toBeVisible();
    video.muted = false;
    fireEvent(video, new Event("volumechange"));
    expect(mute()).toBeVisible();
  });

  it("stops the page from also acting on a key the player handled (a phone's dialog scrolls)", () => {
    const { video } = open();
    for (const key of [" ", "k", "ArrowLeft", "m"]) {
      const event = new KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      });
      video.dispatchEvent(event);
      expect(event.defaultPrevented, key).toBe(true);
    }
    // A key it does not handle is left alone.
    const other = new KeyboardEvent("keydown", {
      key: "x",
      bubbles: true,
      cancelable: true,
    });
    video.dispatchEvent(other);
    expect(other.defaultPrevented).toBe(false);
  });

  it("keeps the focus in the player after Play, even where the click took it away", () => {
    const { video } = open();
    const playButton = screen.getByRole("button", { name: "Play/Pause (k)" });
    // The focus is on the play button: it stays there.
    playButton.focus();
    fireEvent.play(video);
    expect(playButton).toHaveFocus();
    // The focus went to the page behind it: it comes back into the player.
    (document.activeElement as HTMLElement).blur();
    expect(document.body).toHaveFocus();
    fireEvent.play(video);
    expect(video).toHaveFocus();
  });

  // A computer's window: the pop-up is wider, the picture takes its own shape, and the picture, both
  // control rows, the hint and Close all fit in the window with no scrolling, at a laptop's height.
  for (const [label, videoWidth, videoHeight] of [
    ["a 16:9 video", 1280, 720],
    ["a tall phone video", 720, 1280],
    ["a file that says no shape", 0, 0],
  ] as const) {
    it(`fits ${label} in a 1280 by 720 window, whole, with its controls and Close`, async () => {
      await page.viewport(1280, 720);
      try {
        const { video } = open();
        Object.defineProperty(video, "videoWidth", {
          configurable: true,
          get: () => videoWidth,
        });
        Object.defineProperty(video, "videoHeight", {
          configurable: true,
          get: () => videoHeight,
        });
        fireEvent.loadedMetadata(video);
        const frame = document.querySelector<HTMLElement>(".video-frame")!;
        const dialog = document.querySelector<HTMLElement>(".video-viewer")!;
        const shape = videoWidth > 0 ? videoWidth / videoHeight : 16 / 9;
        if (videoWidth > 0)
          expect(
            Number(frame.style.getPropertyValue("--video-ratio")),
          ).toBeCloseTo(shape, 3);
        else expect(frame.style.getPropertyValue("--video-ratio")).toBe("");
        // Wide, but not wider than the window.
        const box = dialog.getBoundingClientRect();
        expect(box.width).toBeGreaterThan(960);
        expect(box.width).toBeLessThanOrEqual(1200 + 1);
        // The picture has its own shape, within a percent: as drawn, which is the whole element for a
        // landscape or square one, and (letterboxed in a frame no narrower than the bar needs) the
        // part of it the shape takes for a tall one.
        const picture = video.getBoundingClientRect();
        expect(
          Math.min(picture.width, picture.height * shape) / picture.height,
        ).toBeCloseTo(shape, 1);
        // Never narrower than the player bar needs (a tall picture leaves bars at its sides).
        expect(picture.width).toBeGreaterThanOrEqual(24 * 16 - 40 - 1);
        // Everything is in the window and the dialog does not scroll.
        for (const selector of [
          ".video-player",
          ".video-bar",
          ".video-slim",
          ".video-key-hint",
          ".dialog-actions .button",
        ]) {
          const part = document.querySelector<HTMLElement>(selector);
          if (!part || getComputedStyle(part).display === "none") continue;
          const rect = part.getBoundingClientRect();
          expect(rect.top, selector).toBeGreaterThanOrEqual(0);
          expect(rect.bottom, selector).toBeLessThanOrEqual(720);
        }
        expect(dialog.scrollHeight).toBeLessThanOrEqual(
          dialog.clientHeight + 1,
        );
        // The bar under the picture is as wide as the picture element (the controls sit with it), and
        // neither control row runs out of its box sideways, whatever the picture's shape.
        const bar = document.querySelector<HTMLElement>(".video-bar")!;
        expect(
          Math.abs(bar.getBoundingClientRect().width - picture.width),
        ).toBeLessThanOrEqual(2);
        for (const row of [
          bar,
          document.querySelector<HTMLElement>(".video-slim")!,
        ])
          expect(row.scrollWidth, row.className).toBeLessThanOrEqual(
            row.clientWidth + 1,
          );
      } finally {
        await page.viewport(1100, 760);
      }
    });
  }

  // The same, in every language (the labels, the hint line and Close change), for a landscape and a
  // tall picture.
  for (const locale of LOCALES) {
    for (const [videoWidth, videoHeight] of [
      [1280, 720],
      [720, 1280],
    ] as const) {
      it(`fits a ${videoWidth} by ${videoHeight} picture in a 1280 by 720 window in ${locale}`, async () => {
        await page.viewport(1280, 720);
        try {
          setLocaleOverride(locale);
          const { video } = open();
          Object.defineProperty(video, "videoWidth", {
            configurable: true,
            get: () => videoWidth,
          });
          Object.defineProperty(video, "videoHeight", {
            configurable: true,
            get: () => videoHeight,
          });
          fireEvent.loadedMetadata(video);
          const dialog = document.querySelector<HTMLElement>(".video-viewer")!;
          expect(dialog.scrollHeight).toBeLessThanOrEqual(
            dialog.clientHeight + 1,
          );
          expect(dialog.getBoundingClientRect().bottom).toBeLessThanOrEqual(
            720,
          );
          for (const selector of [".video-bar", ".video-slim"]) {
            const row = document.querySelector<HTMLElement>(selector)!;
            expect(row.scrollWidth, selector).toBeLessThanOrEqual(
              row.clientWidth + 1,
            );
          }
        } finally {
          setLocaleOverride("en");
          await page.viewport(1100, 760);
        }
      });
    }
  }

  it("never asks for a negative picture height in a very short window (the dialog scrolls instead)", async () => {
    await page.viewport(1280, 300);
    try {
      const { video } = open();
      fireEvent.loadedMetadata(video);
      expect(video.getBoundingClientRect().height).toBeGreaterThanOrEqual(
        8 * 16 - 1,
      );
    } finally {
      await page.viewport(1100, 760);
    }
  });

  it("leaves a phone's width as it was: the dialog is no wider than the screen", async () => {
    await page.viewport(390, 760);
    try {
      const { video } = open();
      fireEvent.loadedMetadata(video);
      const box = document
        .querySelector<HTMLElement>(".video-viewer")!
        .getBoundingClientRect();
      expect(box.width).toBeLessThanOrEqual(390);
      expect(box.left).toBeGreaterThanOrEqual(0);
    } finally {
      await page.viewport(1100, 760);
    }
  });

  it("is in the patient's language", () => {
    setLocaleOverride("es");
    open();
    expect(screen.getByRole("button", { name: "Cerrar" })).toBeVisible();
    expect(screen.getByText("Video")).toBeVisible();
    // The buttons say their keys in the patient's language too.
    expect(screen.getByRole("button", { name: "Silenciar (m)" })).toBeVisible();
    expect(
      screen.getByRole("button", { name: humanText("Retroceder 10 s (j)") }),
    ).toBeVisible();
    // The arrows' skip is said in the patient's language too (it has no button).
    expect(
      screen.getByText(humanText("Las teclas ← y → saltan 5 s")),
    ).toBeVisible();
  });

  // The bar and the slim row, in every language, on the narrowest phone (WCAG 1.4.10), a usual
  // phone and a desktop: each is ONE row (no wrapping into blocks), nothing is past the edge, every
  // button is a 44 px target, and the scrubber keeps room to be used.
  for (const locale of LOCALES) {
    for (const [width, height] of [
      [320, 640],
      [390, 760],
      [1100, 760],
    ] as const) {
      it(`keeps the bar to one row (the slim row too, but under 360 px with a mouse), at ${width} px in ${locale}`, async () => {
        await page.viewport(width, height);
        try {
          setLocaleOverride(locale);
          open();
          const rows = [
            document.querySelector<HTMLElement>(".video-bar")!,
            document.querySelector<HTMLElement>(".video-slim")!,
          ];
          for (const row of rows) {
            // A child that is not drawn (the length, below 360 px) has no box and is not in the row.
            const kids = (Array.from(row.children) as HTMLElement[]).filter(
              (kid) => kid.getBoundingClientRect().width > 0,
            );
            const tops = kids.map((kid) => kid.getBoundingClientRect().top);
            const bottoms = kids.map(
              (kid) => kid.getBoundingClientRect().bottom,
            );
            // One row: every child starts within a few px of the first (the scrubber and the times
            // are centred, so their tops differ from a button's, but their middles do not).
            const middles = kids.map((kid) => {
              const box = kid.getBoundingClientRect();
              return (box.top + box.bottom) / 2;
            });
            // The bar is always one row. The slim row is one row too, except in a window under 360
            // px with a mouse (this browser): its six buttons carry their key hints, which do not fit
            // 264 px in one line, so it wraps to two rows there (a touch phone that narrow has no
            // hints and keeps one row: tests/video-controls.spec.ts).
            const twoRows = row.className === "video-slim" && width <= 360;
            expect(
              Math.max(...middles) - Math.min(...middles),
              row.className,
            ).toBeLessThanOrEqual(twoRows ? 70 : 2);
            expect(
              Math.max(...bottoms) - Math.min(...tops),
            ).toBeLessThanOrEqual(twoRows ? 120 : 60);
            expect(row.scrollWidth, row.className).toBeLessThanOrEqual(
              row.clientWidth + 1,
            );
            for (const kid of kids) {
              const box = kid.getBoundingClientRect();
              expect(box.left, row.className).toBeGreaterThanOrEqual(-1);
              expect(box.right, row.className).toBeLessThanOrEqual(width + 1);
            }
          }
          for (const button of document.querySelectorAll<HTMLElement>(
            ".video-icon",
          )) {
            const box = button.getBoundingClientRect();
            const name = button.getAttribute("aria-label") ?? "";
            // 44 x 44 at least with a mouse, at any width (the buttons narrow to 40 px only on a
            // touch phone under 360 px, which this browser is not).
            expect(box.height, name).toBeGreaterThanOrEqual(43.5);
            expect(box.width, name).toBeGreaterThanOrEqual(43.5);
          }
          // The keys in brackets are drawn at every width with a mouse; each fits inside its button.
          for (const label of document.querySelectorAll<HTMLElement>(
            ".video-key",
          )) {
            expect(getComputedStyle(label).display).not.toBe("none");
            const holder = label.parentElement!;
            expect(label.scrollWidth).toBeLessThanOrEqual(
              holder.clientWidth + 1,
            );
          }
          // The scrubber is never squeezed to nothing: at least 60 px of track on the narrowest.
          expect(
            document
              .querySelector<HTMLElement>(".video-scrub")!
              .getBoundingClientRect().width,
          ).toBeGreaterThanOrEqual(60);
          const hint = document.querySelector<HTMLElement>(".video-key-hint")!;
          expect(hint.getBoundingClientRect().right).toBeLessThanOrEqual(
            width + 1,
          );
          expect(hint.scrollWidth).toBeLessThanOrEqual(hint.clientWidth + 1);
        } finally {
          await page.viewport(1100, 760);
        }
      });
    }
  }
});
