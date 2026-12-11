import { humanText } from "../test/humanText";
import { birthDateGroup, enterBirthDate } from "../test/birthDate";
import { LOCALES, setLocaleOverride, translate } from "../i18n";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CreateVault, ResetConfirmation, UnlockVault } from "./VaultAuth";

const restoreBridge = {
  pickRestoreSource: vi.fn().mockResolvedValue(null),
  inspectRestore: vi.fn(),
  restore: vi.fn(),
};

describe("CreateVault: the first person's details (#234)", () => {
  const PASS = "river-azimuth-cobalt-sparrow-934";
  const form = (onCreate = vi.fn().mockResolvedValue(undefined)) => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
        askDetails
      />,
    );
    fireEvent.change(
      screen.getByLabelText(humanText("Whose records will you keep here?")),
      { target: { value: "FAKE Robin" } },
    );
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i)))
      fireEvent.change(field, { target: { value: PASS } });
    return {
      onCreate,
      create: screen.getByRole("button", { name: humanText("Create vault") }),
      fullName: () =>
        screen.getByLabelText(humanText("Full name, as on clinic documents")),
      birthDate: () => birthDateGroup(),
    };
  };

  it("asks for them after whose records these are, and passes them on", () => {
    const { onCreate, create, fullName, birthDate } = form();
    expect(
      screen.getByRole("group", {
        name: humanText("Full name and date of birth"),
      }),
    ).toBeVisible();
    // A full name and a date (or "unknown") are needed, unless later.
    expect(create).toBeDisabled();
    fireEvent.change(fullName(), {
      target: { value: "  FAKE Robin Example " },
    });
    expect(create).toBeDisabled();
    expect(
      screen.getByText(
        humanText("Enter a date of birth or choose that it is unknown."),
      ),
    ).toBeVisible();
    enterBirthDate(birthDate(), "1980-04-12");
    expect(create).toBeEnabled();
    fireEvent.click(create);
    // The last argument is the vault's username, asked only where one opens vaults.
    expect(onCreate).toHaveBeenCalledWith(
      "FAKE Robin",
      PASS,
      { fullName: "FAKE Robin Example", birthDate: "1980-04-12" },
      undefined,
    );
  });

  it("refuses a date in the future and takes an unknown one", () => {
    const { onCreate, create, fullName, birthDate } = form();
    fireEvent.change(fullName(), { target: { value: "FAKE Robin Example" } });
    enterBirthDate(birthDate(), "2999-01-01");
    expect(
      screen.getByText(humanText("A birth date cannot be in the future.")),
    ).toBeVisible();
    expect(create).toBeDisabled();
    fireEvent.click(
      screen.getByLabelText(
        humanText("I don't know this person's date of birth"),
      ),
    );
    expect(create).toBeEnabled();
    fireEvent.click(create);
    expect(onCreate).toHaveBeenCalledWith(
      "FAKE Robin",
      PASS,
      { fullName: "FAKE Robin Example" },
      undefined,
    );
  });

  it("says nothing in red before the details are started, unless only they hold Create back", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
        askDetails
      />,
    );
    const missing = () =>
      screen.queryByText(humanText("Enter the person's full name."));
    fireEvent.change(
      screen.getByLabelText(humanText("Whose records will you keep here?")),
      { target: { value: "FAKE Robin" } },
    );
    expect(missing()).toBeNull();
    // Started on, then emptied: now it is said.
    const fullName = screen.getByLabelText(
      humanText("Full name, as on clinic documents"),
    );
    fireEvent.change(fullName, { target: { value: "F" } });
    fireEvent.change(fullName, { target: { value: "" } });
    expect(missing()).toBeVisible();
  });

  it("says what the details need once everything else is ready", () => {
    form();
    expect(
      screen.getByText(humanText("Enter the person's full name.")),
    ).toBeVisible();
  });

  it("can leave them for later: no fields, and none passed on", () => {
    const { onCreate, create } = form();
    fireEvent.click(screen.getByLabelText(humanText("Add them later")));
    expect(
      screen.queryByLabelText(humanText("Full name, as on clinic documents")),
    ).toBeNull();
    expect(create).toBeEnabled();
    fireEvent.click(create);
    expect(onCreate).toHaveBeenCalledWith("FAKE Robin", PASS);
  });

  it("does not ask where the vault cannot keep them", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    expect(
      screen.queryByRole("group", {
        name: humanText("Full name and date of birth"),
      }),
    ).toBeNull();
  });
});

