import {
  act,
  cleanup,
  render,
  renderHook,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
import type { PassphraseRules } from "../vault";
import {
  MIN_PASSPHRASE_CHARS,
  PassphraseChecklist,
  RULES_CHECK_DELAY_MS,
  tooShortPassphrase,
  useNewPassphraseRules,
} from "./PassphraseChecklist";

// The rules for a new passphrase, ticking themselves as they are met (#69), and the vault's answers
// about what is being typed. Every passphrase and name here is FAKE.
type Key = Parameters<typeof translate>[1];
const text = (key: Key, args?: Record<string, string | number>) =>
  translate("en", key, args);

const MET: PassphraseRules = {
  longEnough: true,
  notAName: true,
  hardToGuess: true,
};
const LONG = "FAKE long enough passphrase";

describe("how long a passphrase must be", () => {
  it("counts characters as people see them, after normalizing, not UTF-16 units", () => {
    expect(MIN_PASSPHRASE_CHARS).toBe(15);
    expect(tooShortPassphrase("x".repeat(14))).toBe(true);
    expect(tooShortPassphrase("x".repeat(15))).toBe(false);
    // 15 emoji are 30 UTF-16 units, and 14 are 28: it is the characters that count.
    expect(tooShortPassphrase("\u{1F600}".repeat(14))).toBe(true);
    expect(tooShortPassphrase("\u{1F600}".repeat(15))).toBe(false);
    // "e" with a combining accent is one character once normalized, as typed from any keyboard.
    expect(tooShortPassphrase("é".repeat(14))).toBe(true);
    expect(tooShortPassphrase("é".repeat(15))).toBe(false);
    expect(tooShortPassphrase("")).toBe(true);
  });
});

describe("the checklist of rules", () => {
  afterEach(cleanup);

  const ruleItem = (key: Key, args?: Record<string, string | number>) =>
    screen.getByText(text(key, args), { exact: false }).closest("li")!;

  it("shows the three rules, none met, before anything is typed", () => {
    render(<PassphraseChecklist id="rules" passphrase="" rules={null} />);
    expect(screen.getByText(text("checklist.heading"))).toBeVisible();
    for (const li of [
      ruleItem("checklist.length", { min: 15 }),
      ruleItem("checklist.hardToGuess"),
      ruleItem("checklist.notAName"),
    ]) {
      expect(li).toHaveAttribute("data-met", "false");
      expect(li).toHaveTextContent(text("checklist.notYet"));
    }
    expect(screen.getByText(text("checklist.spaces"))).toBeVisible();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("ticks the length rule by itself and leaves the vault's two rules until it answers", () => {
    render(<PassphraseChecklist id="rules" passphrase={LONG} rules={null} />);
    const length = ruleItem("checklist.length", { min: 15 });
    expect(length).toHaveAttribute("data-met", "true");
    expect(length).toHaveTextContent(text("checklist.done"));
    expect(ruleItem("checklist.hardToGuess")).toHaveAttribute(
      "data-met",
      "false",
    );
    expect(ruleItem("checklist.notAName")).toHaveAttribute("data-met", "false");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("ticks each of the vault's rules as it says it is met", () => {
    render(
      <PassphraseChecklist
        id="rules"
        passphrase={LONG}
        rules={{ longEnough: true, notAName: true, hardToGuess: false }}
      />,
    );
    expect(ruleItem("checklist.notAName")).toHaveAttribute("data-met", "true");
    expect(ruleItem("checklist.hardToGuess")).toHaveAttribute(
      "data-met",
      "false",
    );
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("says that every rule is met, once they all are", () => {
    render(<PassphraseChecklist id="rules" passphrase={LONG} rules={MET} />);
    expect(screen.getByRole("status")).toHaveTextContent(
      text("checklist.allMet"),
    );
  });

  it("does not say it while the passphrase is too short, whatever the vault says", () => {
    render(
      <PassphraseChecklist id="rules" passphrase="FAKE short" rules={MET} />,
    );
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("takes it back when the passphrase becomes too short or a rule fails, and says it again when met", () => {
    const view = render(
      <PassphraseChecklist id="rules" passphrase={LONG} rules={MET} />,
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      text("checklist.allMet"),
    );
    view.rerender(
      <PassphraseChecklist id="rules" passphrase="FAKE short" rules={MET} />,
    );
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    view.rerender(
      <PassphraseChecklist id="rules" passphrase={LONG} rules={MET} />,
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      text("checklist.allMet"),
    );
    view.rerender(
      <PassphraseChecklist
        id="rules"
        passphrase={LONG}
        rules={{ ...MET, hardToGuess: false }}
      />,
    );
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("keeps saying it while the vault has not yet answered about a longer passphrase", () => {
    // Typing on, with the answer for the last pause not back yet (null): once said, it is only
    // taken back by a rule known to fail or by a passphrase that is too short.
    const view = render(
      <PassphraseChecklist id="rules" passphrase={LONG} rules={MET} />,
    );
    view.rerender(
      <PassphraseChecklist
        id="rules"
        passphrase={LONG + " more"}
        rules={null}
      />,
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      text("checklist.allMet"),
    );
  });

  it("carries its id, for the field that points at it", () => {
    const { container } = render(
      <PassphraseChecklist id="FAKE-rules-id" passphrase="" rules={null} />,
    );
    expect(container.querySelector("#FAKE-rules-id")).not.toBeNull();
  });
});

describe("asking the vault which rules a new passphrase meets", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const settle = async () => {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RULES_CHECK_DELAY_MS);
    });
  };

  it("asks once typing pauses, with the passphrase and the name, and not before", async () => {
    const check = vi.fn(async () => MET);
    const { result } = renderHook(() =>
      useNewPassphraseRules(check, LONG, "FAKE Avery", false),
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RULES_CHECK_DELAY_MS - 1);
    });
    expect(check).not.toHaveBeenCalled();
    expect(result.current.rules).toBeNull();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1);
    });
    expect(check).toHaveBeenCalledExactlyOnceWith(LONG, "FAKE Avery");
    expect(result.current.rules).toEqual(MET);
  });

  it("asks only about what is typed now: a pause that typing interrupts is never asked", async () => {
    const check = vi.fn(async () => MET);
    const { rerender } = renderHook(
      ({ passphrase }) =>
        useNewPassphraseRules(check, passphrase, "FAKE Avery", false),
      { initialProps: { passphrase: "FAKE first try" } },
    );
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RULES_CHECK_DELAY_MS - 50);
    });
    rerender({ passphrase: "FAKE second try" });
    await settle();
    expect(check).toHaveBeenCalledExactlyOnceWith(
      "FAKE second try",
      "FAKE Avery",
    );
  });

  it("drops an answer that arrives after the passphrase changed", async () => {
    let answer!: (rules: PassphraseRules) => void;
    const check = vi.fn(
      () => new Promise<PassphraseRules>((resolve) => (answer = resolve)),
    );
    const { result, rerender } = renderHook(
      ({ passphrase }) =>
        useNewPassphraseRules(check, passphrase, "FAKE Avery", false),
      { initialProps: { passphrase: "FAKE first try" } },
    );
    await settle();
    rerender({ passphrase: "FAKE second try" });
    await act(async () => {
      answer(MET);
    });
    expect(result.current.rules).toBeNull();
  });

  it("does not ask while paused, with nothing typed, or with no checker", async () => {
    const check = vi.fn(async () => MET);
    renderHook(() => useNewPassphraseRules(check, LONG, "FAKE Avery", true));
    renderHook(() => useNewPassphraseRules(check, "", "FAKE Avery", false));
    const none = renderHook(() =>
      useNewPassphraseRules(undefined, LONG, "FAKE Avery", false),
    );
    await settle();
    expect(check).not.toHaveBeenCalled();
    expect(none.result.current.rules).toBeNull();
  });

  it("leaves the rules unknown when the vault cannot answer", async () => {
    const check = vi.fn(async () => {
      throw new Error("FAKE vault busy");
    });
    const { result } = renderHook(() =>
      useNewPassphraseRules(check, LONG, "FAKE Avery", false),
    );
    await settle();
    expect(check).toHaveBeenCalledOnce();
    expect(result.current.rules).toBeNull();
  });

  it("forgets an answer on request, so that it is only ever about what is typed now", async () => {
    const check = vi.fn(async () => MET);
    const { result } = renderHook(() =>
      useNewPassphraseRules(check, LONG, "FAKE Avery", false),
    );
    await settle();
    expect(result.current.rules).toEqual(MET);
    act(() => result.current.forget());
    expect(result.current.rules).toBeNull();
  });
});
