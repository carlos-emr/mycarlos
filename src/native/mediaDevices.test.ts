import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CAPTURE_SAMPLE_RATE,
  NO_CHOICE,
  cameraConstraints,
  deviceIsGone,
  devicesInUse,
  microphoneConstraints,
  readDeviceChoice,
  rememberDeviceChoice,
  type DeviceLists,
} from "./mediaDevices";

// The pure parts of the camera and microphone choice (#359): the constraints a chosen device
// becomes, which errors mean the device is gone, which listed device an open stream really uses,
// and what a stored choice may hold. FAKE device ids and names only.

describe("the picture constraints for a chosen camera", () => {
  const base: MediaTrackConstraints = {
    facingMode: "environment",
    width: { ideal: 1280 },
  };

  it("leave the defaults as they are when no camera was chosen", () => {
    expect(cameraConstraints(base, null)).toBe(base);
    expect(cameraConstraints(base, "")).toBe(base);
  });

  it("name the chosen camera exactly and drop the facing mode, keeping the rest", () => {
    expect(cameraConstraints(base, "cam-b")).toEqual({
      width: { ideal: 1280 },
      deviceId: { exact: "cam-b" },
    });
    // The caller's own constraints are not changed.
    expect(base).toEqual({ facingMode: "environment", width: { ideal: 1280 } });
  });
});

describe("the sound constraints for a chosen microphone", () => {
  it("ask any microphone for a 48 kHz capture when none was chosen", () => {
    const constraints = microphoneConstraints(null);
    expect(constraints).toEqual({ sampleRate: { ideal: 48_000 } });
    expect("deviceId" in constraints).toBe(false);
    expect(CAPTURE_SAMPLE_RATE).toBe(48_000);
  });

  it("name the chosen microphone exactly, with the same capture rate", () => {
    expect(microphoneConstraints("mic-b")).toEqual({
      deviceId: { exact: "mic-b" },
      sampleRate: { ideal: CAPTURE_SAMPLE_RATE },
    });
  });
});

describe("whether a device is gone", () => {
  it("is true for the two errors an exact device that is not there gives", () => {
    expect(deviceIsGone(new DOMException("FAKE", "NotFoundError"))).toBe(true);
    expect(deviceIsGone({ name: "OverconstrainedError" })).toBe(true);
  });

  it("is false for a refusal, a busy device and anything that is not an error", () => {
    expect(deviceIsGone(new DOMException("FAKE", "NotAllowedError"))).toBe(
      false,
    );
    expect(deviceIsGone({ name: "NotReadableError" })).toBe(false);
    expect(deviceIsGone(new Error("NotFoundError"))).toBe(false);
    for (const nothing of [null, undefined, "NotFoundError", 0, {}]) {
      expect(deviceIsGone(nothing)).toBe(false);
    }
  });
});

describe("which listed devices an open stream uses", () => {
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

  it("are the ids the tracks report, when those are listed", () => {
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

  it("match the system default's alias to the listed device of the same group", () => {
    expect(
      devicesInUse(
        stream([], [track({ deviceId: "default", groupId: "g-mic-b" })]),
        lists,
      ),
    ).toEqual({ camera: null, microphone: "mic-b" });
    // An empty reported id is no id: the group decides.
    expect(
      devicesInUse(
        stream([track({ deviceId: "", groupId: "g-cam-a" })], []),
        lists,
      ).camera,
    ).toBe("cam-a");
  });

  it("are the system's default, never the first one listed, when nothing matches", () => {
    expect(
      devicesInUse(
        stream(
          [track({ deviceId: "cam-unknown" })],
          [track({ deviceId: "default", groupId: "g-elsewhere" })],
        ),
        lists,
      ),
    ).toEqual(NO_CHOICE);
  });

  it("match a camera only among the cameras, not the microphones", () => {
    expect(
      devicesInUse(
        stream([track({ deviceId: "mic-a", groupId: "g-mic-a" })], []),
        lists,
      ).camera,
    ).toBeNull();
  });

  it("are unknown when a stream has no tracks or a track cannot say", () => {
    expect(devicesInUse(stream([], []), lists)).toEqual(NO_CHOICE);
    const refuses = track(() => {
      throw new Error("FAKE ended track");
    });
    expect(devicesInUse(stream([refuses], [refuses]), lists)).toEqual(
      NO_CHOICE,
    );
  });
});

describe("the remembered camera and microphone", () => {
  const KEY = "mycarlos.videoDevices.v1";

  beforeEach(() => window.localStorage.removeItem(KEY));
  afterEach(() => {
    window.localStorage.removeItem(KEY);
    vi.restoreAllMocks();
  });

  it("is the system's default until one is chosen, and comes back as it was kept", () => {
    expect(readDeviceChoice()).toEqual(NO_CHOICE);
    rememberDeviceChoice({ camera: "cam-b", microphone: null });
    expect(readDeviceChoice()).toEqual({ camera: "cam-b", microphone: null });
  });

  it("keeps only short, non-empty string ids from what is stored", () => {
    window.localStorage.setItem(
      KEY,
      JSON.stringify({ camera: "x".repeat(257), microphone: "y".repeat(256) }),
    );
    expect(readDeviceChoice()).toEqual({
      camera: null,
      microphone: "y".repeat(256),
    });
    window.localStorage.setItem(
      KEY,
      JSON.stringify({ camera: "", microphone: 42 }),
    );
    expect(readDeviceChoice()).toEqual(NO_CHOICE);
  });

  it("is the system's default for stored text that is not a choice", () => {
    for (const stored of ["{not json", "42", '"cam-a"', "null", "[]"]) {
      window.localStorage.setItem(KEY, stored);
      expect(readDeviceChoice()).toEqual(NO_CHOICE);
    }
  });

  it("neither throws nor keeps anything when storage refuses", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("FAKE quota", "QuotaExceededError");
    });
    expect(() =>
      rememberDeviceChoice({ camera: "cam-a", microphone: "mic-a" }),
    ).not.toThrow();
    vi.restoreAllMocks();
    expect(readDeviceChoice()).toEqual(NO_CHOICE);

    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new DOMException("FAKE denied", "SecurityError");
    });
    expect(readDeviceChoice()).toEqual(NO_CHOICE);
  });
});
