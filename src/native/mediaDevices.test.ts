import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CAPTURE_SAMPLE_RATE,
  NO_CHOICE,
  cameraConstraints,
  deviceIsGone,
  devicesInUse,
  listDevices,
  microphoneConstraints,
  readDeviceChoice,
  rememberDeviceChoice,
  type DeviceLists,
} from "./mediaDevices";

// The camera and microphone half of mediaDevices: the remembered choice, the listing, the
// constraints a chosen device is opened with, and which listed device an open stream really uses.
// The speaker half is in mediaSpeakers.test.ts. FAKE devices only.

const KEY = "mycarlos.videoDevices.v1";

beforeEach(() => window.localStorage.removeItem(KEY));
afterEach(() => {
  window.localStorage.removeItem(KEY);
  vi.restoreAllMocks();
});

const device = (
  deviceId: string,
  kind: MediaDeviceKind,
  label = "",
  groupId?: string,
) => ({ deviceId, kind, label, groupId }) as MediaDeviceInfo;

describe("the remembered camera and microphone", () => {
  it("is the system's default for both until a choice is remembered, then that choice", () => {
    expect(readDeviceChoice()).toEqual(NO_CHOICE);
    rememberDeviceChoice({ camera: "cam-b", microphone: null });
    expect(readDeviceChoice()).toEqual({ camera: "cam-b", microphone: null });
    rememberDeviceChoice({ camera: null, microphone: "mic-a" });
    expect(readDeviceChoice()).toEqual({ camera: null, microphone: "mic-a" });
  });

  it("keeps each stored id only if it is a short non-empty string", () => {
    const cases: [unknown, unknown, string | null, string | null][] = [
      ["cam-a", "mic-a", "cam-a", "mic-a"],
      ["", "mic-a", null, "mic-a"],
      [42, "mic-a", null, "mic-a"],
      ["cam-a", { id: "mic-a" }, "cam-a", null],
      ["x".repeat(256), "y".repeat(257), "x".repeat(256), null],
    ];
    for (const [camera, microphone, wantCamera, wantMicrophone] of cases) {
      window.localStorage.setItem(KEY, JSON.stringify({ camera, microphone }));
      expect(readDeviceChoice()).toEqual({
        camera: wantCamera,
        microphone: wantMicrophone,
      });
    }
  });

  it("is the system's default when what is stored is not a choice at all", () => {
    for (const stored of ["not json", "null", '"cam-a"', "7", "true"]) {
      window.localStorage.setItem(KEY, stored);
      expect(readDeviceChoice()).toEqual(NO_CHOICE);
    }
  });

  it("falls back to the default, and never throws, when storage refuses", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("FAKE denied");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("FAKE denied");
    });
    expect(() =>
      rememberDeviceChoice({ camera: "cam-a", microphone: "mic-a" }),
    ).not.toThrow();
    expect(readDeviceChoice()).toEqual(NO_CHOICE);
  });
});

describe("listDevices: cameras and microphones", () => {
  it("lists each kind apart, leaving out the unnamed-until-allowed and the aliases", async () => {
    const lists = await listDevices({
      enumerateDevices: async () => [
        device("cam-a", "videoinput", "FAKE Laptop camera", "g-cam-a"),
        device("cam-b", "videoinput", "FAKE Webcam", "g-cam-b"),
        device("", "videoinput"),
        device("default", "audioinput", "Default - FAKE Headset", "g-mic-b"),
        device("communications", "audioinput", "Communications", "g-mic-b"),
        device("mic-a", "audioinput", "FAKE Built-in microphone", "g-mic-a"),
        device("mic-b", "audioinput", "FAKE Headset", "g-mic-b"),
        device("", "audioinput"),
        device("spk-a", "audiooutput", "FAKE Speakers", "g-spk-a"),
      ],
    });
    expect(lists.cameras).toEqual([
      { id: "cam-a", label: "FAKE Laptop camera", group: "g-cam-a" },
      { id: "cam-b", label: "FAKE Webcam", group: "g-cam-b" },
    ]);
    expect(lists.microphones).toEqual([
      { id: "mic-a", label: "FAKE Built-in microphone", group: "g-mic-a" },
      { id: "mic-b", label: "FAKE Headset", group: "g-mic-b" },
    ]);
    expect(lists.speakers.map((speaker) => speaker.id)).toEqual(["spk-a"]);
  });

  it("gives an empty group where the browser gives no group id", async () => {
    const lists = await listDevices({
      enumerateDevices: async () => [device("cam-a", "videoinput", "FAKE")],
    });
    expect(lists.cameras).toEqual([{ id: "cam-a", label: "FAKE", group: "" }]);
  });

  it("lists nothing, and never throws, when enumerating fails", async () => {
    const lists = await listDevices({
      enumerateDevices: () => Promise.reject(new Error("FAKE refusal")),
    });
    expect(lists).toEqual({ cameras: [], microphones: [], speakers: [] });
  });
});