describe("CreateVault", () => {
  it("rejects a visually empty first-vault username before creating it", () => {
    const onCreate = vi.fn();
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
        askVaultName
      />,
    );
    const name = screen.getByLabelText(humanText("Vault username"));
    fireEvent.change(name, { target: { value: "\u3164\u200b\u0085" } });
    fireEvent.change(
      screen.getByLabelText(humanText("Whose records will you keep here?")),
      {
        target: { value: "FAKE Robin" },
      },
    );
    const passphrase = "river-azimuth-cobalt-sparrow-934";
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i))) {
      fireEvent.change(field, { target: { value: passphrase } });
    }
    const create = screen.getByRole("button", {
      name: humanText("Create vault"),
    });
    expect(create).toBeDisabled();
    fireEvent.submit(create.closest("form")!);
    expect(onCreate).not.toHaveBeenCalled();

    fireEvent.change(name, { target: { value: "FAKE Robin" } });
    expect(create).toBeEnabled();
    fireEvent.click(create);
    expect(onCreate).toHaveBeenCalledExactlyOnceWith(
      "FAKE Robin",
      passphrase,
      undefined,
      "FAKE Robin",
    );
  });

  it("refuses a passphrase under the minimum as the vault counts it", () => {
    const onCreate = vi.fn().mockResolvedValue(undefined);
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
      />,
    );
    fireEvent.change(
      screen.getByLabelText(humanText("Whose records will you keep here?")),
      {
        target: { value: "Jamie" },
      },
    );
    // Fifteen code points typed with a decomposed accent are fourteen after NFC
    // normalization, which is the form the vault checks.
    const short = "café lanterns!";
    expect([...short].length).toBe(15);
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i)))
      fireEvent.change(field, { target: { value: short } });

    expect(screen.getByText(humanText(/too short/))).toBeVisible();
    const create = screen.getByRole("button", {
      name: humanText("Create vault"),
    });
    expect(create).toBeDisabled();
    fireEvent.submit(create.closest("form")!);
    expect(onCreate).not.toHaveBeenCalled();

    // Astral characters count once each, as the vault counts them.
    const astral = "\u{1F332}".repeat(15);
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i)))
      fireEvent.change(field, { target: { value: astral } });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(create).toBeEnabled();
  });

  it("accepts a profile name of 120 characters that need two UTF-16 units each", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    const profile = screen.getByLabelText(
      humanText("Whose records will you keep here?"),
    );
    fireEvent.change(profile, { target: { value: "\u{1F332}".repeat(120) } });
    expect(profile).toHaveValue("\u{1F332}".repeat(120));
    expect((profile as HTMLInputElement).maxLength).toBe(240);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    fireEvent.change(profile, { target: { value: "a".repeat(121) } });
    expect(screen.getByRole("alert")).toHaveHumanTextContent("too long");
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeDisabled();
  });

  it("refuses a profile name of only spaces, which the vault would refuse", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    fireEvent.change(
      screen.getByLabelText(humanText("Whose records will you keep here?")),
      {
        target: { value: "   " },
      },
    );
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i)))
      fireEvent.change(field, {
        target: { value: "river-azimuth-cobalt-sparrow-934" },
      });
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeDisabled();
  });

  it("reads the passphrase rules with the passphrase field", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    expect(
      screen.getByLabelText(humanText("Passphrase")),
    ).toHaveHumanAccessibleDescription(
      /^0 character passphrase Your passphrase needs to be: At least 15 characters\s*, not yet/,
    );
  });

  it("keeps an empty status line on the page without taking up space", () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn()}
      />,
    );
    // The Create form's own; the checklist's is read by screen readers only,
    // and the last is under "Restore from a backup".
    const status = document.querySelector<HTMLElement>("form > [role=status]")!;
    expect(status).toBeEmptyDOMElement();
    expect(status.getBoundingClientRect().height).toBe(0);
    // The same 12px as between the other fields.
    const above = screen
      .getByRole("button", {
        name: humanText("Show passphrase in Confirm passphrase"),
      })
      .closest(".revealable-secret")!
      .getBoundingClientRect();
    const create = screen
      .getByRole("button", { name: humanText("Create vault") })
      .getBoundingClientRect();
    expect(create.top - above.bottom).toBeCloseTo(12, 0);
  });

  it("does not silently shorten a long pasted passphrase", () => {
    const onCreate = vi.fn().mockResolvedValue(undefined);
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
      />,
    );
    fireEvent.change(
      screen.getByLabelText(humanText("Whose records will you keep here?")),
      {
        target: { value: "Jamie" },
      },
    );
    const long = "a".repeat(1025);
    for (const field of screen.getAllByLabelText(humanText(/passphrase/i))) {
      fireEvent.change(field, { target: { value: long } });
      expect(field).toHaveValue(long);
    }
    expect(screen.getByRole("alert")).toHaveHumanTextContent("too long");
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeDisabled();
  });
});

