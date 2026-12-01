import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  canChooseSpeaker,
  listDevices,
  readSpeakerChoice,
  rememberSpeakerChoice,
} from "./mediaDevices";

// The speaker the microphone test plays on: the list of outputs, the remembered choice, and
// whether this web view can route sound at all. FAKE devices only.

const KEY = "mycarlos.testSpeaker.v1";

beforeEach(() => window.localStorage.removeItem(KEY));
afterEach(() => {
  window.localStorage.removeItem(KEY);
  vi.unstubAllGlobals();
});

describe("the sound outputs", () => {
  const device = (
    deviceId: string,
    kind: MediaDeviceKind,
    label = "",
    groupId = "",
  ) => ({ deviceId, kind, label, groupId }) as MediaDeviceInfo;

  it("lists the outputs, leaving out the unnamed-until-allowed, the aliases and the other kinds", async () => {
    const lists = await listDevices({
      enumerateDevices: async () => [
        device("spk-a", "audiooutput", "FAKE Speakers", "g1"),
        device("spk-b", "audiooutput", "FAKE Headphones", "g2"),
        // Before the first permission some browsers list outputs with no id; the system's default
        // is listed again under an alias.
        device("", "audiooutput"),
        device("default", "audiooutput", "Default - FAKE Speakers", "g1"),
        device("communications", "audiooutput", "Communications", "g1"),
        device("mic-a", "audioinput", "FAKE Microphone"),
        device("cam-a", "videoinput", "FAKE Camera"),
      ],
    });
    expect(lists.speakers).toEqual([
      { id: "spk-a", label: "FAKE Speakers", group: "g1" },
      { id: "spk-b", label: "FAKE Headphones", group: "g2" },
    ]);
    expect(lists.microphones.map((one) => one.id)).toEqual(["mic-a"]);
    expect(lists.cameras.map((one) => one.id)).toEqual(["cam-a"]);
  });

  it("lists none when the browser cannot enumerate", async () => {
    expect((await listDevices(undefined)).speakers).toEqual([]);
    expect(
      (
        await listDevices({
          enumerateDevices: async () => {
            throw new Error("FAKE refusal");
          },
        })
      ).speakers,
    ).toEqual([]);
  });
});

describe("the remembered speaker", () => {
  it("is the system's default until one is chosen, and remembers a choice by its id", () => {
    expect(readSpeakerChoice()).toBeNull();
    rememberSpeakerChoice("spk-b");
    expect(readSpeakerChoice()).toBe("spk-b");
    expect(window.localStorage.getItem(KEY)).toBe('"spk-b"');
    rememberSpeakerChoice(null);
    expect(readSpeakerChoice()).toBeNull();
  });

  it("ignores anything stored that is not a short id", () => {
    for (const stored of [
      "not json",
      "{}",
      "42",
      '""',
      JSON.stringify("x".repeat(257)),
    ]) {
      window.localStorage.setItem(KEY, stored);
      expect(readSpeakerChoice(), stored.slice(0, 20)).toBeNull();
    }
  });

  it("falls back to the default when storage refuses", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("FAKE denied");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("FAKE denied");
    });
    expect(readSpeakerChoice()).toBeNull();
    expect(() => rememberSpeakerChoice("spk-a")).not.toThrow();
    vi.restoreAllMocks();
  });
});

describe("whether the web view can route sound", () => {
  it("is true only where AudioContext can name an output", () => {
    class WithRouting {
      setSinkId() {
        return Promise.resolve();
      }
    }
    vi.stubGlobal("AudioContext", WithRouting);
    expect(canChooseSpeaker()).toBe(true);
    // WebKit: an AudioContext with no setSinkId.
    vi.stubGlobal("AudioContext", class {});
    expect(canChooseSpeaker()).toBe(false);
    vi.stubGlobal("AudioContext", undefined);
    expect(canChooseSpeaker()).toBe(false);
  });
});
