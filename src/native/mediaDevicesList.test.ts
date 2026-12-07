import { describe, expect, it } from "vitest";
import { listDevices } from "./mediaDevices";

// listDevices for the cameras and microphones: which entries the browser gives become choices.
// The speaker outputs are in mediaSpeakers.test.ts; the choice, constraints and device in use are
// in mediaDevices.test.ts. FAKE devices only.

const device = (
  deviceId: string,
  kind: MediaDeviceKind,
  label = "",
  groupId?: string,
) => ({ deviceId, kind, label, groupId }) as MediaDeviceInfo;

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