describe("CreateVault passphrase help (#69)", () => {
  const allMet = { longEnough: true, notAName: true, hardToGuess: true };
  const strong = "river azimuth cobalt sparrow 934";

  function renderCreate(
    checkRules = vi.fn().mockResolvedValue(allMet),
    onCreate = vi.fn().mockResolvedValue(undefined),
  ) {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={onCreate}
        checkRules={checkRules}
      />,
    );
    return { checkRules, onCreate };
  }
  const type = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(humanText(label)), {
      target: { value },
    });
  const rule = (name: string) =>
    screen.getByText(humanText(name)).closest("li")!;
  // Lets the pause pass, then the answer arrive.
  const pause = (ms = 300) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows the rules before typing, read with the passphrase box", () => {
    renderCreate();
    for (const name of [
      "At least 15 characters",
      "Not easy to guess",
      "Not your name",
    ])
      expect(rule(name)).toHaveAttribute("data-met", "false");
    expect(
      screen.getByLabelText(humanText("Passphrase")),
    ).toHaveHumanAccessibleDescription(
      /At least 15 characters\s*, not yet Not easy to guess\s*, not yet Not your name\s*, not yet/,
    );
  });

  it("says too short while typing, before the confirmation is filled in", () => {
    renderCreate();
    type("Passphrase", "river");
    // Shown, and read with the box, but not an alert: that would interrupt a
    // screen reader at every keystroke.
    expect(screen.getByText(humanText(/too short/))).toBeVisible();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(
      screen.getByLabelText(humanText("Passphrase")),
    ).toHaveHumanAccessibleDescription(/This passphrase is too short/);
    expect(rule("At least 15 characters")).toHaveAttribute("data-met", "false");
    type("Passphrase", strong);
    expect(screen.queryByText(humanText(/too short/))).not.toBeInTheDocument();
    expect(rule("At least 15 characters")).toHaveAttribute("data-met", "true");
    expect(
      screen.getByLabelText(humanText("Passphrase")),
    ).toHaveHumanAccessibleDescription(/At least 15 characters\s*, done/);
  });

  it("asks the vault once typing pauses, about what is typed now", async () => {
    vi.useFakeTimers();
    const { checkRules } = renderCreate(
      vi.fn().mockResolvedValue({ ...allMet, notAName: false }),
    );
    type("Whose records will you keep here?", "Jamie Rivers");
    type("Passphrase", "river azimuth");
    await pause(299);
    type("Passphrase", "river azimuth cobalt jamie 934");
    await pause(299);
    expect(checkRules).not.toHaveBeenCalled();
    await pause(1);
    expect(checkRules).toHaveBeenCalledExactlyOnceWith(
      "river azimuth cobalt jamie 934",
      "Jamie Rivers",
    );
    expect(rule("Not easy to guess")).toHaveAttribute("data-met", "true");
    expect(rule("Not your name")).toHaveAttribute("data-met", "false");
    // Create would only be refused, so it waits for a passphrase that passes.
    type("Confirm passphrase", "river azimuth cobalt jamie 934");
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeDisabled();

    // A change forgets the answer until the vault answers again.
    checkRules.mockResolvedValue(allMet);
    type("Passphrase", strong);
    expect(rule("Not easy to guess")).toHaveAttribute("data-met", "false");
    type("Confirm passphrase", strong);
    await pause();
    expect(rule("Not your name")).toHaveAttribute("data-met", "true");
    expect(
      screen.getByRole("button", { name: humanText("Create vault") }),
    ).toBeEnabled();
  });

  it("says once, politely, when every rule is met", async () => {
    vi.useFakeTimers();
    renderCreate();
    const said = () =>
      screen
        .getAllByRole("status")
        .find((status) => status.closest(".passphrase-checklist"))!;
    expect(said()).toBeEmptyDOMElement();
    type("Passphrase", strong);
    expect(said()).toBeEmptyDOMElement();
    await pause();
    expect(said()).toHaveHumanTextContent(
      "Your passphrase meets all the rules.",
    );
    // Typing on, the answer is forgotten until the next pause, but what was
    // said stands: it is not said again at every pause.
    type("Passphrase", `${strong} more`);
    expect(rule("Not easy to guess")).toHaveAttribute("data-met", "false");
    expect(said()).toHaveHumanTextContent(
      "Your passphrase meets all the rules.",
    );
    // Too short again takes it back.
    type("Passphrase", "river");
    expect(said()).toBeEmptyDOMElement();
  });

  it("drops an answer about a passphrase since changed", async () => {
    vi.useFakeTimers();
    let answer: (rules: typeof allMet) => void = () => undefined;
    const checkRules = vi.fn(
      () => new Promise<typeof allMet>((resolve) => (answer = resolve)),
    );
    renderCreate(checkRules);
    type("Passphrase", "password password");
    await pause();
    expect(checkRules).toHaveBeenCalledOnce();
    type("Passphrase", strong);
    await act(async () => answer(allMet));
    expect(rule("Not easy to guess")).toHaveAttribute("data-met", "false");
  });

  it("drops stale passphrase rules when only the person's name changes", async () => {
    vi.useFakeTimers();
    let answerEarlier!: (rules: typeof allMet) => void;
    const earlier = new Promise<typeof allMet>((resolve) => {
      answerEarlier = resolve;
    });
    const checkRules = vi
      .fn()
      .mockReturnValueOnce(earlier)
      .mockResolvedValueOnce({ ...allMet, notAName: false })
      .mockResolvedValue(allMet);
    const { onCreate } = renderCreate(checkRules);
    try {
      type("Whose records will you keep here?", "FAKE First");
      type("Passphrase", strong);
      type("Confirm passphrase", strong);
      await pause();
      expect(checkRules).toHaveBeenCalledExactlyOnceWith(strong, "FAKE First");

      // The secret is unchanged; its assessment now belongs to a different
      // name. The earlier allowed result must not approve that new pairing.
      type("Whose records will you keep here?", "River");
      await act(async () => answerEarlier(allMet));
      expect(rule("Not your name")).toHaveAttribute("data-met", "false");
      await pause();
      expect(checkRules).toHaveBeenNthCalledWith(2, strong, "River");
      const create = screen.getByRole("button", {
        name: humanText("Create vault"),
      });
      expect(create).toBeDisabled();
      expect(onCreate).not.toHaveBeenCalled();

      type("Whose records will you keep here?", "FAKE Rowan");
      await pause();
      expect(checkRules).toHaveBeenNthCalledWith(3, strong, "FAKE Rowan");
      expect(rule("Not your name")).toHaveAttribute("data-met", "true");
      expect(create).toBeEnabled();
      fireEvent.click(create);
      expect(onCreate).toHaveBeenCalledExactlyOnceWith("FAKE Rowan", strong);
      expect(checkRules).toHaveBeenCalledTimes(3);
    } finally {
      await act(async () => answerEarlier(allMet));
    }
  });

  it("never asks again once Create is pressed", async () => {
    vi.useFakeTimers();
    const { checkRules, onCreate } = renderCreate();
    type("Whose records will you keep here?", "Jamie");
    type("Passphrase", strong);
    type("Confirm passphrase", strong);
    await pause();
    expect(checkRules).toHaveBeenCalledOnce();
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Create vault") }),
    );
    expect(onCreate).toHaveBeenCalledWith("Jamie", strong);
    await pause(5_000);
    expect(checkRules).toHaveBeenCalledOnce();
    // Nothing of the passphrase stays in the boxes.
    expect(screen.getByLabelText(humanText("Passphrase"))).toHaveValue("");
  });

  it("shows each box on its own, and hides both when the app is hidden", () => {
    renderCreate();
    const passphrase = screen.getByLabelText(humanText("Passphrase"));
    const confirmation = screen.getByLabelText(humanText("Confirm passphrase"));
    const show = screen.getByRole("button", {
      name: humanText("Show passphrase"),
    });
    const showConfirmation = screen.getByRole("button", {
      name: humanText("Show passphrase in Confirm passphrase"),
    });
    expect(show).toHaveAccessibleName("Show passphrase");
    fireEvent.click(show);
    expect(passphrase).toHaveAttribute("type", "text");
    expect(show).toHaveAccessibleName("Hide passphrase");
    expect(confirmation).toHaveAttribute("type", "password");
    fireEvent.click(showConfirmation);
    expect(confirmation).toHaveAttribute("type", "text");
    expect(showConfirmation).toHaveAccessibleName(
      "Hide passphrase in Confirm passphrase",
    );
    // Shown, a passphrase is not handed to the spell checker, autocorrection
    // or keyboard learning.
    for (const box of [passphrase, confirmation]) {
      expect(box).toHaveAttribute("spellcheck", "false");
      expect(box).toHaveAttribute("autocorrect", "off");
      expect(box).toHaveAttribute("autocapitalize", "off");
      expect(box).toHaveAttribute("autocomplete", "off");
    }

    const visibility = vi
      .spyOn(document, "visibilityState", "get")
      .mockReturnValue("hidden");
    try {
      fireEvent(document, new Event("visibilitychange"));
    } finally {
      visibility.mockRestore();
    }
    expect(passphrase).toHaveAttribute("type", "password");
    expect(confirmation).toHaveAttribute("type", "password");
    expect(show).toHaveAccessibleName("Show passphrase");
  });
});

