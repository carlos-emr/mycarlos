import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
// Registers toHaveHumanTextContent.
import "../test/humanText";
import { CameraDialog } from "./CameraDialog";

// CameraDialog.tsx l.137 and l.377, which its own tests do not reach: a web view with no camera
// interface at all (navigator.mediaDevices or its getUserMedia missing), and a press inside the
// dialog, which must not reach its backdrop: a press there closes the dialog.

const EXPLAINED_KEY = "mycarlos.cameraExplained.v1";
let previousMedia: PropertyDescriptor | undefined;
beforeEach(() => {
  setLocaleOverride("en");
  window.localStorage.removeItem(EXPLAINED_KEY);
  previousMedia = Object.getOwnPropertyDescriptor(navigator, "mediaDevices");
});
afterEach(() => {
  if (previousMedia)
    Object.defineProperty(navigator, "mediaDevices", previousMedia);
  else delete (navigator as { mediaDevices?: unknown }).mediaDevices;
  window.localStorage.removeItem(EXPLAINED_KEY);
  setLocaleOverride(null);
});

const open = () =>
  render(
    <CameraDialog
      platform="windows"
      notice=""
      saving={false}
      onUse={vi.fn(async () => {})}
      onClose={vi.fn()}
    />,
  );

describe("CameraDialog, edges", () => {
  it.each([
    ["no media devices", undefined],
    ["media devices without getUserMedia", {}],
  ])(
    "says no camera was found where the web view has %s",
    async (_kind, devices) => {
      Object.defineProperty(navigator, "mediaDevices", {
        configurable: true,
        value: devices,
      });
      open();
      fireEvent.click(screen.getByRole("button", { name: "Use the camera" }));
      expect(await screen.findByRole("alert")).toHaveHumanTextContent(
        "No camera was found. Connect a camera, then choose Try again.",
      );
      expect(screen.getByRole("button", { name: "Try again" })).toBeVisible();
    },
  );

  it("does not close on a press inside, and closes on a press on the backdrop", () => {
    const onClose = vi.fn();
    render(
      <CameraDialog
        platform="windows"
        notice=""
        saving={false}
        onUse={vi.fn(async () => {})}
        onClose={onClose}
      />,
    );
    const dialog = screen.getByRole("dialog");
    fireEvent.mouseDown(dialog);
    fireEvent.mouseDown(screen.getByRole("button", { name: "Use the camera" }));
    expect(onClose).not.toHaveBeenCalled();
    expect(dialog).toBeVisible();
    fireEvent.mouseDown(dialog.parentElement!);
    expect(onClose).toHaveBeenCalledOnce();
  });
});
