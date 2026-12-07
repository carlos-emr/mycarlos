import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { visibleText } from "../test/humanText";
import { DevicePick } from "./DevicePick";
import type { DeviceInfo } from "./mediaDevices";

// DevicePick on its own: the record and photo dialogs' tests cover it in place
// (none, one, "System default"). This is what they do not reach: a device with
// no name is named by its place in the list, and a choice reports its kind and
// id. FAKE devices only.

const device = (id: string, label = ""): DeviceInfo => ({
  id,
  label,
  group: `FAKE group ${id}`,
});

function pick(
  devices: DeviceInfo[],
  current: string | null,
  {
    disabled = false,
    onChange = vi.fn(),
  }: {
    disabled?: boolean;
    onChange?: (kind: "camera", id: string) => void;
  } = {},
) {
  render(
    <DevicePick
      kind="camera"
      label="Camera"
      unnamed="interface.RecordDialog.unnamedCamera"
      devices={devices}
      current={current}
      disabled={disabled}
      onChange={onChange}
    />,
  );
  return screen.getByRole("combobox", { name: "Camera" }) as HTMLSelectElement;
}

const shown = (list: HTMLSelectElement) =>
  Array.from(list.options).map((option) => visibleText(option.text));

describe("DevicePick", () => {
  it("names a device the browser gives no name by its place in the list", () => {
    const list = pick(
      [device("cam-a"), device("cam-b", "FAKE Front Camera"), device("cam-c")],
      "cam-c",
    );
    expect(shown(list)).toEqual(["Camera 1", "FAKE Front Camera", "Camera 3"]);
    expect(list.value).toBe("cam-c");
    expect(list.id).toBe("record-device-camera");
  });

  it("names unnamed microphones and speakers as microphones and speakers", () => {
    render(
      <>
        <DevicePick
          kind="microphone"
          label="Microphone"
          unnamed="interface.RecordDialog.unnamedMicrophone"
          devices={[device("mic-a"), device("mic-b")]}
          current="mic-b"
          disabled={false}
          onChange={vi.fn()}
        />
        <DevicePick
          kind="speaker"
          label="Speaker"
          unnamed="interface.RecordDialog.unnamedSpeaker"
          devices={[device("spk-a"), device("spk-b")]}
          current="spk-a"
          disabled={false}
          onChange={vi.fn()}
        />
      </>,
    );
    const microphones = screen.getByRole("combobox", {
      name: "Microphone",
    }) as HTMLSelectElement;
    const speakers = screen.getByRole("combobox", {
      name: "Speaker",
    }) as HTMLSelectElement;
    expect(shown(microphones)).toEqual(["Microphone 1", "Microphone 2"]);
    expect(shown(speakers)).toEqual(["Speaker 1", "Speaker 2"]);
    expect(microphones.id).toBe("record-device-microphone");
    expect(speakers.id).toBe("record-device-speaker");
  });

  it("reports the kind and the id of the device chosen", () => {
    const onChange = vi.fn();
    const list = pick(
      [device("cam-a", "FAKE Camera A"), device("cam-b", "FAKE Camera B")],
      "cam-a",
      { onChange },
    );
    fireEvent.change(list, { target: { value: "cam-b" } });
    expect(onChange).toHaveBeenCalledExactlyOnceWith("camera", "cam-b");
  });

  it("cannot be changed while the dialog says no, even with several devices", () => {
    const list = pick([device("cam-a"), device("cam-b")], "cam-a", {
      disabled: true,
    });
    expect(list).toBeDisabled();
  });

  it("shows the one device as in use even when the browser names another", () => {
    const list = pick(
      [device("cam-only", "FAKE Only Camera")],
      "cam-elsewhere",
    );
    expect(shown(list)).toEqual(["FAKE Only Camera"]);
    expect(list.value).toBe("cam-only");
    expect(list).toBeDisabled();
  });
});