describe("UnlockVault", () => {
  it.each(["\u0085", "\u200b", "\u3164"])(
    "treats invisible username %j as missing before unlock",
    (username) => {
      const onUnlock = vi.fn();
      render(
        <UnlockVault
          busy={false}
          notice=""
          autoLockMinutes={5}
          severalVaults={{}}
          onUnlock={onUnlock}
          onRecover={vi.fn()}
          restoreBridge={restoreBridge}
          onRestored={vi.fn()}
          onReset={vi.fn()}
        />,
      );
      const name = screen.getByLabelText(humanText("Vault username"));
      const passphrase = screen.getByLabelText(humanText("Passphrase"));
      fireEvent.change(name, { target: { value: username } });
      fireEvent.change(passphrase, { target: { value: "FAKE passphrase" } });
      fireEvent.click(
        screen.getByRole("button", { name: humanText("Unlock") }),
      );
      expect(
        screen.getByText(humanText("Enter your vault username.")),
      ).toBeVisible();
      expect(name).toHaveFocus();
      expect(passphrase).toHaveValue("FAKE passphrase");
      expect(onUnlock).not.toHaveBeenCalled();
    },
  );

  it("says a passphrase over the vault's byte limit cannot be right instead of sending it", () => {
    const onUnlock = vi.fn().mockResolvedValue(undefined);
    render(
      <UnlockVault
        busy={false}
        notice=""
        autoLockMinutes={5}
        onUnlock={onUnlock}
        onRecover={vi.fn()}
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onReset={vi.fn()}
      />,
    );
    // 600 characters need 1800 UTF-8 bytes, over the vault's 1024-byte limit.
    const passphrase = screen.getByLabelText(humanText("Passphrase"));
    fireEvent.change(passphrase, { target: { value: "字".repeat(600) } });

    expect(screen.getByRole("alert")).toHaveHumanTextContent(
      "longer than any vault passphrase",
    );
    const unlock = screen.getByRole("button", { name: humanText("Unlock") });
    expect(unlock).toBeDisabled();
    fireEvent.submit(unlock.closest("form")!);
    expect(onUnlock).not.toHaveBeenCalled();

    fireEvent.change(passphrase, { target: { value: "字".repeat(341) } });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(unlock).toBeEnabled();
  });

  it("shows the passphrase as text on request, keeps it out of autofill and spell checking, and hides it when the app is hidden or the passphrase is sent", () => {
    const onUnlock = vi.fn().mockResolvedValue(undefined);
    render(
      <UnlockVault
        busy={false}
        notice=""
        autoLockMinutes={5}
        onUnlock={onUnlock}
        onRecover={vi.fn()}
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onReset={vi.fn()}
      />,
    );
    const passphrase = screen.getByLabelText(humanText("Passphrase"));
    const show = screen.getByRole("button", {
      name: humanText("Show passphrase"),
    });
    expect(passphrase).toHaveAttribute("type", "password");
    expect(passphrase).toHaveAttribute("autocomplete", "current-password");
    expect(show).toHaveAccessibleName("Show passphrase");
    fireEvent.click(show);
    expect(passphrase).toHaveAttribute("type", "text");
    expect(passphrase).toHaveAttribute("autocomplete", "off");
    expect(passphrase).toHaveAttribute("spellcheck", "false");
    expect(show).toHaveAccessibleName("Hide passphrase");
    // Hidden again when the app goes to the background.
    const visibility = vi
      .spyOn(document, "visibilityState", "get")
      .mockReturnValue("hidden");
    try {
      fireEvent(document, new Event("visibilitychange"));
    } finally {
      visibility.mockRestore();
    }
    expect(passphrase).toHaveAttribute("type", "password");
    // And after it is sent.
    fireEvent.click(show);
    fireEvent.change(passphrase, {
      target: { value: "FAKE river passphrase" },
    });
    fireEvent.submit(passphrase.closest("form")!);
    expect(onUnlock).toHaveBeenCalledExactlyOnceWith("FAKE river passphrase");
    expect(passphrase).toHaveAttribute("type", "password");
    expect(passphrase).toHaveValue("");
  });

  it("puts the brand on the left, the form on the right and the language button at the window's top right", () => {
    const onUnlock = vi.fn();
    render(
      <UnlockVault
        busy={false}
        notice=""
        autoLockMinutes={5}
        onUnlock={onUnlock}
        onRecover={vi.fn()}
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onReset={vi.fn()}
      />,
    );
    const brand = document.querySelector(".unlock-brand") as HTMLElement;
    const pane = document.querySelector(".unlock-pane") as HTMLElement;
    expect(brand).toHaveHumanTextContent("myCarlos");
    // The logo is decoration (the name beside it says what it is).
    expect(brand.querySelector("img")).toHaveAttribute("alt", "");
    expect(brand.getBoundingClientRect().right).toBeLessThanOrEqual(
      pane.getBoundingClientRect().left + 1,
    );
    const language = document.querySelector<HTMLButtonElement>(
      ".native-auth-split .vault-auth > .language-corner .language-button",
    )!;
    const card = pane.querySelector(".vault-card") as HTMLElement;
    expect(language).toBeInTheDocument();
    expect(language.getBoundingClientRect().bottom).toBeLessThanOrEqual(
      card.getBoundingClientRect().top + 1,
    );
    expect(language.getBoundingClientRect().right).toBeGreaterThan(
      card.getBoundingClientRect().right - 8,
    );
  });

  it("keeps its status line on the page, so that a new message is read out", () => {
    const props = {
      busy: false,
      autoLockMinutes: 5,
      onUnlock: vi.fn(),
      onRecover: vi.fn(),
      restoreBridge,
      onRestored: vi.fn(),
      onReset: vi.fn(),
    };
    const { rerender } = render(<UnlockVault {...props} notice="" />);
    // The Unlock form's; the other is under "Forgot your passphrase?".
    const status = screen.getAllByRole("status")[0];
    expect(status).toBeEmptyDOMElement();
    expect(
      screen.getByLabelText(humanText("Passphrase")),
    ).toHaveHumanAccessibleDescription("0 character passphrase");

    rerender(<UnlockVault {...props} notice="FAKE wrong passphrase." />);
    expect(screen.getAllByRole("status")[0]).toBe(status);
    expect(status).toHaveHumanTextContent("FAKE wrong passphrase.");
  });

  it("reads the message it opens with as the focused field's description", () => {
    render(
      <UnlockVault
        busy={false}
        notice="Vault locked."
        autoLockMinutes={5}
        onUnlock={vi.fn()}
        onRecover={vi.fn()}
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onReset={vi.fn()}
      />,
    );
    const passphrase = screen.getByLabelText(humanText("Passphrase"));
    expect(passphrase).toHaveFocus();
    expect(passphrase).toHaveHumanAccessibleDescription(
      "0 character passphrase Vault locked.",
    );
  });

  it("opens with the recovery key and a new passphrase, and answers there", () => {
    const onRecover = vi.fn().mockResolvedValue(undefined);
    const props = {
      busy: false,
      autoLockMinutes: 5,
      onUnlock: vi.fn(),
      onRecover,
      onReset: vi.fn(),
      restoreBridge,
      onRestored: vi.fn(),
    };
    const { rerender } = render(<UnlockVault {...props} notice="" />);
    fireEvent.change(screen.getByLabelText(humanText("Recovery key")), {
      target: { value: "abcd efgh jkmn pqrs tvwx yz01 2345" },
    });
    const replacement = screen.getByLabelText(humanText("New passphrase"));
    expect(replacement).toHaveHumanAccessibleDescription(
      /^0 character passphrase Use at least 15 characters\./,
    );
    fireEvent.change(replacement, {
      target: { value: "lantern-orbit-willow-cascade-572" },
    });
    const open = screen.getByRole("button", {
      name: humanText("Open with recovery key"),
    });
    expect(open).toBeDisabled();
    fireEvent.change(
      screen.getByLabelText(humanText("Confirm new passphrase")),
      {
        target: { value: "lantern-orbit-willow-cascade-572" },
      },
    );
    expect(open).toBeEnabled();
    fireEvent.click(open);
    // No vault username is asked on this screen, so none is sent (#489).
    expect(onRecover).toHaveBeenCalledWith(
      "abcd efgh jkmn pqrs tvwx yz01 2345",
      "lantern-orbit-willow-cascade-572",
      undefined,
    );

    // Its answer is next to the recovery key, not by Unlock.
    rerender(<UnlockVault {...props} notice="FAKE wrong recovery key." />);
    const [unlockStatus, forgotStatus] = screen.getAllByRole("status");
    expect(unlockStatus).toBeEmptyDOMElement();
    expect(forgotStatus).toHaveHumanTextContent("FAKE wrong recovery key.");
    expect(
      screen.getByLabelText(humanText("Passphrase")),
    ).toHaveHumanAccessibleDescription("0 character passphrase");
    // The key is kept, so that a typo in it can be corrected.
    expect(screen.getByLabelText(humanText("Recovery key"))).toHaveValue(
      "abcd efgh jkmn pqrs tvwx yz01 2345",
    );
  });

  it("hides the recovery key as typed, and clears it when the app is hidden", () => {
    render(
      <UnlockVault
        busy={false}
        notice=""
        autoLockMinutes={5}
        onUnlock={vi.fn()}
        onRecover={vi.fn()}
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onReset={vi.fn()}
      />,
    );
    const field = screen.getByLabelText(humanText("Recovery key"));
    expect(field).toHaveAttribute("type", "password");
    fireEvent.change(field, { target: { value: "ABCD-EFGH" } });
    const show = screen.getByRole("button", {
      name: humanText("Show recovery key"),
    });
    expect(show).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(show);
    expect(field).toHaveAttribute("type", "text");
    expect(show).toHaveAttribute("aria-pressed", "true");

    const visibility = vi
      .spyOn(document, "visibilityState", "get")
      .mockReturnValue("hidden");
    try {
      fireEvent(document, new Event("visibilitychange"));
    } finally {
      visibility.mockRestore();
    }
    expect(field).toHaveValue("");
    expect(field).toHaveAttribute("type", "password");
  });
});