describe("the constraints a chosen device is opened with", () => {
  const base: MediaTrackConstraints = {
    facingMode: "environment",
    width: { ideal: 1280 },
  };

  it("keeps the camera constraints as they are when no camera is chosen", () => {
    expect(cameraConstraints(base, null)).toBe(base);
    expect(cameraConstraints(base, "")).toBe(base);
  });

  it("asks for the chosen camera exactly, and drops the facing mode", () => {
    const chosen = cameraConstraints(base, "cam-b");
    expect(chosen).toEqual({
      width: { ideal: 1280 },
      deviceId: { exact: "cam-b" },
    });
    expect("facingMode" in chosen).toBe(false);
    // The base is not changed: the next call without a choice still faces the back camera.
    expect(base.facingMode).toBe("environment");
  });

  it("asks any microphone, or the chosen one exactly, at the 48 kHz capture rate", () => {
    expect(CAPTURE_SAMPLE_RATE).toBe(48_000);
    expect(microphoneConstraints(null)).toEqual({
      sampleRate: { ideal: 48_000 },
    });
    expect(microphoneConstraints("")).toEqual({
      sampleRate: { ideal: 48_000 },
    });
    expect(microphoneConstraints("mic-a")).toEqual({
      deviceId: { exact: "mic-a" },
      sampleRate: { ideal: 48_000 },
    });
  });
});

describe("deviceIsGone", () => {
  it("is true only for the errors that mean the exact device is not there", () => {
    const named = (name: string) => Object.assign(new Error("FAKE"), { name });
    expect(deviceIsGone(named("OverconstrainedError"))).toBe(true);
    expect(deviceIsGone(named("NotFoundError"))).toBe(true);
    expect(deviceIsGone({ name: "NotFoundError" })).toBe(true);
    for (const other of [
      named("NotAllowedError"),
      named("NotReadableError"),
      named("AbortError"),
      new Error("NotFoundError"),
      null,
      undefined,
      "NotFoundError",
    ]) {
      expect(deviceIsGone(other)).toBe(false);
    }
  });
});

describe("devicesInUse", () => {
  const lists: DeviceLists = {
    cameras: [
      { id: "cam-a", label: "FAKE Laptop camera", group: "g-cam-a" },
      { id: "cam-b", label: "FAKE Webcam", group: "g-cam-b" },
    ],
    microphones: [
      { id: "mic-a", label: "FAKE Built-in microphone", group: "g-mic-a" },
      { id: "mic-b", label: "FAKE Headset", group: "g-mic-b" },
    ],
    speakers: [],
  };
  const track = (settings: MediaTrackSettings | (() => never)) =>
    ({
      getSettings: typeof settings === "function" ? settings : () => settings,
    }) as unknown as MediaStreamTrack;
  const stream = (
    video: MediaStreamTrack[],
    audio: MediaStreamTrack[],
  ): MediaStream =>
    ({
      getVideoTracks: () => video,
      getAudioTracks: () => audio,
    }) as unknown as MediaStream;

  it("names the listed devices the tracks report", () => {
    expect(
      devicesInUse(
        stream(
          [track({ deviceId: "cam-b", groupId: "g-cam-b" })],
          [track({ deviceId: "mic-a", groupId: "g-mic-a" })],
        ),
        lists,
      ),
    ).toEqual({ camera: "cam-b", microphone: "mic-a" });
  });

  it("matches the system default's alias id to the listed device by its group", () => {
    expect(
      devicesInUse(
        stream([], [track({ deviceId: "default", groupId: "g-mic-b" })]),
        lists,
      ),
    ).toEqual({ camera: null, microphone: "mic-b" });
  });

  it("is the system's default, never the first listed, when nothing matches", () => {
    expect(
      devicesInUse(
        stream(
          [track({ deviceId: "cam-gone", groupId: "g-unknown" })],
          [track({ deviceId: "default" })],
        ),
        lists,
      ),
    ).toEqual({ camera: null, microphone: null });
  });

  it("does not take a reported id from the other kind's list", () => {
    expect(
      devicesInUse(stream([track({ deviceId: "mic-a" })], []), lists),
    ).toEqual({ camera: null, microphone: null });
  });

  it("is the system's default for a track whose settings cannot be read", () => {
    const broken = track(() => {
      throw new Error("FAKE ended");
    });
    expect(
      devicesInUse(stream([broken], [track({ deviceId: "mic-b" })]), lists),
    ).toEqual({ camera: null, microphone: "mic-b" });
  });
});
