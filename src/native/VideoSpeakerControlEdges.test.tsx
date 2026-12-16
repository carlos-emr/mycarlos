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
import { VideoSpeakerControl } from "./VideoSpeakerControl";

// VideoSpeakerControl.tsx l.30, l.36, l.54 and l.104, which its own tests do not reach: a web view
// that can open the system's chooser but cannot list outputs; an older list of outputs answering
// after a newer one; the outputs no longer readable; and the system's chooser closed with no
// output given.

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

function videoWith(setSinkId: (id: string) => Promise<void>): HTMLVideoElement {
  const video = document.createElement("video");
  Object.defineProperty(video, "setSinkId", { value: setSinkId });
  Object.defineProperty(video, "sinkId", { value: "" });
  return video;
}
function useDevices(devices: object) {
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: devices,
  });
}
const speaker = (deviceId: string, label: string): Device => ({
  deviceId,
  kind: "audiooutput",
  label,
});
const show = (video: HTMLVideoElement) =>
  render(<VideoSpeakerControl videoRef={{ current: video }} />);
const trigger = () => screen.findByRole("button", { name: /^Speaker / });

describe("VideoSpeakerControl, edges", () => {
  it("offers the system's chooser alone where the outputs cannot be listed", async () => {
    const addEventListener = vi.fn();
    useDevices({
      selectAudioOutput: vi.fn(),
      addEventListener,
      removeEventListener: vi.fn(),
    });
    show(videoWith(vi.fn(async () => {})));
    fireEvent.click(await trigger());
    expect(screen.getAllByRole("radio")).toHaveLength(1);
    expect(screen.getByRole("radio", { name: "System default" })).toBeChecked();
    expect(
      screen.getByRole("button", { name: "Choose speaker…" }),
    ).toBeVisible();
    // Nothing to list again when a device comes or goes.
    expect(addEventListener).not.toHaveBeenCalled();
  });

  it("keeps the newer list of outputs when an older one answers late", async () => {
    let late!: (list: Device[]) => void;
    const target = new EventTarget();
    const enumerateDevices = vi
      .fn<() => Promise<Device[]>>()
      .mockImplementationOnce(() => new Promise((resolve) => (late = resolve)))
      .mockResolvedValue([
        speaker("FAKE-a", "FAKE Speakers"),
        speaker("FAKE-b", "FAKE Headphones"),
      ]);
    useDevices({
      enumerateDevices,
      addEventListener: target.addEventListener.bind(target),
      removeEventListener: target.removeEventListener.bind(target),
    });
    show(videoWith(vi.fn(async () => {})));
    act(() => {
      target.dispatchEvent(new Event("devicechange"));
    });
    fireEvent.click(await trigger());
    expect(
      await screen.findByRole("radio", { name: "FAKE Headphones" }),
    ).toBeVisible();
    await act(async () => late([speaker("FAKE-a", "FAKE Speakers")]));
    expect(
      screen.getByRole("radio", { name: "FAKE Headphones" }),
    ).toBeVisible();
    expect(enumerateDevices).toHaveBeenCalledTimes(2);
  });

  it("lists no outputs once they can no longer be read", async () => {
    const target = new EventTarget();
    const enumerateDevices = vi
      .fn<() => Promise<Device[]>>()
      .mockResolvedValueOnce([speaker("FAKE-a", "FAKE Speakers")])
      .mockRejectedValue(new DOMException("FAKE", "NotAllowedError"));
    useDevices({
      enumerateDevices,
      selectAudioOutput: vi.fn(),
      addEventListener: target.addEventListener.bind(target),
      removeEventListener: target.removeEventListener.bind(target),
    });
    show(videoWith(vi.fn(async () => {})));
    fireEvent.click(await trigger());
    expect(
      await screen.findByRole("radio", { name: "FAKE Speakers" }),
    ).toBeVisible();
    act(() => {
      target.dispatchEvent(new Event("devicechange"));
    });
    await waitFor(() =>
      expect(screen.queryByRole("radio", { name: "FAKE Speakers" })).toBeNull(),
    );
    expect(screen.getByRole("radio", { name: "System default" })).toBeChecked();
  });

  it("changes nothing, and says nothing, when the system's chooser gives no output", async () => {
    const selectAudioOutput = vi.fn(
      async () => undefined as unknown as MediaDeviceInfo,
    );
    useDevices({ enumerateDevices: vi.fn(async () => []), selectAudioOutput });
    const setSinkId = vi.fn(async (_id: string) => {});
    show(videoWith(setSinkId));
    fireEvent.click(await trigger());
    fireEvent.click(screen.getByRole("button", { name: "Choose speaker…" }));
    await waitFor(() => expect(selectAudioOutput).toHaveBeenCalledOnce());
    await waitFor(() =>
      expect(screen.getByRole("group")).toHaveAttribute("aria-busy", "false"),
    );
    expect(setSinkId).not.toHaveBeenCalled();
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByRole("radio", { name: "System default" })).toBeChecked();
  });
});
