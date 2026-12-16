import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText, visibleText } from "../test/humanText";
import { VideoSpeakerControl } from "./VideoSpeakerControl";

// The speaker choice of the video player, by itself. VideoViewer.test.tsx covers the system
// chooser and choosing a listed output; these are the rest: when it shows at all, Escape, outputs
// with no name or no longer listed, a device plugged in, a second choice while one is under way,
// and a chooser that fails for a reason other than being closed.

type Device = { deviceId: string; kind: string; label: string };

let previousMedia: PropertyDescriptor | undefined;

beforeEach(() => {
  setLocaleOverride("en");
  previousMedia = Object.getOwnPropertyDescriptor(navigator, "mediaDevices");
});

afterEach(() => {
  cleanup();
  if (previousMedia)
    Object.defineProperty(navigator, "mediaDevices", previousMedia);
  else delete (navigator as { mediaDevices?: unknown }).mediaDevices;
});

/** A video element that can change its output (or not), already on `sinkId`. */
function videoWith(
  setSinkId?: (id: string) => Promise<void>,
  sinkId = "",
): HTMLVideoElement {
  const video = document.createElement("video");
  // Chromium's own element has setSinkId: shadow it, with nothing where the video cannot.
  Object.defineProperty(video, "setSinkId", { value: setSinkId });
  Object.defineProperty(video, "sinkId", { value: sinkId });
  return video;
}

/** The page's media devices: these outputs, and the system chooser if given. */
function devicesWith(
  list: Device[],
  selectAudioOutput?: () => Promise<MediaDeviceInfo>,
) {
  const target = new EventTarget();
  const devices = {
    list,
    enumerateDevices: vi.fn(async () => devices.list),
    getUserMedia: vi.fn(),
    addEventListener: vi.fn(target.addEventListener.bind(target)),
    removeEventListener: vi.fn(target.removeEventListener.bind(target)),
    changed: () => target.dispatchEvent(new Event("devicechange")),
    ...(selectAudioOutput ? { selectAudioOutput } : {}),
  };
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: devices,
  });
  return devices;
}

const speaker = (deviceId: string, label: string): Device => ({
  deviceId,
  kind: "audiooutput",
  label,
});

function show(video: HTMLVideoElement) {
  return render(<VideoSpeakerControl videoRef={{ current: video }} />);
}

const trigger = () => screen.findByRole("button", { name: /^Speaker / });

