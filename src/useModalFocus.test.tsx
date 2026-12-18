import { cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "vitest/browser";
import { useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useModalFocus } from "./useModalFocus";

function Dialog({ close }: { close: () => void }) {
  const ref = useRef<HTMLElement>(null);
  useModalFocus(true, ref, close);
  return (
    <section ref={ref} role="dialog" aria-modal="true" aria-label="Example">
      <h2>Instructions</h2>
      <p>Read this first.</p>
      <button hidden>Hidden</button>
      <button style={{ display: "none" }}>Not displayed</button>
      <div inert>
        <button>Inert</button>
      </div>
      <button disabled>Disabled</button>
      <details>
        <summary>More instructions</summary>
        <input aria-label="Closed detail" />
      </details>
      <textarea aria-label="Notes" />
      <label>
        <input type="radio" name="choice" defaultChecked />
        One
      </label>
      <label>
        <input type="radio" name="choice" />
        Two
      </label>
      <a href="#help">Help</a>
    </section>
  );
}
function Fixture() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>Open</button>
      {open && <Dialog close={() => setOpen(false)} />}
    </>
  );
}

function BoundaryDialog({
  radiosFirst,
  checked = true,
}: {
  radiosFirst: boolean;
  checked?: boolean;
}) {
  const ref = useRef<HTMLElement>(null);
  useModalFocus(true, ref, () => {});
  const radios = (
    <>
      <label>
        <input type="radio" name="edge" />
        First choice
      </label>
      <label>
        <input type="radio" name="edge" defaultChecked={checked} />
        Selected choice
      </label>
      <label>
        <input type="radio" name="edge" />
        Last choice
      </label>
    </>
  );
  return (
    <section ref={ref} role="dialog" aria-label="Radio boundary">
      {radiosFirst && radios}
      <button>Action</button>
      {!radiosFirst && radios}
    </section>
  );
}

function InterleavedRadioDialog({
  checked,
}: {
  checked: "first" | "last" | false;
}) {
  const ref = useRef<HTMLElement>(null);
  useModalFocus(true, ref, () => {});
  return (
    <section ref={ref} role="dialog" aria-label="Interleaved radios">
      <label>
        <input
          type="radio"
          name="interleaved"
          defaultChecked={checked === "first"}
        />
        Before action
      </label>
      <button>Intervening action</button>
      <label>
        <input
          type="radio"
          name="interleaved"
          defaultChecked={checked === "last"}
        />
        After action
      </label>
    </section>
  );
}

function InitialFocusDialog({ disabled }: { disabled: boolean }) {
  const ref = useRef<HTMLElement>(null);
  const requested = useRef<HTMLInputElement>(null);
  useModalFocus(true, ref, () => {}, requested);
  return (
    <section ref={ref} role="dialog" aria-label="Initial focus">
      <input
        ref={requested}
        aria-label="Name"
        disabled={disabled}
        tabIndex={-1}
      />
      <button>Close</button>
    </section>
  );
}

function NamedDialog({ name, close }: { name: string; close: () => void }) {
  const ref = useRef<HTMLElement>(null);
  useModalFocus(true, ref, close);
  return (
    <section ref={ref} role="dialog" aria-modal="true" aria-label={name}>
      <input aria-label={`${name} box`} />
      <button>{`${name} button`}</button>
    </section>
  );
}

/** A reader-like dialog where the app puts the focus on things Tab does not
 * stop at: a heading, marked words in a text, a note after the last control. */
function ScriptFocusDialog() {
  const ref = useRef<HTMLElement>(null);
  useModalFocus(true, ref, () => {});
  return (
    <section ref={ref} role="dialog" aria-modal="true" aria-label="Reader">
      <button>Close</button>
      <h2 tabIndex={-1}>Heading</h2>
      <button>Before</button>
      <p>
        FAKE text with <mark tabIndex={-1}>marked words</mark> in it.
      </p>
      <label>
        <input type="radio" name="kind" />
        Plain
      </label>
      <label>
        <input type="radio" name="kind" defaultChecked />
        Chosen
      </label>
      <button>After</button>
      <p tabIndex={-1}>Note after the last control</p>
    </section>
  );
}

