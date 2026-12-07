import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import "../test/humanText"; // registers toHaveHumanTextContent
import type { ModelStatus } from "../ai/types";
import { AiSpeedCheck } from "./AiSpeedCheck";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
// The vault bridge imports `Channel` wherever this screen's modules load, so the mock exports it.
vi.mock("@tauri-apps/api/core", () => ({
  invoke: native.invoke,
  Channel: class {
    onmessage: (value: unknown) => void = () => undefined;
  },
}));

// FAKE model and numbers only.
const installed: ModelStatus = {
  state: "installed",
  model: { name: "FAKE model", sha256: "ab".repeat(32) },
  capacity: { contextTokens: 8192, documentTokens: 6510 },
};
const MEASURED = { promptMilliTps: 10_000, answerMilliTps: 2_500 };

beforeEach(() => {
  native.invoke.mockReset();
  act(() => setLocaleOverride("en"));
});
afterEach(() => act(() => setLocaleOverride(null)));

const START = "Check this computer's speed";

describe("a speed check that fails in some way other than being stopped", () => {
  it("says what the failure says, is not mistaken for a stopped check, and can be run again", async () => {
    let attempt = 0;
    native.invoke.mockImplementation((command: string) => {
      if (command === "ai_model_speed") return Promise.resolve(null);
      if (command === "ai_speed_check") {
        attempt += 1;
        return attempt === 1
          ? Promise.reject({
              code: "FAKE_unlisted_code",
              message: "FAKE: the model could not be started.",
            })
          : Promise.resolve(MEASURED);
      }
      return Promise.resolve(undefined);
    });
    const user = userEvent.setup();
    render(<AiSpeedCheck status={installed} />);

    await user.click(await screen.findByRole("button", { name: START }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("FAKE: the model could not be started.");
    expect(alert).not.toHaveTextContent("The check was stopped");
    // Not working any more (Stop is gone) and not a result either: it may be tried again.
    expect(
      screen.queryByRole("button", { name: "Stop the check" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Not checked yet.")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: START })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: START }));

    // The second run clears the first one's words and shows its own result.
    expect(await screen.findByRole("status")).toHaveHumanTextContent(
      "Measured on this computer: the AI helper reads about 7.5 words a second and writes about 1.9.",
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(native.invoke).toHaveBeenCalledTimes(3); // the saved result, then two checks
  });

  it("keeps a result from before when a later check fails", async () => {
    native.invoke.mockImplementation((command: string) => {
      if (command === "ai_model_speed") return Promise.resolve(MEASURED);
      if (command === "ai_speed_check")
        return Promise.reject({ message: "FAKE: out of memory." });
      return Promise.resolve(undefined);
    });
    const user = userEvent.setup();
    render(<AiSpeedCheck status={installed} />);
    expect(await screen.findByRole("status")).toHaveHumanTextContent(
      "reads about 7.5 words a second",
    );

    await user.click(screen.getByRole("button", { name: START }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "FAKE: out of memory.",
    );
    // The earlier measurement is still true of this computer, so it is still shown.
    expect(screen.getByRole("status")).toHaveHumanTextContent(
      "reads about 7.5 words a second",
    );
  });
});