describe("ResetConfirmation", () => {
  it("says what setting the vault aside does in plain words before the typed check (#69)", () => {
    const onReset = vi.fn().mockResolvedValue(undefined);
    render(
      <ResetConfirmation
        busy={false}
        actionLabel="Set vault aside"
        onReset={onReset}
      />,
    );
    const plainly = screen.getByText(
      humanText(/Setting the vault aside takes all your documents/),
    );
    const typed = screen.getByLabelText(humanText("Type RESET MYCARLOS VAULT"));
    expect(plainly).toHaveHumanTextContent(
      "its original passphrase or matching recovery key",
    );
    expect(plainly).toHaveHumanTextContent(
      "Starting a new vault does not change those credentials",
    );
    expect(plainly).not.toHaveHumanTextContent(
      "credentials for a new vault do not open it",
    );
    // The sentence comes first, so it is read before the box.
    expect(
      plainly.compareDocumentPosition(typed) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    const erase = screen.getByRole("button", {
      name: humanText("Set vault aside"),
    });
    expect(erase).toBeDisabled();
    fireEvent.change(typed, { target: { value: "RESET MYCARLOS VAULT" } });
    fireEvent.click(erase);
    expect(onReset).toHaveBeenCalledWith("RESET MYCARLOS VAULT");
  });
});

for (const locale of LOCALES) {
  it(`keeps reset consent disabled for wrong or stale language text in ${locale}`, () => {
    setLocaleOverride(locale);
    const onReset = vi.fn().mockResolvedValue(undefined);
    render(
      <ResetConfirmation
        busy={false}
        actionLabel="FAKE action"
        onReset={onReset}
      />,
    );
    const field = screen.getByRole("textbox");
    const action = screen.getByRole("button", {
      name: humanText("FAKE action"),
    });
    const phrase = translate(locale, "native.reset.phrase");
    expect(
      screen.getByLabelText(
        humanText(translate(locale, "reset.type", { phrase })),
      ),
    ).toBe(field);
    fireEvent.change(field, { target: { value: phrase.toLowerCase() } });
    expect(action).toBeDisabled();
    fireEvent.change(field, { target: { value: " " + phrase } });
    expect(action).toBeDisabled();
    fireEvent.change(field, { target: { value: phrase.normalize("NFD") } });
    expect(action).toBeEnabled();
    fireEvent.click(action);
    expect(onReset).toHaveBeenCalledTimes(1);
    expect(onReset).toHaveBeenCalledWith(phrase.normalize("NFD"));
    const next = locale === "en" ? "fr" : "en";
    act(() => setLocaleOverride(next));
    expect(screen.getByRole("textbox")).toBe(field);
    expect(field).toHaveValue(phrase.normalize("NFD"));
    expect(action).toBeDisabled();
    fireEvent.click(action);
    expect(onReset).toHaveBeenCalledTimes(1);
  });
}

// iOS and Android take the app switcher's picture BEFORE the page is reported hidden
// (visibilitychange), so a secret shown as text has to go back to dots on blur, pagehide and
// freeze too (review of #489, agent 1). Typed text stays: switching to another window to copy a
// key must not lose it.
describe("a shown secret goes back to dots before the app switcher's picture", () => {
  const goesAway: [string, () => void][] = [
    ["blur", () => fireEvent(window, new Event("blur"))],
    ["pagehide", () => fireEvent(window, new Event("pagehide"))],
    ["freeze", () => fireEvent(document, new Event("freeze"))],
  ];
  const unlockProps = {
    busy: false,
    notice: "",
    autoLockMinutes: 5,
    onUnlock: vi.fn().mockResolvedValue(undefined),
    onRecover: vi.fn(),
    restoreBridge,
    onRestored: vi.fn(),
    onReset: vi.fn(),
  };

  it("stays shown when only the focus moves inside the page (pressing Show blurs the box, not the window)", () => {
    render(<UnlockVault {...unlockProps} />);
    const box = screen.getByLabelText(humanText("Passphrase"));
    const show = screen.getByRole("button", {
      name: humanText("Show passphrase"),
    });
    box.focus();
    fireEvent.click(show);
    expect(box).toHaveAttribute("type", "text");
    // The box loses the focus to the button, and the page's other elements blur and focus: none
    // of that reaches the window's own blur, which is what hides.
    fireEvent.blur(box);
    fireEvent.focusOut(box);
    show.focus();
    fireEvent.blur(show);
    expect(box).toHaveAttribute("type", "text");
  });

  it("on the set-up screen, moving the focus from one shown box to the other, by Tab too, hides neither", async () => {
    render(
      <CreateVault
        busy={false}
        notice=""
        restoreBridge={restoreBridge}
        onRestored={vi.fn()}
        onCreate={vi.fn().mockResolvedValue(undefined)}
        checkRules={vi.fn().mockResolvedValue({
          longEnough: true,
          notAName: true,
          hardToGuess: true,
        })}
      />,
    );
    const user = userEvent.setup();
    const passphrase = screen.getByLabelText(humanText("Passphrase"));
    const confirmation = screen.getByLabelText(humanText("Confirm passphrase"));
    await user.click(
      screen.getByRole("button", { name: humanText("Show passphrase") }),
    );
    await user.click(
      screen.getByRole("button", {
        name: humanText("Show passphrase in Confirm passphrase"),
      }),
    );
    expect(passphrase).toHaveAttribute("type", "text");
    expect(confirmation).toHaveAttribute("type", "text");
    // Click into the passphrase, then the confirmation, then Tab on: the focus leaves each box.
    await user.click(passphrase);
    await user.click(confirmation);
    await user.tab();
    await user.tab({ shift: true });
    expect(passphrase).toHaveAttribute("type", "text");
    expect(confirmation).toHaveAttribute("type", "text");
  });

  it.each(goesAway)(
    "on %s: the set-up screen's two boxes, the unlock box and the recovery key",
    (_event, leave) => {
      const { unmount } = render(
        <CreateVault
          busy={false}
          notice=""
          restoreBridge={restoreBridge}
          onRestored={vi.fn()}
          onCreate={vi.fn().mockResolvedValue(undefined)}
          checkRules={vi.fn().mockResolvedValue({
            longEnough: true,
            notAName: true,
            hardToGuess: true,
          })}
        />,
      );
      const passphrase = screen.getByLabelText(humanText("Passphrase"));
      const confirmation = screen.getByLabelText(
        humanText("Confirm passphrase"),
      );
      fireEvent.change(passphrase, { target: { value: "FAKE river 934" } });
      fireEvent.click(
        screen.getByRole("button", { name: humanText("Show passphrase") }),
      );
      fireEvent.click(
        screen.getByRole("button", {
          name: humanText("Show passphrase in Confirm passphrase"),
        }),
      );
      expect(passphrase).toHaveAttribute("type", "text");
      expect(confirmation).toHaveAttribute("type", "text");
      act(leave);
      expect(passphrase).toHaveAttribute("type", "password");
      expect(confirmation).toHaveAttribute("type", "password");
      // What was typed stays.
      expect(passphrase).toHaveValue("FAKE river 934");
      unmount();

      render(<UnlockVault {...unlockProps} />);
      const unlockBox = screen.getByLabelText(humanText("Passphrase"));
      fireEvent.change(unlockBox, { target: { value: "FAKE river 934" } });
      fireEvent.click(
        screen.getByRole("button", { name: humanText("Show passphrase") }),
      );
      expect(unlockBox).toHaveAttribute("type", "text");
      const key = screen.getByLabelText(humanText("Recovery key"));
      fireEvent.change(key, { target: { value: "ABCD-EFGH" } });
      fireEvent.click(
        screen.getByRole("button", { name: humanText("Show recovery key") }),
      );
      expect(key).toHaveAttribute("type", "text");
      act(leave);
      expect(unlockBox).toHaveAttribute("type", "password");
      expect(key).toHaveAttribute("type", "password");
      // Only what is shown is hidden: neither box is cleared.
      expect(unlockBox).toHaveValue("FAKE river 934");
      expect(key).toHaveValue("ABCD-EFGH");
    },
  );
});