describe("VideoSpeakerControl", () => {
  it("shows nothing where the video cannot change its output", async () => {
    devicesWith([speaker("FAKE-speaker", "FAKE Speakers")]);
    const { container } = show(videoWith());
    await act(async () => {});
    expect(container).toBeEmptyDOMElement();
  });

  it("shows nothing where there is no chooser, no other output and none chosen", async () => {
    const devices = devicesWith([
      speaker("default", "Default"),
      speaker("communications", "Communications"),
      { deviceId: "FAKE-mic", kind: "audioinput", label: "FAKE Mic" },
    ]);
    const { container } = show(videoWith(vi.fn(async () => {})));
    await waitFor(() => expect(devices.enumerateDevices).toHaveBeenCalled());
    await act(async () => {});
    expect(container).toBeEmptyDOMElement();
    expect(devices.getUserMedia).not.toHaveBeenCalled();
  });

  it("closes on Escape, gives the focus back to its button and keeps the key from the player", async () => {
    devicesWith([speaker("FAKE-speaker", "FAKE Speakers")]);
    const player = vi.fn();
    render(
      <div onKeyDown={player}>
        <VideoSpeakerControl
          videoRef={{ current: videoWith(vi.fn(async () => {})) }}
        />
      </div>,
    );
    const button = await trigger();
    fireEvent.click(button);
    expect(button).toHaveAttribute("aria-expanded", "true");
    const choice = screen.getByRole("radio", { name: "FAKE Speakers" });
    choice.focus();
    fireEvent.keyDown(choice, { key: "Escape" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("radio", { name: "FAKE Speakers" })).toBeNull();
    expect(button).toHaveFocus();
    expect(player).not.toHaveBeenCalled();
    // Closed, Escape is the player's again.
    fireEvent.keyDown(button, { key: "Escape" });
    expect(player).toHaveBeenCalledTimes(1);
  });

  it("names an output the system gives no name by its place, and keeps one in use that is no longer listed", async () => {
    devicesWith([speaker("FAKE-a", ""), speaker("FAKE-b", "FAKE Speakers")]);
    show(
      videoWith(
        vi.fn(async () => {}),
        "FAKE-gone",
      ),
    );
    const button = await trigger();
    // In use but not listed: kept as the last choice, chosen, named by its place.
    await waitFor(() =>
      expect(visibleText(button.textContent ?? "")).toBe("SpeakerSpeaker 3"),
    );
    fireEvent.click(button);
    const radios = screen.getAllByRole("radio");
    expect(
      radios.map((radio) =>
        visibleText(radio.closest("label")?.textContent ?? ""),
      ),
    ).toEqual(["System default", "Speaker 1", "FAKE Speakers", "Speaker 3"]);
    expect(
      screen.getByRole("radio", { name: humanText("Speaker 3") }),
    ).toBeChecked();
  });

  it("lists an output plugged in while it is open, and stops listening when it goes", async () => {
    const devices = devicesWith([speaker("FAKE-a", "FAKE Speakers")]);
    const { unmount } = show(videoWith(vi.fn(async () => {})));
    fireEvent.click(await trigger());
    expect(screen.queryByRole("radio", { name: "FAKE Headphones" })).toBeNull();
    devices.list = [...devices.list, speaker("FAKE-b", "FAKE Headphones")];
    act(() => {
      devices.changed();
    });
    expect(
      await screen.findByRole("radio", { name: "FAKE Headphones" }),
    ).toBeVisible();
    const listeners = devices.addEventListener.mock.calls
      .filter(([type]) => type === "devicechange")
      .map(([, listener]) => listener);
    expect(listeners).toHaveLength(1);
    const [listener] = listeners;
    unmount();
    expect(devices.removeEventListener).toHaveBeenCalledWith(
      "devicechange",
      listener,
    );
  });

  it("takes one choice at a time: a second while the first is under way is not sent", async () => {
    devicesWith([
      speaker("FAKE-a", "FAKE Speakers"),
      speaker("FAKE-b", "FAKE Headphones"),
    ]);
    let finish!: () => void;
    const setSinkId = vi.fn(
      (_id: string) => new Promise<void>((done) => (finish = done)),
    );
    show(videoWith(setSinkId));
    fireEvent.click(await trigger());
    fireEvent.click(screen.getByRole("radio", { name: "FAKE Speakers" }));
    await waitFor(() => expect(setSinkId).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("group")).toHaveAttribute("aria-busy", "true");
    fireEvent.click(screen.getByRole("radio", { name: "FAKE Headphones" }));
    await act(async () => {
      finish();
    });
    expect(setSinkId).toHaveBeenCalledTimes(1);
    expect(setSinkId).toHaveBeenCalledWith("FAKE-a");
    expect(screen.getByRole("group")).toHaveAttribute("aria-busy", "false");
    expect(screen.getByRole("radio", { name: "FAKE Speakers" })).toBeChecked();
  });

  it("says the speaker could not be changed when the chooser fails, not when it is closed", async () => {
    const selectAudioOutput = vi
      .fn<() => Promise<MediaDeviceInfo>>()
      .mockRejectedValueOnce(new DOMException("closed", "AbortError"))
      .mockRejectedValueOnce(new DOMException("denied", "NotAllowedError"))
      .mockRejectedValueOnce(new DOMException("no device", "NotFoundError"));
    devicesWith([], selectAudioOutput);
    const setSinkId = vi.fn(async (_id: string) => {});
    show(videoWith(setSinkId));
    fireEvent.click(await trigger());
    const choose = screen.getByRole("button", { name: "Choose speaker…" });
    // Closed, then refused by the patient: both say nothing.
    for (const times of [1, 2]) {
      fireEvent.click(choose);
      await waitFor(() =>
        expect(selectAudioOutput).toHaveBeenCalledTimes(times),
      );
      await act(async () => {});
      expect(screen.queryByRole("status")).toBeNull();
    }
    fireEvent.click(choose);
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Could not change the speaker. The current output is unchanged.",
    );
    expect(setSinkId).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "System default" })).toBeChecked();
  });
});
