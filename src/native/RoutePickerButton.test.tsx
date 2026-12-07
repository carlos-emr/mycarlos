import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { RoutePickerButton } from "./RoutePickerButton";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

/** The button's accessible name in English. */
const NAME = humanText("Choose where the sound plays");

beforeEach(() => {
  native.invoke.mockReset();
  setLocaleOverride("en");
});
afterEach(() => {
  setLocaleOverride(null);
});

/** Native's answer to each command; anything not listed fails, as a missing command does. */
function answers(replies: Record<string, string | Error>) {
  native.invoke.mockImplementation((command: string) => {
    const reply = replies[command];
    if (reply === undefined) return Promise.reject(new Error("no command"));
    return reply instanceof Error
      ? Promise.reject(reply)
      : Promise.resolve(reply);
  });
}

describe("the iPhone sound-route button in the Record dialog", () => {
  it("asks native once, without a payload, and shows the button only on `ready`", async () => {
    answers({ iphone_route_picker_probe: "ready" });
    render(<RoutePickerButton disabled={false} />);
    expect(await screen.findByRole("button", { name: NAME })).toBeEnabled();
    expect(native.invoke).toHaveBeenCalledTimes(1);
    expect(native.invoke).toHaveBeenCalledWith("iphone_route_picker_probe");
  });

  it.each(["notAnIphone", "unavailable", "something else"])(
    "shows nothing when native answers %s",
    async (word) => {
      answers({ iphone_route_picker_probe: word });
      const { container } = render(<RoutePickerButton disabled={false} />);
      await waitFor(() => expect(native.invoke).toHaveBeenCalled());
      expect(container).toBeEmptyDOMElement();
    },
  );

  it("shows nothing where native has no such command, or the call fails", async () => {
    answers({});
    const { container } = render(<RoutePickerButton disabled={false} />);
    await waitFor(() => expect(native.invoke).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });

  it("asks native to show the sheet when pressed, and stays while native says ready", async () => {
    answers({
      iphone_route_picker_probe: "ready",
      iphone_route_picker_show: "ready",
    });
    render(<RoutePickerButton disabled={false} />);
    await userEvent.click(await screen.findByRole("button", { name: NAME }));
    await waitFor(() =>
      expect(native.invoke).toHaveBeenCalledWith("iphone_route_picker_show"),
    );
    expect(screen.getByRole("button", { name: NAME })).toBeInTheDocument();
  });

  it("removes itself when native cannot open the sheet, so it is never a dead button", async () => {
    answers({
      iphone_route_picker_probe: "ready",
      iphone_route_picker_show: "unavailable",
    });
    const { container } = render(<RoutePickerButton disabled={false} />);
    await userEvent.click(await screen.findByRole("button", { name: NAME }));
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });

  it("removes itself when the show call fails", async () => {
    answers({
      iphone_route_picker_probe: "ready",
      iphone_route_picker_show: new Error("failed"),
    });
    const { container } = render(<RoutePickerButton disabled={false} />);
    await userEvent.click(await screen.findByRole("button", { name: NAME }));
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });

  it("is disabled while the dialog says so (a test or a recording is under way)", async () => {
    answers({ iphone_route_picker_probe: "ready" });
    render(<RoutePickerButton disabled={true} />);
    expect(await screen.findByRole("button", { name: NAME })).toBeDisabled();
  });

  it("is named in the patient's language and has no accessibility violations", async () => {
    setLocaleOverride("fr");
    answers({ iphone_route_picker_probe: "ready" });
    const { container } = render(<RoutePickerButton disabled={false} />);
    await screen.findByRole("button", {
      name: "Choisir où le son est diffusé",
    });
    const result = await axe.run(container);
    expect(result.violations).toEqual([]);
  });
});