describe("modal keyboard focus", () => {
  it.each(["first", "last"] as const)(
    "keeps a button between radio members reachable with %s selected",
    async (checked) => {
      const user = userEvent.setup();
      render(<InterleavedRadioDialog checked={checked} />);
      const action = screen.getByRole("button", { name: "Intervening action" });
      const selected = screen.getByLabelText(
        checked === "first" ? "Before action" : "After action",
      );
      expect(checked === "first" ? selected : action).toHaveFocus();
      selected.focus();
      await user.tab();
      expect(action).toHaveFocus();
      await user.tab();
      expect(selected).toHaveFocus();
      await user.tab({ shift: true });
      expect(action).toHaveFocus();
      await user.tab({ shift: true });
      expect(selected).toHaveFocus();
    },
  );

  it("goes on from words the app put the focus on, not back to the first control", async () => {
    const user = userEvent.setup();
    render(<ScriptFocusDialog />);
    const marked = screen.getByText("marked words");
    // As Show me in the document does: the marked words take the focus.
    marked.focus();
    await user.tab();
    // The next stop after them: the radio group's chosen member.
    expect(screen.getByLabelText("Chosen")).toHaveFocus();
    marked.focus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "Before" })).toHaveFocus();
  });

  it("goes on from a heading the app put the focus on, both ways", async () => {
    const user = userEvent.setup();
    render(<ScriptFocusDialog />);
    const heading = screen.getByRole("heading", { name: "Heading" });
    heading.focus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Before" })).toHaveFocus();
    heading.focus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
  });

  it("wraps from after the last control, and from the dialog itself as before", async () => {
    const user = userEvent.setup();
    render(<ScriptFocusDialog />);
    const note = screen.getByText("Note after the last control");
    note.focus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    note.focus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "After" })).toHaveFocus();
    // The dialog itself (where the focus goes when no control can take it):
    // Tab enters at the first control, Shift+Tab at the last.
    const dialog = screen.getByRole("dialog", { name: "Reader" });
    dialog.tabIndex = -1;
    dialog.focus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    dialog.focus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "After" })).toHaveFocus();
  });

  it("lets only the top dialog answer Escape and Tab, then gives the focus back below (#68)", async () => {
    const closeBelow = vi.fn();
    const closeTop = vi.fn();
    const Stacked = ({ top }: { top: boolean }) => (
      <>
        <NamedDialog name="Below" close={closeBelow} />
        {top && <NamedDialog name="Top" close={closeTop} />}
      </>
    );
    const { rerender } = render(<Stacked top={false} />);
    const belowBox = screen.getByRole("textbox", { name: "Below box" });
    expect(belowBox).toHaveFocus();
    await userEvent.keyboard("typed");

    rerender(<Stacked top />);
    expect(screen.getByRole("textbox", { name: "Top box" })).toHaveFocus();
    // Tab stays in the top dialog: the one below does not pull it in.
    await userEvent.keyboard("{Tab}");
    expect(screen.getByRole("button", { name: "Top button" })).toHaveFocus();
    await userEvent.keyboard("{Tab}");
    expect(screen.getByRole("textbox", { name: "Top box" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(closeTop).toHaveBeenCalledOnce();
    expect(closeBelow).not.toHaveBeenCalled();

    rerender(<Stacked top={false} />);
    expect(belowBox).toHaveFocus();
    expect(belowBox).toHaveValue("typed");
    await userEvent.keyboard("{Escape}");
    expect(closeBelow).toHaveBeenCalledOnce();
  });

  it("keeps an intervening button reachable when no radio is selected", async () => {
    const user = userEvent.setup();
    render(<InterleavedRadioDialog checked={false} />);
    const action = screen.getByRole("button", { name: "Intervening action" });
    const first = screen.getByLabelText("Before action");
    const last = screen.getByLabelText("After action");
    first.focus();
    await user.tab();
    expect(action).toHaveFocus();
    last.focus();
    await user.tab({ shift: true });
    expect(action).toHaveFocus();
  });

  function SplitGroupPage({ inert }: { inert: boolean }) {
    return (
      <>
        <div inert={inert}>
          <button>Outside before</button>
        </div>
        <InterleavedRadioDialog checked={false} />
        <div inert={inert}>
          <button>Outside after</button>
        </div>
      </>
    );
  }

  // Chromium's order through a group with nothing selected depends on
  // which member had the focus: after one end, Tab from the control between
  // them skips the other end and leaves the dialog. With the page behind
  // inert, as in the library, the focus goes to nothing instead.
  it.each([
    [false, "Tab"],
    [true, "Tab"],
    [false, "Shift+Tab"],
    [true, "Shift+Tab"],
  ] as const)(
    "brings the focus back from an unselected split radio group, page behind inert: %s, %s",
    async (inert, key) => {
      const user = userEvent.setup();
      render(<SplitGroupPage inert={inert} />);
      const backward = key === "Shift+Tab";
      const start = screen.getByLabelText(
        backward ? "After action" : "Before action",
      );
      const end = screen.getByLabelText(
        backward ? "Before action" : "After action",
      );
      start.focus();
      await user.tab({ shift: backward });
      expect(
        screen.getByRole("button", { name: "Intervening action" }),
      ).toHaveFocus();
      await user.tab({ shift: backward });
      // Back at the far end, as a wrap would: never on the outside.
      await vi.waitFor(() => expect(start).toHaveFocus());
      expect(end).not.toHaveFocus();
    },
  );

  it("does not pull back a later focus outside that no Tab made", async () => {
    const user = userEvent.setup();
    render(<SplitGroupPage inert={false} />);
    screen.getByLabelText("Before action").focus();
    await user.tab();
    const outside = screen.getByRole("button", { name: "Outside after" });
    outside.focus();
    // Past the timer that ends a Tab's watch.
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(outside).toHaveFocus();
  });

  it.each([true, false])(
    "wraps unselected contiguous radio groups, radios first: %s",
    async (radiosFirst) => {
      const user = userEvent.setup();
      render(<BoundaryDialog radiosFirst={radiosFirst} checked={false} />);
      const action = screen.getByRole("button", { name: "Action" });
      screen.getByLabelText("First choice").focus();
      await user.tab();
      expect(action).toHaveFocus();
      screen.getByLabelText("Last choice").focus();
      await user.tab({ shift: true });
      expect(action).toHaveFocus();
    },
  );

  it("falls back inside the dialog when its explicit initial control is disabled", () => {
    render(<InitialFocusDialog disabled />);
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
  });

  it("allows an available explicit initial target outside the Tab sequence", () => {
    render(<InitialFocusDialog disabled={false} />);
    expect(screen.getByLabelText("Name")).toHaveFocus();
  });

  it.each([true, false])(
    "wraps at a checked radio group boundary, radios first: %s",
    async (radiosFirst) => {
      const user = userEvent.setup();
      render(<BoundaryDialog radiosFirst={radiosFirst} />);
      const selected = screen.getByLabelText("Selected choice");
      const action = screen.getByRole("button", { name: "Action" });
      expect(radiosFirst ? selected : action).toHaveFocus();
      selected.focus();
      await user.tab({ shift: radiosFirst });
      expect(action).toHaveFocus();
      await user.tab({ shift: !radiosFirst });
      expect(selected).toHaveFocus();
    },
  );

  it("skips static text and unavailable content, includes all control types, wraps both ways and restores the opener", async () => {
    const user = userEvent.setup();
    render(<Fixture />);
    const opener = screen.getByRole("button", { name: "Open" });
    await user.click(opener);
    // Text is not a Tab stop: the first control takes the first focus.
    const summary = screen.getByText("More instructions");
    expect(summary).toHaveFocus();
    await user.tab();
    expect(screen.getByLabelText("Notes")).toHaveFocus();
    await user.tab();
    expect(screen.getByLabelText("One")).toHaveFocus();
    await user.tab();
    expect(screen.getByRole("link")).toHaveFocus();
    await user.tab();
    expect(summary).toHaveFocus();
    await user.tab({ shift: true });
    expect(screen.getByRole("link")).toHaveFocus();
    opener.focus();
    await user.tab();
    expect(summary).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(opener).toHaveFocus();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("wraps backwards to the summary when a closed section ends the dialog (#70)", async () => {
    // The reader ends with a closed "Text on this page", whose text is itself a Tab stop.
    function EndsClosed() {
      const ref = useRef<HTMLElement>(null);
      useModalFocus(true, ref, () => {});
      return (
        <section ref={ref} role="dialog" aria-modal="true" aria-label="Reader">
          <input aria-label="Page" />
          <button>Close</button>
          <details>
            <summary>Text on this page</summary>
            <div tabIndex={0}>The text</div>
          </details>
        </section>
      );
    }
    const user = userEvent.setup();
    render(<EndsClosed />);
    const page = screen.getByLabelText("Page");
    const summary = screen.getByText("Text on this page");
    expect(page).toHaveFocus();
    await user.tab({ shift: true });
    expect(summary).toHaveFocus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    summary.focus();
    await user.tab();
    expect(page).toHaveFocus();
  });

  it("preserves reverse traversal through a radio group with no selection", async () => {
    const user = userEvent.setup();
    render(<Fixture />);
    await user.click(screen.getByRole("button", { name: "Open" }));
    (screen.getByLabelText("One") as HTMLInputElement).checked = false;
    screen.getByRole("link").focus();
    await user.tab({ shift: true });
    expect(screen.getByLabelText("Two")).toHaveFocus();
    await user.tab({ shift: true });
    expect(screen.getByLabelText("Notes")).toHaveFocus();
  });

  it("keeps a focus target when every dialog control becomes unavailable", async () => {
    const user = userEvent.setup();
    render(<Fixture />);
    await user.click(screen.getByRole("button", { name: "Open" }));
    const dialog = screen.getByRole("dialog");
    for (const child of dialog.children) (child as HTMLElement).hidden = true;
    await user.tab();
    expect(dialog).toHaveFocus();
    await user.tab({ shift: true });
    expect(dialog).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

// useModalFocus.ts l.108, l.94 and l.135, which the cases above do not reach directly: a dialog
// that opens with nothing in it to focus (a notice with no control), the hook running before its
// dialog element is there at all, and Escape pressed to cancel an input method's candidate.
describe("useModalFocus, edges", () => {
  let opener: HTMLButtonElement;
  beforeEach(() => {
    opener = document.createElement("button");
    opener.textContent = "Opener";
    document.body.append(opener);
    opener.focus();
  });
  afterEach(() => {
    cleanup();
    opener.remove();
  });

  function Notice({ close = () => {} }: { close?: () => void }) {
    const ref = useRef<HTMLElement>(null);
    useModalFocus(true, ref, close);
    return (
      <section ref={ref} role="dialog" aria-modal="true" aria-label="Notice">
        <p>FAKE: the vault was backed up.</p>
      </section>
    );
  }

  it("puts the focus on a dialog that opens with no control, and gives it back", () => {
    const { unmount } = render(<Notice />);
    const dialog = screen.getByRole("dialog", { name: "Notice" });
    expect(dialog).toHaveFocus();
    expect(dialog).toHaveAttribute("tabindex", "-1");
    unmount();
    expect(opener).toHaveFocus();
  });

  it("neither throws nor moves the focus when its dialog element is not there", () => {
    function Unattached() {
      const ref = useRef<HTMLElement>(null);
      useModalFocus(true, ref, () => {});
      return <p>FAKE: no dialog element.</p>;
    }
    render(<Unattached />);
    expect(screen.getByText("FAKE: no dialog element.")).toBeVisible();
    expect(opener).toHaveFocus();
  });

  it.each([
    ["composition", { isComposing: true }],
    ["composition compatibility", { keyCode: 229 }],
  ] as const)(
    "leaves an Escape during %s input to the input method, and closes on the next",
    (_kind, flags) => {
      const close = vi.fn();
      render(<Notice close={close} />);
      const escape = (init: KeyboardEventInit) => {
        const event = new KeyboardEvent("keydown", {
          key: "Escape",
          bubbles: true,
          cancelable: true,
          ...init,
        });
        window.dispatchEvent(event);
        return event;
      };
      const composing = escape(flags);
      expect(close).not.toHaveBeenCalled();
      expect(composing.defaultPrevented).toBe(false);
      const plain = escape({});
      expect(close).toHaveBeenCalledOnce();
      expect(plain.defaultPrevented).toBe(true);
    },
  );
});
