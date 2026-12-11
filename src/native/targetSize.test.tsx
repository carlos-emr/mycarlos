import { humanText } from "../test/humanText";
import { addMenuItemNow, toolbarMenuItemNow } from "../test/menus";
import {
  within,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import type { CSSProperties, ReactNode } from "react";
import { page } from "vitest/browser";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { VaultBridge, VaultSnapshot } from "../vault";
import { VaultLibrary } from "./VaultLibrary";

// One fake native runtime: stamp and clone when data is captured, before delivery.
let snapshotSequence = 1;
function captureSnapshot(snapshot: VaultSnapshot): VaultSnapshot {
  return {
    ...structuredClone(snapshot),
    capture: {
      epoch: "00000000-0000-4000-8000-000000000185",
      sequence: ++snapshotSequence,
    },
  };
}

// #67: every pressable target is at least 44px, and no text is under 14px.
const vault = {
  capture: { epoch: "00000000-0000-4000-8000-000000000185", sequence: 1 },
  profiles: [
    { id: "p1", displayName: "FAKE Avery", createdAtMs: 1 },
    { id: "p2", displayName: "FAKE Blake", createdAtMs: 2 },
  ],
  folders: [
    {
      id: "f1",
      profileId: "p1",
      parentId: null,
      name: "FAKE Letters",
      createdAtMs: 1,
    },
  ],
  records: [
    {
      id: "r1",
      profileId: "p1",
      folderIds: [],
      displayName: "FAKE Results.pdf",
      sourceLabel: "Manual import — unverified",
      mediaType: "application/pdf",
      plaintextSize: 2048,
      importedAtMs: 1,
      available: true,
    },
  ],
  recovery: null,
  recoveryKeySetAtMs: 1,
} as VaultSnapshot;

function renderLibrary() {
  const bridge = {
    platform: vi.fn().mockResolvedValue("windows"),
    snapshot: vi.fn().mockImplementation(async () => captureSnapshot(vault)),
    isLockedPdf: vi.fn().mockResolvedValue(false),
    aiModelStatus: vi.fn().mockResolvedValue({ state: "notInstalled" }),
    aiSummarize: vi
      .fn()
      .mockRejectedValue(new Error("FAKE: no model in this test")),
    aiExplain: vi
      .fn()
      .mockRejectedValue(new Error("FAKE: no model in this test")),
    aiCancel: vi.fn().mockResolvedValue(undefined),
    // People's details, and the person fields in Add profile.
    updateProfileDetails: vi.fn().mockResolvedValue(undefined),
  } as unknown as VaultBridge;
  render(
    <VaultLibrary
      bridge={bridge}
      snapshot={vault}
      busy={false}
      notice=""
      setNotice={vi.fn()}
      run={async (operation) => operation()}
      refresh={async () => vault}
      onLock={vi.fn().mockResolvedValue(undefined)}
      autoLockMinutes={5}
      onAutoLockMinutes={vi.fn()}
    />,
  );
}

function visibleControls() {
  return Array.from(
    document.body.querySelectorAll<HTMLElement>(
      "button, a[href], input, select, textarea, summary",
    ),
  ).filter((control) => control.checkVisibility());
}

const describeControl = (control: HTMLElement) =>
  `${control.tagName.toLowerCase()} "${(control.getAttribute("aria-label") ?? control.textContent ?? "").trim()}"`;

/** Visible controls smaller than 44px (36px for a mouse's Appearance and
 * Language choices). A radio or tick box is pressed through its label, so the
 * label is what is measured. */
function undersized() {
  const found: string[] = [];
  for (const control of visibleControls()) {
    const target =
      control.matches("input[type=radio], input[type=checkbox]") &&
      control.closest("label")
        ? control.closest("label")!
        : control;
    const box = target.getBoundingClientRect();
    // The Appearance and Language choices are 36px with a mouse (Ben, 20 Nov
    // 2026) and 44px for a finger; every other target is 44px.
    const minimum =
      matchMedia("(pointer: fine) and (not (any-pointer: coarse))").matches &&
      control.closest(".choice-segmented, .choice-grid")
        ? 36
        : 44;
    if (box.width < minimum || box.height < minimum)
      found.push(
        `${describeControl(control)} ${Math.round(box.width)}x${Math.round(box.height)}`,
      );
  }
  return found;
}

/** Text kept for screen readers only, which is clipped (as .sr-only is).
 * Not a box squeezed to 1px or less: that is a name crushed out of sight,
 * the worst way to cut one off. */
function visuallyHidden(element: HTMLElement) {
  const style = getComputedStyle(element);
  return style.clip !== "auto" || style.clipPath !== "none";
}

/** Visible controls whose words spill out of them, or that are partly cut
 * off by a box that hides what overflows it: on a phone, List and Grid were
 * squeezed inside their segment. */
function clipped() {
  const found: string[] = [];
  for (const control of visibleControls()) {
    // Words wider than a button that has shrunk spill out of it.
    if (
      !control.matches("input, select, textarea") &&
      (control.scrollWidth > control.clientWidth + 1 ||
        control.scrollHeight > control.clientHeight + 1)
    ) {
      found.push(`${describeControl(control)} overflows its own box`);
      continue;
    }
    // Words cut short inside it, such as a folder's name in its Open button.
    // Words only a screen reader reads (.sr-only) are clipped on purpose.
    const cut = Array.from(control.querySelectorAll<HTMLElement>("*")).find(
      (inner) =>
        inner.checkVisibility() &&
        !visuallyHidden(inner) &&
        inner.scrollWidth > inner.clientWidth + 1,
    );
    if (cut) {
      found.push(
        `${describeControl(control)} cuts off "${cut.textContent!.trim()}"`,
      );
      continue;
    }
    // What has to be on screen: the control itself, or, once it sits in a box that scrolls (the
    // library's list, #472), that box: the control is reached by scrolling it, so it is the
    // scrolling box that must not be cut off by what holds it. A scroller's own clipping of its
    // content is therefore not "cut off"; a hidden box around a scroller still is.
    let box = control.getBoundingClientRect();
    // A fixed dialog is not clipped by the boxes it sits in.
    for (
      let inner: HTMLElement = control, outer = control.parentElement;
      outer && getComputedStyle(inner).position !== "fixed";
      inner = outer, outer = outer.parentElement
    ) {
      const style = getComputedStyle(outer);
      const hides = (overflow: string) =>
        overflow === "hidden" || overflow === "clip";
      const scrolls = (overflow: string) =>
        overflow === "auto" || overflow === "scroll";
      const edge = outer.getBoundingClientRect();
      if (
        (hides(style.overflowX) &&
          (box.left < edge.left - 1 || box.right > edge.right + 1)) ||
        (hides(style.overflowY) &&
          (box.top < edge.top - 1 || box.bottom > edge.bottom + 1))
      ) {
        found.push(
          `${describeControl(control)} cut off by .${outer.className}`,
        );
        break;
      }
      // From here on, it is the scrolling box that must show. Only up and down: a list that
      // scrolls sideways to reach a control is a reflow failure, not an excuse.
      // The scroller must have room to show the control (a scroller squeezed to nothing shows
      // nothing, however much it holds), and its scrolling must be able to reach the control: a
      // control placed above its content's top or below its end is cut off, not scrolled to.
      if (scrolls(style.overflowY) && edge.height >= box.height) {
        if (box.left < edge.left - 1 || box.right > edge.right + 1) {
          found.push(
            `${describeControl(control)} reached only sideways in .${outer.className}`,
          );
          break;
        }
        const top = box.top - edge.top - outer.clientTop + outer.scrollTop;
        if (top < -1 || top + box.height > outer.scrollHeight + 1) {
          found.push(
            `${describeControl(control)} out of reach of .${outer.className}`,
          );
          break;
        }
        box = new DOMRect(box.left, edge.top, box.width, edge.height);
      }
    }
  }
  return found;
}

/** Visible text in a font smaller than 14px. */
function tinyText() {
  const found: string[] = [];
  for (const element of document.body.querySelectorAll<HTMLElement>("*")) {
    if (!element.checkVisibility()) continue;
    const ownText = Array.from(element.childNodes).some(
      (node) => node.nodeType === Node.TEXT_NODE && node.textContent!.trim(),
    );
    const size = parseFloat(getComputedStyle(element).fontSize);
    if (ownText && size < 14)
      found.push(
        `${element.tagName.toLowerCase()} "${element.textContent!.trim().slice(0, 30)}" ${size}px`,
      );
  }
  return found;
}

function expectComfortable(where: string) {
  // Closed disclosures hide forms that are measured too.
  for (const disclosure of document.querySelectorAll("details"))
    disclosure.open = true;
  expect(undersized(), `${where}: targets under 44px`).toEqual([]);
  expect(clipped(), `${where}: controls cut off`).toEqual([]);
  expect(tinyText(), `${where}: text under 14px`).toEqual([]);
}

const press = (name: string | RegExp) =>
  fireEvent.click(screen.getByRole("button", { name: humanText(name) }));

afterEach(async () => {
  cleanup();
  document.getElementById("wide-font")?.remove();
  await page.viewport(1100, 760);
});

/** A wide font that every machine has one of (DejaVu Sans on Linux, CI
 * included; Verdana on Windows and macOS), so a layout that only fits in a
 * narrower font such as Roboto fails everywhere, not only where it is
 * missing. */
function useWideFont() {
  const style = document.createElement("style");
  style.id = "wide-font";
  style.textContent =
    ':root { font-family: "DejaVu Sans", Verdana, sans-serif !important; }';
  document.head.append(style);
}

// The checker itself, on boxes built for it: a scroller excuses a control only when scrolling it
// up and down can bring that control into view.
describe("clipped() inside a box that scrolls", () => {
  const scroller = (inner: string) => {
    const host = document.createElement("div");
    host.className = "clip-fixture";
    host.innerHTML = `<div class="fixture-scroller" style="overflow-y: auto; width: 300px; height: 200px">
      <div style="height: 600px; position: relative">${inner}</div></div>`;
    document.body.append(host);
    return host;
  };
  afterEach(() => document.querySelector(".clip-fixture")?.remove());

  it("accepts a control further down the list, which scrolling reaches", () => {
    scroller(
      `<button style="position: absolute; top: 500px; width: 120px; height: 44px">Far down</button>`,
    );
    expect(clipped()).toEqual([]);
  });

  it("reports a control that sticks out sideways of the scroller", () => {
    scroller(
      `<button style="position: absolute; top: 10px; left: 250px; width: 120px; height: 44px">Sideways</button>`,
    );
    expect(clipped()).toEqual([
      'button "Sideways" reached only sideways in .fixture-scroller',
    ]);
  });

  it("reports a control placed above the scroller's content, which no scrolling reaches", () => {
    scroller(
      `<button style="position: absolute; top: -300px; width: 120px; height: 44px">Above</button>`,
    );
    expect(clipped()).toEqual([
      'button "Above" out of reach of .fixture-scroller',
    ]);
  });
});

describe("targets and text sizes in the app (#67)", () => {
  for (const [label, width, height] of [
    ["desktop", 1100, 760],
    ["phone", 390, 844],
    // The narrowest width content must reflow to (WCAG 1.4.10), and the room a
    // wider phone font leaves: the section tabs and document names must still fit.
    ["narrow phone", 320, 640],
  ] as const) {
    for (const wide of [false, true])
      it(`are comfortable on ${label}${wide ? " in a wide font" : ""}: library, grid, details, Security and Preferences`, async () => {
        if (wide) useWideFont();
        await page.viewport(width, height);
        renderLibrary();
        expectComfortable("library");
        press("Select FAKE Results.pdf");
        expectComfortable("selected, with the bulk bar");
        press("Clear");
        fireEvent.click(addMenuItemNow("New folder"));
        expectComfortable("new folder form");
        press("Cancel");
        press("Rename folder FAKE Letters");
        expectComfortable("rename folder");
        press("Cancel");
        fireEvent.click(toolbarMenuItemNow("View", "Grid"));
        expectComfortable("grid");
        fireEvent.click(toolbarMenuItemNow("View", "List"));
        press("Details for FAKE Results.pdf");
        expectComfortable("details");
        press("Rename document");
        expectComfortable("rename document");
        press("Cancel");
        press("Save a copy to this device");
        expectComfortable("confirm save a copy");
        press("Cancel");
        press("Close document details");
        const open = (name: string) =>
          press(label === "desktop" ? new RegExp(`^${name}`) : name);
        open("Security");
        expectComfortable("Security");
        // Add profile and Edit details are dialogs (Ben, 29 Oct).
        press("Add profile");
        expectComfortable("add profile");
        press("Cancel");
        press("Edit details for FAKE Avery");
        expectComfortable("edit details");
        press("Cancel");
        open("Preferences");
        expectComfortable("Preferences");
      });
  }

  it("keeps the disclosure triangle on taller summaries", () => {
    const expectTriangles = () => {
      const summaries = document.querySelectorAll("summary");
      for (const summary of summaries)
        expect(getComputedStyle(summary).display, summary.textContent!).toBe(
          "list-item",
        );
      return summaries.length;
    };
    renderLibrary();
    // The library itself has no folded section now (the keyboard move help is the "?" panel's) and
    // Preferences folds only where the platform supports what they explain, so the rule is
    // checked on a folded section made here as well: a summary taller than a line keeps its triangle.
    expectTriangles();
    const folded = document.createElement("details");
    folded.innerHTML =
      "<summary>More about something with a long label</summary><p>FAKE</p>";
    document.body.append(folded);
    expect(expectTriangles()).toBeGreaterThan(0);
    folded.remove();
    press(/^Security/);
    expectTriangles();
  });

  it("shows the chosen section, patient and view by more than colour", async () => {
    await page.viewport(390, 844);
    renderLibrary();
    const teal = "rgb(15, 107, 98)";
    const bar = (element: Element) => getComputedStyle(element).boxShadow;
    const pairs: [Element, Element][] = [
      [
        document.querySelector('.native-section-tabs [aria-current="page"]')!,
        screen.getByRole("button", { name: humanText("Security") }),
      ],
      // On a phone, the people are top-level folders under the path (Ben, 21 Oct).
      [
        within(
          screen.getByRole("navigation", { name: humanText("Record library") }),
        ).getByRole("button", {
          name: humanText("FAKE Avery"),
          current: "page",
        }),
        within(
          screen.getByRole("navigation", { name: humanText("Record library") }),
        ).getByRole("button", {
          name: humanText("FAKE Blake"),
          current: false,
        }),
      ],
    ];
    for (const [chosen, other] of pairs) {
      expect(bar(chosen), chosen.textContent!).toContain("inset");
      expect(bar(chosen), chosen.textContent!).toContain(teal);
      expect(bar(other), other.textContent!).not.toContain("inset");
    }
    // The chosen view and sort in their menus are told by a tick, not by colour.
    const list = toolbarMenuItemNow("View", "List");
    const grid = screen.getByRole("menuitemradio", { name: humanText("Grid") });
    expect(list).toHaveAttribute("aria-checked", "true");
    expect(list.textContent).toContain("✓");
    expect(grid.textContent).not.toContain("✓");
  });

  it("draws an unticked box's edge at 3:1 or more (WCAG 1.4.11)", () => {
    renderLibrary();
    const tick = screen.getByRole("button", {
      name: humanText("Select FAKE Results.pdf"),
    });
    const channels = (colour: string) =>
      colour
        .match(/[\d.]+/g)!
        .slice(0, 3)
        .map(Number);
    const luminance = (colour: string) => {
      const [r, g, b] = channels(colour).map((value) => {
        const c = value / 255;
        return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const edge = getComputedStyle(tick, "::before").borderTopColor;
    const inside = getComputedStyle(tick, "::before").backgroundColor;
    const [light, dark] = [luminance(inside), luminance(edge)].sort(
      (a, b) => b - a,
    );
    expect((light + 0.05) / (dark + 0.05)).toBeGreaterThanOrEqual(3);
  });

  it("does not count words kept for screen readers as cut off", () => {
    render(
      <button type="button" style={{ width: 120 }}>
        Rename
        <span className="sr-only"> FAKE Results with a long name.pdf</span>
      </button>,
    );
    expect(clipped()).toEqual([]);
  });

  // What the cut-off check accepts (#472): a control reachable by scrolling a region that scrolls
  // UP AND DOWN, as long as that region is itself shown. Anything cut by a box that does not
  // scroll, sideways, or by a box around the scroller, still fails.
  describe("what counts as cut off", () => {
    const box = (style: CSSProperties, children: ReactNode) => (
      <div style={{ width: 200, height: 100, ...style }}>{children}</div>
    );
    const tall = (
      <div style={{ height: 400 }}>
        <button type="button" style={{ marginTop: 300 }}>
          Far down
        </button>
      </div>
    );

    it("fails a control that a box which does not scroll hides", () => {
      render(box({ overflow: "hidden" }, tall));
      expect(clipped()).toEqual([expect.stringContaining("Far down")]);
    });

    it("accepts a control that is scrolled to inside a vertical scroller that is shown", () => {
      render(box({ overflowY: "auto" }, tall));
      expect(clipped()).toEqual([]);
    });

    it("accepts a control scrolled to in a shown scroller that sits inside a box that hides overflow", () => {
      // The case the change is for: the control itself lies far below the hidden box, but the
      // scroller that holds it is inside the box and shown.
      render(
        <div style={{ width: 300, height: 150, overflow: "hidden" }}>
          {box({ overflowY: "auto" }, tall)}
        </div>,
      );
      expect(clipped()).toEqual([]);
    });

    it("still fails a control beside a scroller that lies outside the box around it", () => {
      render(
        <div style={{ width: 300, overflow: "hidden" }}>
          {box(
            { overflowY: "auto", width: 100 },
            <button type="button" style={{ marginLeft: 400 }}>
              Out at the side
            </button>,
          )}
        </div>,
      );
      expect(clipped()).toEqual([expect.stringContaining("Out at the side")]);
    });

    it("fails a control whose scroller has no height to show it in", () => {
      render(
        <div style={{ width: 300, height: 150, overflow: "hidden" }}>
          {box({ overflowY: "auto", height: 0 }, tall)}
        </div>,
      );
      expect(clipped()).not.toEqual([]);
    });

    it("still fails a scroller that a box around it cuts off", () => {
      render(
        <div style={{ width: 200, height: 40, overflow: "hidden" }}>
          {box({ overflowY: "auto" }, tall)}
        </div>,
      );
      expect(clipped()).not.toEqual([]);
    });

    it("still fails a control cut at the side, even inside a scroller", () => {
      render(
        <div style={{ width: 120, overflow: "hidden" }}>
          {box(
            { overflowY: "auto", width: 400 },
            <button type="button" style={{ marginLeft: 300 }}>
              Out at the side
            </button>,
          )}
        </div>,
      );
      expect(clipped()).toEqual([expect.stringContaining("Out at the side")]);
    });
  });

  it("shows body text at 16px", () => {
    renderLibrary();
    // The drag hint is in the help the question mark opens.
    press("Help: this screen");
    for (const element of [
      screen.getByText(humanText(/Hold and drag a document or folder/)),
      screen.getByRole("button", { name: humanText("FAKE Results.pdf") }),
      screen.getByRole("button", {
        name: humanText("Details for FAKE Results.pdf"),
      }),
    ])
      expect(getComputedStyle(element).fontSize).toBe("16px");
  });
});
