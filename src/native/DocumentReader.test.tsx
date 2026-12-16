import { StrictMode } from "react";
import { humanText, visibleText } from "../test/humanText";
import { setLocaleOverride } from "../i18n";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { page as browserPage, userEvent as realKeys } from "vitest/browser";
import { cacheDrawnPage, DocumentReader, drawOrder } from "./DocumentReader";
import type { VaultRecord, ViewedPage } from "../vault";

// A real 1 x 1 PNG, so the picture loads.
const PNG =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
const record: VaultRecord = {
  id: "record-1",
  profileId: "profile-1",
  folderIds: [],
  displayName: "FAKE_Bloodwork.pdf",
  sourceLabel: "Manual import — unverified",
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: 1,
  available: true,
};
/** Page `index` of a FAKE letter-shaped document of `pageCount` pages (one, unless said). */
const page = (index: number, pageCount = 1): ViewedPage => ({
  pageCount,
  width: 800,
  height: 1035,
  image: PNG,
  text: `FAKE text on page ${index + 1}`,
});
const refusal = (code: string) =>
  Object.assign(new Error(code), { code, message: `FAKE ${code}` });

async function click(control: Element) {
  // Flush the promise callbacks too, including immediate synthetic page draws.
  await act(async () => {
    fireEvent.click(control);
  });
}

function renderReader(
  viewPage = vi.fn(async (index: number, _width: number, _password?: string) =>
    page(index),
  ),
  shownRecord: VaultRecord = record,
  startWithAid = false,
  extra: {
    onSaveCopy?: () => void;
    placeLabel?: string;
  } = {},
) {
  const onClose = vi.fn();
  const cancelView = vi.fn();
  const view = render(
    <DocumentReader
      record={shownRecord}
      viewPage={viewPage}
      cancelView={cancelView}
      startWithAid={startWithAid}
      onClose={onClose}
      {...extra}
    />,
  );
  return { viewPage, onClose, cancelView, unmount: view.unmount };
}

/** A FAKE document of `count` pages, every page drawn at once. */
const pagesOf = (count: number) =>
  vi.fn(async (index: number, _width: number, _password?: string) =>
    page(index, count),
  );
const button = (name: string | RegExp) =>
  screen.getByRole("button", { name: humanText(name) });
const zoomIn = () => button("Zoom in");
const zoomOut = () => button("Zoom out");
// Its name starts with the size it shows (label in name): "125%, fit width".
const fit = () => button(/^\d+%, fit width$/);
const pages = () =>
  screen.getByRole("region", { name: humanText("Document pages") });
const sheets = () =>
  Array.from(document.querySelectorAll<HTMLElement>(".native-reader-sheet"));
/** "Text on this page": the text of the page in view. */
const textToggle = () => screen.getByText(humanText("Text on this page"));
const pill = () => document.querySelector<HTMLElement>(".native-reader-pill");
/** The page whose top is at the column's top (the page box's target). */
const topPage = () => {
  const area = pages();
  const top = area.getBoundingClientRect().top;
  return sheets().findIndex(
    (sheet) => Math.abs(sheet.getBoundingClientRect().top - top - 16) <= 2,
  );
};

/** Run `body` at a window size, and put the size back however it ends. */
async function atSize(
  width: number,
  height: number,
  body: () => Promise<void>,
) {
  const original = { width: window.innerWidth, height: window.innerHeight };
  try {
    await browserPage.viewport(width, height);
    await body();
  } finally {
    await browserPage.viewport(original.width, original.height);
  }
}

describe("the document reader", () => {
  it("says Verified before the clinic's name, however long (#135)", async () => {
    const clinic =
      "FAKE Northern Riverside Family Health Team and Community Wellness Clinic";
    renderReader(undefined, { ...record, verifiedClinicName: clinic });
    const reader = screen.getByRole("dialog", {
      name: humanText("FAKE_Bloodwork.pdf"),
    });
    expect(reader).toHaveHumanAccessibleDescription(`Verified From ${clinic}`);
    const trust = document.getElementById("reader-trust")!;
    const status = within(trust).getByText("Verified", { exact: true });
    const source = within(trust).getByText(humanText(`From ${clinic}`));
    // First: left of the source on its line, or on a line above it.
    const [first, then] = [status, source].map((part) =>
      part.getBoundingClientRect(),
    );
    expect(
      first.right <= then.left + 0.5 || first.bottom <= then.top + 0.5,
    ).toBe(true);
    // All of the source is shown: it wraps.
    expect(source.scrollWidth).toBeLessThanOrEqual(source.clientWidth);
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
  });

  it.each([undefined, "", "2024-02-29"])(
    "keeps the clinic service date %s distinct from the date added",
    async (serviceDate) => {
      renderReader(undefined, {
        ...record,
        clinicServiceDate: serviceDate,
        ...(serviceDate === undefined
          ? {}
          : {
              clinicPatient: {
                name: "FAKE Clinic Patient",
                birthDate: "1980-01-01",
              },
            }),
      });
      if (serviceDate === undefined) {
        expect(screen.queryByText(/^Service date:/)).not.toBeInTheDocument();
      } else {
        expect(
          screen.getByText(
            humanText(
              `Service date: ${serviceDate === "" ? "Date not recorded" : serviceDate}`,
            ),
          ),
        ).toBeVisible();
      }
      await screen.findByRole("img", { name: humanText("Page 1 of 1") });
      await userEvent.setup().click(button("Details"));
      const facts = within(
        screen.getByRole("complementary", { name: "Details" }),
      );
      if (serviceDate === undefined) {
        expect(facts.queryByText("Service date")).toBeNull();
      } else {
        expect(facts.getByText("Service date")).toBeVisible();
        expect(
          facts.getByText(serviceDate || "Date not recorded"),
        ).toBeVisible();
      }
      expect(facts.queryByText(/FAKE Clinic Patient/)).toBeNull();
    },
  );

  it("shows reader-only line boundaries without changing legacy text", async () => {
    const raw =
      "FAKE Imaging ReportPatient: FAKE Morgan PatientFinding: HbA1c 1.5 mg 120/80";
    const readable =
      "FAKE Imaging Report\nPatient: FAKE Morgan Patient\nFinding: HbA1c 1.5 mg 120/80";
    const supplied = { ...page(0), text: raw, readableText: readable };
    renderReader(vi.fn(async () => supplied));
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    await userEvent.setup().click(textToggle());
    const text = document.querySelector(".native-reader-text div")!;
    expect(text.textContent).toBe(readable);
    expect(getComputedStyle(text).whiteSpace).toBe("pre-wrap");
    expect(supplied.text).toBe(raw);
  });

  it("counts both text representations in its page cache budget", () => {
    const cache = new Map<string, ViewedPage>();
    cacheDrawnPage(cache, "large-text", {
      ...page(0),
      image: "a".repeat(24 * 1024 * 1024),
      text: "b".repeat(12 * 1024 * 1024),
      readableText: "c".repeat(12 * 1024 * 1024 + 1),
    });
    expect(cache.has("large-text")).toBe(false);
  });

  it("shows the first page fitted to a reading width, its text and where the document came from", async () => {
    const { viewPage } = renderReader();
    const reader = screen.getByRole("dialog", {
      name: humanText("FAKE_Bloodwork.pdf"),
    });
    // #135: the status first, then the source the vault stored, by its name.
    expect(reader).toHaveHumanAccessibleDescription("Unverified Manual import");
    const picture = await screen.findByRole("img", {
      name: humanText("Page 1 of 1"),
    });
    expect(picture).toHaveAttribute("src", PNG);
    // Fitted to the column, never wider than a reading width (45rem), and the pages do not
    // scroll sideways.
    const area = pages();
    expect(area.scrollWidth).toBeLessThanOrEqual(area.clientWidth);
    const style = getComputedStyle(area);
    const available = Math.floor(
      Math.min(
        area.clientWidth -
          parseFloat(style.paddingLeft) -
          parseFloat(style.paddingRight),
        45 * parseFloat(getComputedStyle(document.documentElement).fontSize),
      ),
    );
    expect(available).toBeGreaterThan(200);
    expect(
      Math.abs(picture.getBoundingClientRect().width - available),
    ).toBeLessThanOrEqual(1);
    expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 of 1");
    expect(viewPage).toHaveBeenCalledTimes(1);
    const [index, width, password] = viewPage.mock.calls[0];
    expect(index).toBe(0);
    expect(width).toBe(
      Math.min(4096, Math.round(available * window.devicePixelRatio)),
    );
    expect(password).toBeUndefined();
    // A one-page document has no page box and no pill: nothing to go to.
    expect(
      screen.queryByRole("textbox", { name: humanText("Page") }),
    ).toBeNull();
    expect(pill()).toBeNull();
    await userEvent.setup().click(textToggle());
    expect(screen.getByText(humanText("FAKE text on page 1"))).toBeVisible();
  });

  it("draws a larger page when zoomed in, and fits it again from what was drawn", async () => {
    const user = userEvent.setup();
    const { viewPage } = renderReader();
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    const fitted = viewPage.mock.calls[0][1];
    expect(fit()).toHaveAttribute("aria-disabled", "true");
    expect(fit()).toHaveHumanTextContent("100%");
    await user.click(zoomIn());
    expect(fit()).toHaveHumanTextContent("125%");
    expect(button("125%, fit width")).toBe(fit());
    await vi.waitFor(() => expect(viewPage).toHaveBeenCalledTimes(2));
    expect(viewPage.mock.calls[1][1]).toBeGreaterThan(fitted);
    await vi.waitFor(() =>
      expect(fit()).toHaveAttribute("aria-disabled", "false"),
    );
    await user.click(fit());
    expect(fit()).toHaveHumanTextContent("100%");
    // Back to the width already drawn.
    expect(viewPage).toHaveBeenCalledTimes(2);
  });

  it("accepts rapid zoom input while sharpening and requests only the settled size", async () => {
    let finish!: (value: ViewedPage) => void;
    const viewPage = vi
      .fn()
      .mockResolvedValueOnce(page(0))
      .mockImplementation(
        () =>
          new Promise<ViewedPage>((resolve) => {
            finish = resolve;
          }),
      );
    const { unmount } = renderReader(viewPage);
    const picture = await screen.findByRole("img", {
      name: humanText("Page 1 of 1"),
    });
    const fittedWidth = parseFloat(picture.style.width);
    vi.useFakeTimers();
    try {
      const larger = zoomIn();
      larger.focus();
      for (let i = 0; i < 3; i++) await click(larger);
      expect(larger).toHaveAttribute("aria-disabled", "false");
      expect(larger).toHaveFocus();
      expect(fit()).toHaveHumanTextContent("195%");
      // The drawn page is scaled at once; it is drawn again only once the zooms settle.
      expect(parseFloat(picture.style.width)).toBe(
        Math.round(fittedWidth * 1.25 ** 3),
      );
      expect(viewPage).toHaveBeenCalledTimes(1);
      await act(async () => {
        vi.advanceTimersByTime(119);
      });
      expect(viewPage).toHaveBeenCalledTimes(1);
      await act(async () => {
        vi.advanceTimersByTime(1);
      });
      expect(viewPage).toHaveBeenCalledTimes(2);
      expect(viewPage).toHaveBeenLastCalledWith(
        0,
        Math.min(
          4096,
          Math.round(
            Math.round(fittedWidth * 1.25 ** 3) * window.devicePixelRatio,
          ),
        ),
        undefined,
      );
      await act(async () => {
        finish({ ...page(0), text: "FAKE latest sharp page" });
      });
      await click(textToggle());
      expect(
        screen.getByText(humanText("FAKE latest sharp page")),
      ).toBeVisible();
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("changes its words with the language without restarting native work", async () => {
    setLocaleOverride("en");
    let finish!: (value: ViewedPage) => void;
    const viewPage = vi
      .fn()
      .mockResolvedValueOnce(page(0))
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((resolve) => {
            finish = resolve;
          }),
      );
    const { cancelView, unmount } = renderReader(viewPage);
    const picture = await screen.findByRole("img", {
      name: humanText("Page 1 of 1"),
    });
    vi.useFakeTimers();
    try {
      const larger = zoomIn();
      larger.focus();
      await click(larger);
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenCalledTimes(2);
      const zoomWidth = picture.style.width;
      await act(async () => {
        setLocaleOverride("fr");
      });
      expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 sur 1");
      expect(larger).toHaveAccessibleName("Agrandir");
      expect(
        screen.getByRole("button", { name: humanText("Fermer") }),
      ).toBeVisible();
      expect(larger).toHaveFocus();
      expect(picture).toBeVisible();
      expect(picture.style.width).toBe(zoomWidth);
      expect(viewPage).toHaveBeenCalledTimes(2);
      expect(cancelView).not.toHaveBeenCalled();
      const rawText = "FAKE {name} résumé 120/80";
      await act(async () => {
        finish({ ...page(0), text: rawText });
      });
      await click(screen.getByText(humanText("Texte de cette page")));
      expect(
        document.querySelector(".native-reader-text div")!.textContent,
      ).toBe(rawText);
      await act(async () => {
        setLocaleOverride("en");
      });
      expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 of 1");
      expect(larger).toHaveAccessibleName("Zoom in");
      expect(viewPage).toHaveBeenCalledTimes(2);
      expect(cancelView).not.toHaveBeenCalled();
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("keeps the page it has, scaled, when a sharper draw fails, and does not ask again at that size", async () => {
    let rejectZoom!: (failure: unknown) => void;
    const viewPage = vi
      .fn()
      .mockResolvedValueOnce(page(0))
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((_resolve, reject) => {
            rejectZoom = reject;
          }),
      );
    const { cancelView, unmount } = renderReader(viewPage);
    const picture = await screen.findByRole("img", {
      name: humanText("Page 1 of 1"),
    });
    vi.useFakeTimers();
    try {
      await click(zoomIn());
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      await act(async () => {
        rejectZoom(refusal("pdf_view_failed"));
      });
      // The page that was drawn stays, at the new size: a sharper picture is a nicety.
      expect(screen.queryByRole("alert")).toBeNull();
      expect(picture).toBeVisible();
      expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 of 1");
      await click(fit());
      expect(fit()).toHaveHumanTextContent("100%");
      await click(zoomIn());
      await act(async () => {
        vi.advanceTimersByTime(1000);
      });
      expect(viewPage).toHaveBeenCalledTimes(2);
      expect(cancelView).not.toHaveBeenCalled();
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("stops a superseded sharper draw at once, ignores its result and does not cache it", async () => {
    let old!: (value: ViewedPage) => void;
    let latest!: (value: ViewedPage) => void;
    const viewPage = vi
      .fn()
      .mockResolvedValueOnce(page(0))
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((resolve) => {
            old = resolve;
          }),
      )
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((resolve) => {
            latest = resolve;
          }),
      )
      .mockImplementation(async () => page(0));
    const { cancelView, unmount } = renderReader(viewPage);
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    vi.useFakeTimers();
    try {
      const larger = zoomIn();
      await click(larger);
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      await click(larger);
      // Stopped on the press, not once the zoom settles.
      expect(cancelView).toHaveBeenCalledTimes(1);
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenCalledTimes(3);
      await act(async () => {
        old({ ...page(0), text: "FAKE stale zoom", pageCount: 99 });
      });
      expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 of 1");
      expect(sheets()).toHaveLength(1);
      await act(async () => {
        latest({ ...page(0), text: "FAKE latest zoom" });
      });
      await click(textToggle());
      expect(screen.getByText(humanText("FAKE latest zoom"))).toBeVisible();
      expect(screen.queryByText(humanText("FAKE stale zoom"))).toBeNull();
      await click(fit());
      expect(fit()).toHaveHumanTextContent("100%");
      expect(viewPage).toHaveBeenCalledTimes(3);
      // The stale 125% result was discarded, so returning to it must draw again.
      await click(larger);
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenCalledTimes(4);
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("returns to a size already drawn at once and stops a sharper draw still in flight", async () => {
    let finish!: (value: ViewedPage) => void;
    const viewPage = vi
      .fn()
      .mockResolvedValueOnce(page(0))
      .mockImplementation(
        () =>
          new Promise<ViewedPage>((resolve) => {
            finish = resolve;
          }),
      );
    const { cancelView, unmount } = renderReader(viewPage);
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    vi.useFakeTimers();
    try {
      await click(zoomIn());
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenCalledTimes(2);
      await click(fit());
      expect(cancelView).toHaveBeenCalledTimes(1);
      await act(async () => {
        finish({ ...page(0), text: "FAKE cancelled sharp page" });
      });
      await act(async () => {
        vi.advanceTimersByTime(1000);
      });
      // Nothing more was asked: the fitted page was drawn already.
      expect(viewPage).toHaveBeenCalledTimes(2);
      await click(textToggle());
      expect(screen.getByText(humanText("FAKE text on page 1"))).toBeVisible();
      expect(
        screen.queryByText(humanText("FAKE cancelled sharp page")),
      ).toBeNull();
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("discards queued sharpening when the reader closes", async () => {
    const { viewPage, cancelView, unmount } = renderReader();
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    vi.useFakeTimers();
    try {
      await click(zoomIn());
      unmount();
      await act(async () => {
        vi.advanceTimersByTime(1000);
      });
      expect(viewPage).toHaveBeenCalledTimes(1);
      expect(cancelView).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it.each(["pdf_view_failed", "pdf_wrong_password", "pdf_locked"])(
    "ignores a stale %s rejection after the latest zoom succeeds",
    async (code) => {
      let rejectOld!: (failure: unknown) => void;
      const viewPage = vi
        .fn()
        .mockResolvedValueOnce(page(0))
        .mockImplementationOnce(
          () =>
            new Promise<ViewedPage>((_resolve, reject) => {
              rejectOld = reject;
            }),
        )
        .mockResolvedValue({ ...page(0), text: "FAKE latest successful zoom" });
      const { cancelView, unmount } = renderReader(viewPage);
      await screen.findByRole("img", { name: humanText("Page 1 of 1") });
      vi.useFakeTimers();
      try {
        const larger = zoomIn();
        await click(larger);
        await act(async () => {
          vi.advanceTimersByTime(120);
        });
        await click(larger);
        await act(async () => {
          vi.advanceTimersByTime(120);
        });
        expect(viewPage).toHaveBeenCalledTimes(3);
        expect(cancelView).toHaveBeenCalledTimes(1);
        await act(async () => {
          rejectOld(refusal(code));
        });
        expect(screen.getByRole("status")).toHaveHumanTextContent(
          "Page 1 of 1",
        );
        expect(screen.queryByRole("alert")).toBeNull();
        expect(
          screen.queryByLabelText(humanText("Document password")),
        ).toBeNull();
        expect(larger).toHaveAttribute("aria-disabled", "false");
        await click(textToggle());
        expect(
          screen.getByText(humanText("FAKE latest successful zoom")),
        ).toBeVisible();
      } finally {
        unmount();
        vi.useRealTimers();
      }
    },
  );

  it("cancels in-flight sharpening on close and discards its late result", async () => {
    let finish!: (value: ViewedPage) => void;
    const viewPage = vi
      .fn()
      .mockResolvedValueOnce(page(0))
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((resolve) => {
            finish = resolve;
          }),
      );
    const { cancelView, unmount } = renderReader(viewPage);
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    vi.useFakeTimers();
    try {
      await click(zoomIn());
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenCalledTimes(2);
      unmount();
      expect(cancelView).toHaveBeenCalledTimes(1);
      await act(async () => {
        finish({ ...page(0), text: "FAKE closed session" });
      });
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.queryByText(humanText("FAKE closed session"))).toBeNull();
      expect(viewPage).toHaveBeenCalledTimes(2);
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("opens and closes under StrictMode while cancellation remains unresolved", async () => {
    const viewPage = vi.fn(async () => page(0));
    const cancellations: Array<() => void> = [];
    const cancelView = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          cancellations.push(resolve);
        }),
    );
    const { unmount } = render(
      <StrictMode>
        <DocumentReader
          record={record}
          viewPage={viewPage}
          cancelView={cancelView}
          onClose={vi.fn()}
        />
      </StrictMode>,
    );
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    expect(viewPage).toHaveBeenCalledTimes(1);
    expect(cancelView).toHaveBeenCalledTimes(1);
    expect(button("Close")).toHaveFocus();
    unmount();
    expect(cancelView).toHaveBeenCalledTimes(2);
    await act(async () => {
      cancellations.forEach((finish) => finish());
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("clamps a burst at each zoom bound and sharpens only the final width", async () => {
    const { viewPage, unmount } = renderReader();
    const picture = await screen.findByRole("img", {
      name: humanText("Page 1 of 1"),
    });
    const fittedWidth = parseFloat(picture.style.width);
    vi.useFakeTimers();
    try {
      const larger = zoomIn();
      const smaller = zoomOut();
      for (let i = 0; i < 20; i++) await click(larger);
      expect(fit()).toHaveHumanTextContent("400%");
      expect(larger).toHaveAttribute("aria-disabled", "true");
      expect(smaller).toHaveAttribute("aria-disabled", "false");
      expect(parseFloat(picture.style.width)).toBe(Math.round(fittedWidth * 4));
      expect(viewPage).toHaveBeenCalledTimes(1);
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenCalledTimes(2);
      expect(viewPage).toHaveBeenLastCalledWith(
        0,
        Math.min(
          4096,
          Math.round(Math.round(fittedWidth * 4) * window.devicePixelRatio),
        ),
        undefined,
      );
      for (let i = 0; i < 20; i++) await click(smaller);
      expect(fit()).toHaveHumanTextContent("50%");
      expect(smaller).toHaveAttribute("aria-disabled", "true");
      expect(larger).toHaveAttribute("aria-disabled", "false");
      expect(parseFloat(picture.style.width)).toBe(
        Math.round(fittedWidth * 0.5),
      );
      await act(async () => {
        vi.advanceTimersByTime(120);
      });
      expect(viewPage).toHaveBeenLastCalledWith(
        0,
        Math.min(
          4096,
          Math.round(Math.round(fittedWidth * 0.5) * window.devicePixelRatio),
        ),
        undefined,
      );
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("starts a new cache and password session when the document changes", async () => {
    let unlockFirst!: (value: ViewedPage) => void;
    const first = vi
      .fn()
      .mockRejectedValueOnce(refusal("pdf_locked"))
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((resolve) => {
            unlockFirst = resolve;
          }),
      );
    const second = vi.fn(async () => ({
      ...page(0),
      text: "FAKE second document",
    }));
    const cancelView = vi.fn();
    const props = { record, viewPage: first, cancelView, onClose: vi.fn() };
    const view = render(<DocumentReader {...props} />);
    const field = await screen.findByLabelText(humanText("Document password"));
    await userEvent.setup().type(field, "FAKE-session-secret");
    await click(button("Open"));
    await act(async () => {
      unlockFirst(page(0));
    });
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    await act(async () => {
      view.rerender(
        <DocumentReader
          {...props}
          record={{ ...record, id: "record-2", displayName: "FAKE second.pdf" }}
          viewPage={second}
        />,
      );
    });
    await vi.waitFor(() => expect(second).toHaveBeenCalledTimes(1));
    expect(second).toHaveBeenLastCalledWith(0, expect.any(Number), undefined);
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    expect(cancelView).toHaveBeenCalledTimes(1);
    await userEvent.setup().click(textToggle());
    expect(screen.getByText(humanText("FAKE second document"))).toBeVisible();
  });

  it("refits the pages after a window resize and reuses the first width when it comes back", async () => {
    const { viewPage } = renderReader();
    const name = humanText("Page 1 of 1");
    const picture = await screen.findByRole("img", { name });
    const fittedWidth = picture.getBoundingClientRect().width;
    const originalRequest = viewPage.mock.calls[0];
    expect(viewPage).toHaveBeenCalledOnce();
    await atSize(600, 760, async () => {
      await waitFor(() => expect(viewPage).toHaveBeenCalledTimes(2));
      const current = await screen.findByRole("img", { name });
      expect(current.getBoundingClientRect().width).toBeLessThan(fittedWidth);
      const area = pages();
      const style = getComputedStyle(area);
      const available = Math.floor(
        area.clientWidth -
          parseFloat(style.paddingLeft) -
          parseFloat(style.paddingRight),
      );
      expect(
        Math.abs(current.getBoundingClientRect().width - available),
      ).toBeLessThanOrEqual(1);
      expect(area.scrollWidth).toBeLessThanOrEqual(area.clientWidth);
      expect(viewPage.mock.calls[1]).toEqual([
        0,
        Math.min(4096, Math.round(available * window.devicePixelRatio)),
        undefined,
      ]);
      expect(viewPage.mock.calls[1][1]).toBeLessThan(originalRequest[1]);
    });
    await waitFor(() =>
      expect(
        screen.getByRole("img", { name }).getBoundingClientRect().width,
      ).toBe(fittedWidth),
    );
    expect(viewPage).toHaveBeenCalledTimes(2);
    expect(fit()).toHaveHumanTextContent("100%");
  });

  it("asks for a locked document's own password, again when it is wrong, and uses it for every page", async () => {
    const user = userEvent.setup();
    const rawPassword = "  FAKE café password  ";
    let rejectWrong!: (reason: unknown) => void;
    let unlock!: (value: ViewedPage) => void;
    const viewPage = vi
      .fn()
      .mockRejectedValueOnce(refusal("pdf_locked"))
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((_resolve, reject) => {
            rejectWrong = reject;
          }),
      )
      .mockImplementationOnce(
        () =>
          new Promise<ViewedPage>((resolve) => {
            unlock = resolve;
          }),
      )
      .mockImplementation(async (index: number) => page(index, 2));
    renderReader(viewPage);
    const field = await screen.findByLabelText(humanText("Document password"));
    expect(screen.queryByRole("img")).toBeNull();
    await user.type(field, "FAKE-wrong");
    // The browser submits the focused password field when Enter is pressed.
    await act(async () => {
      await realKeys.keyboard("{Enter}");
    });
    await act(async () => {
      rejectWrong(refusal("pdf_wrong_password"));
    });
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "That password did not open the document.",
    );
    // The form comes back with the focus in it.
    const retry = screen.getByLabelText(humanText("Document password"));
    expect(retry).toHaveFocus();
    await user.type(retry, rawPassword);
    expect(retry).toHaveValue(rawPassword);
    await click(button("Open"));
    await act(async () => {
      unlock(page(0, 2));
    });
    await screen.findByRole("img", { name: humanText("Page 1 of 2") });
    // The column took the focus from the form that went away, so the keys go on working.
    expect(pages()).toHaveFocus();
    // Page 2 is drawn next, with the same password, without asking.
    await screen.findByRole("img", { name: humanText("Page 2 of 2") });
    expect(viewPage).toHaveBeenLastCalledWith(
      1,
      expect.any(Number),
      rawPassword,
    );
  });

  it("says why a document could not be shown, and closes", async () => {
    const user = userEvent.setup();
    const { onClose } = renderReader(
      vi.fn().mockRejectedValue(refusal("pdf_view_failed")),
    );
    const failure = await screen.findByRole("alert");
    expect(failure).toHaveHumanTextContent("FAKE pdf_view_failed");
    expect(failure).toBeVisible();
    await user.click(button("Close"));
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("says a page that could not be drawn in its place, and shows the others", async () => {
    renderReader(
      vi.fn(async (index: number) => {
        if (index === 1) throw refusal("pdf_render_failed");
        return page(index, 2);
      }),
    );
    await screen.findByText(humanText("Page 2 of 2 cannot be shown."));
    expect(
      screen.getByRole("img", { name: humanText("Page 1 of 2") }),
    ).toBeVisible();
    expect(within(sheets()[1]).queryByRole("img")).toBeNull();
    // Not an alert: the document is open, and the reader reads on.
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("draws one page at a time while opening, and stops it when the reader closes", async () => {
    const user = userEvent.setup();
    let finish: (value: ViewedPage) => void = () => undefined;
    const viewPage = vi.fn(
      (_index: number, _width: number, _password?: string) =>
        new Promise<ViewedPage>((resolve) => {
          finish = resolve;
        }),
    );
    const { cancelView, unmount } = renderReader(viewPage);
    expect(await screen.findByText(humanText("Opening page 1…"))).toBeVisible();
    expect(screen.getByRole("status")).toHaveHumanTextContent(
      "Opening page 1…",
    );
    expect(
      screen.getByRole("status").getBoundingClientRect().height,
    ).toBeGreaterThan(1);
    // Nothing to scale or go to before the first page is known.
    expect(
      screen.queryByRole("button", { name: humanText("Zoom in") }),
    ).toBeNull();
    await user.click(button("Close"));
    expect(viewPage).toHaveBeenCalledTimes(1);
    await act(async () => {
      finish(page(0));
    });
    // Once shown, the page is said, for screen readers.
    await vi.waitFor(() =>
      expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 of 1"),
    );
    expect(cancelView).not.toHaveBeenCalled();
    unmount();
    expect(cancelView).toHaveBeenCalledTimes(1);
  });

  it("does not retain an oversized page in the page cache", () => {
    const cache = new Map<string, ViewedPage>();
    cacheDrawnPage(cache, "small", page(1));
    cacheDrawnPage(cache, "oversized", {
      ...page(0),
      image: "a".repeat(48 * 1024 * 1024 + 1),
    });
    const retainedCharacters = [...cache.values()].reduce(
      (sum, kept) => sum + kept.image.length,
      0,
    );
    expect(retainedCharacters).toBeLessThanOrEqual(48 * 1024 * 1024);
    expect(cache.has("oversized")).toBe(false);
  });

  it("keeps the page in view's pictures longest, so a zoom or resize and back is not drawn again", () => {
    // Page 2 (index 1) in view and its neighbours, drawn at 720, then 900 (zoomed), then 669
    // (a narrow window): nine pictures for a cache of six, as the e2e resize journey does.
    const fill = (inView?: number) => {
      const cache = new Map<string, ViewedPage>();
      for (const width of [720, 900, 669])
        for (const index of [1, 0, 2])
          cacheDrawnPage(cache, `${index}:${width}`, page(index, 3), inView);
      return cache;
    };
    const kept = fill(1);
    expect(kept.size).toBe(6);
    // Back at 720: page 2's first picture is still there.
    expect([...kept.keys()].filter((key) => key.startsWith("1:"))).toEqual([
      "1:720",
      "1:900",
      "1:669",
    ]);
    // Control: oldest-first alone (no page in view given) lost it.
    expect(fill().has("1:720")).toBe(false);
  });

  it("lets the keyboard reach the pages, to scroll them with the keys", async () => {
    renderReader();
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    const area = pages();
    expect(area).toHaveAttribute("tabindex", "0");
    area.focus();
    expect(area).toHaveFocus();
  });

  describe("with a clinic reading aid", () => {
    const withAid: VaultRecord = {
      ...record,
      readingAid: {
        deliveryId: "aid-1",
        language: "en",
        reviewedAtMs: 1_792_450_680_000,
        notice: {
          version: "carlos-5537-en-1",
          heading: "FAKE notice heading",
          body: "FAKE notice body: this was produced by software.",
        },
        overview: "FAKE overview of the report.",
        points: [{ text: "FAKE point one.", evidence: ["FAKE quote."] }],
      },
    };
    const originalButton = () => button("Open the original document");

    it("opens on the notice, draws nothing of the original, and keeps the original one tap away", async () => {
      const { viewPage } = renderReader(undefined, withAid, true);
      const notice = screen.getByRole("note");
      expect(within(notice).getByText("FAKE notice heading")).toBeVisible();
      expect(screen.getByText("FAKE overview of the report.")).toBeVisible();
      // The notice comes before the overview and points in the page order.
      expect(
        notice.compareDocumentPosition(
          screen.getByText("FAKE overview of the report."),
        ) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
      expect(viewPage).not.toHaveBeenCalled();
      // The aid has no pages: no page box, no size, no pill.
      expect(
        screen.queryByRole("button", { name: humanText("Zoom in") }),
      ).toBeNull();
      expect(pill()).toBeNull();
      await click(originalButton());
      await waitFor(() => expect(viewPage).toHaveBeenCalled());
      expect(screen.queryByRole("note")).toBeNull();
      expect(screen.getByRole("img")).toBeVisible();
    });

    it("shows the notice first again every time the aid is opened", async () => {
      renderReader(undefined, withAid, true);
      await click(originalButton());
      await waitFor(() => expect(screen.getByRole("img")).toBeVisible());
      await click(button("Read the reading aid"));
      const notice = screen.getByRole("note");
      expect(within(notice).getByText("FAKE notice heading")).toBeVisible();
      expect(
        within(notice).getByRole("button", {
          name: humanText("Open the original document"),
        }),
      ).toBeVisible();
    });

    it("opens on the original when asked, with the aid one tap away", async () => {
      const { viewPage } = renderReader(undefined, withAid, false);
      await waitFor(() => expect(viewPage).toHaveBeenCalled());
      expect(screen.queryByRole("note")).toBeNull();
      await click(button("Read the reading aid"));
      expect(screen.getByRole("note")).toBeVisible();
    });

    it("leaves the page keys to the aid, which scrolls", async () => {
      renderReader(pagesOf(5), withAid, true);
      expect(screen.getByRole("note")).toBeVisible();
      expect(
        fireEvent.keyDown(screen.getByRole("dialog"), { key: "End" }),
      ).toBe(true);
    });

    it("offers no aid for a document without one", async () => {
      const { viewPage } = renderReader(undefined, record, true);
      await waitFor(() => expect(viewPage).toHaveBeenCalled());
      expect(
        screen.queryByRole("button", {
          name: humanText("Read the reading aid"),
        }),
      ).toBeNull();
      expect(screen.queryByRole("note")).toBeNull();
    });
  });
});

// #489, style B (Ben, 9 Dec): a thin dark toolbar, the document on the left, the page box and the
// size in the middle, Summary, Details and Save a copy on the right, and an X (Close) at the far
// right in place of Back. One button height, one gap.
describe("the reader's toolbar (#489)", () => {
  const LONG_NAME =
    "FAKE Discharge summary from the FAKE Regional Health Centre, cardiology follow-up visit, with FAKE laboratory results and a FAKE imaging report attached.pdf";

  for (const direction of ["ltr", "rtl"] as const)
    it(`puts the document first and Close last, at the end edge, every control one height (${direction})`, async () => {
      const root = document.documentElement;
      const originalDir = root.getAttribute("dir");
      try {
        root.dir = direction;
        await atSize(1280, 800, async () => {
          for (const displayName of [record.displayName, LONG_NAME]) {
            const { unmount } = renderReader(
              pagesOf(3),
              { ...record, displayName },
              false,
              { onSaveCopy: vi.fn() },
            );
            await screen.findByRole("img", { name: humanText("Page 1 of 3") });
            const bar =
              document.querySelector<HTMLElement>(".native-reader-bar")!;
            const controls = within(bar).getAllByRole("button");
            // In reading order: the size, Details, Save a copy, then Close.
            expect(
              controls.map((control) =>
                visibleText(
                  control.getAttribute("aria-label") ??
                    control.textContent ??
                    "",
                ),
              ),
            ).toEqual([
              "Zoom out",
              "100%, fit width",
              "Zoom in",
              "Details",
              "Save a copy",
              "Close",
            ]);
            const close = controls.at(-1)!.getBoundingClientRect();
            const box = bar.getBoundingClientRect();
            const style = getComputedStyle(bar);
            const fromEnd =
              direction === "rtl"
                ? close.left - (box.left + parseFloat(style.paddingLeft))
                : box.right - parseFloat(style.paddingRight) - close.right;
            expect(Math.abs(fromEnd)).toBeLessThanOrEqual(1);
            // One height for every button: 36px with a mouse.
            for (const control of controls)
              expect(control.getBoundingClientRect().height).toBe(36);
            // The page box sits with the size, in the middle group.
            const box1 = screen.getByRole("textbox", {
              name: humanText("Page"),
            });
            expect(box1).toHaveValue("1");
            expect(box1).toHaveHumanAccessibleDescription("of 3");
            // The whole title is shown: it wraps, it is never cut, and never runs under a button.
            const title = bar.querySelector("h2")!;
            expect(title.scrollWidth).toBeLessThanOrEqual(
              title.clientWidth + 1,
            );
            const heading = title.getBoundingClientRect();
            for (const control of controls) {
              const shape = control.getBoundingClientRect();
              const overlaps =
                heading.left < shape.right - 1 &&
                heading.right > shape.left + 1 &&
                heading.top < shape.bottom - 1 &&
                heading.bottom > shape.top + 1;
              expect(overlaps).toBe(false);
            }
            // Nothing runs off the window.
            expect(bar.scrollWidth).toBeLessThanOrEqual(bar.clientWidth);
            unmount();
          }
        });
      } finally {
        if (originalDir === null) root.removeAttribute("dir");
        else root.setAttribute("dir", originalDir);
      }
    });

  it("is dark in the light theme too, with its words readable on it", async () => {
    renderReader(pagesOf(2));
    await screen.findByRole("img", { name: humanText("Page 1 of 2") });
    const bar = document.querySelector<HTMLElement>(".native-reader-bar")!;
    const [r, g, b] = getComputedStyle(bar)
      .backgroundColor.match(/\d+/g)!
      .map(Number);
    // #22302d: dark, whatever the theme.
    expect(r + g + b).toBeLessThan(160);
    const title = bar.querySelector("h2")!;
    expect(getComputedStyle(title).color).toBe("rgb(238, 245, 243)");
  });

  it("closes with the X, which has the focus when the reader opens, and with Escape", async () => {
    const user = userEvent.setup();
    const { onClose } = renderReader(pagesOf(2));
    await screen.findByRole("img", { name: humanText("Page 1 of 2") });
    const close = button("Close");
    expect(close).toHaveFocus();
    expect(close.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    expect(
      screen.queryByRole("button", { name: humanText("Back") }),
    ).toBeNull();
    await user.click(close);
    expect(onClose).toHaveBeenCalledTimes(1);
    pages().focus();
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("goes to the page typed in the page box, and puts it back on Escape", async () => {
    const user = userEvent.setup();
    const { onClose } = renderReader(pagesOf(5));
    await screen.findByRole("img", { name: humanText("Page 1 of 5") });
    const box = screen.getByRole("textbox", { name: humanText("Page") });
    await user.click(box);
    await user.keyboard("4{Enter}");
    await vi.waitFor(() => expect(topPage()).toBe(3));
    expect(box).toHaveValue("4");
    // The box keeps the focus with its number selected: the next number typed replaces it.
    expect(box).toHaveFocus();
    await vi.waitFor(() =>
      expect((box as HTMLInputElement).selectionStart).toBe(0),
    );
    expect((box as HTMLInputElement).selectionEnd).toBe(1);
    // Escape puts the page in view back, and leaves the reader open.
    await user.keyboard("9");
    expect(box).toHaveValue("9");
    await user.keyboard("{Escape}");
    expect(box).toHaveValue("4");
    expect(onClose).not.toHaveBeenCalled();
    // A number past the end goes to the last page; letters are not taken.
    await user.click(box);
    await user.keyboard("x99{Enter}");
    await vi.waitFor(() => expect(topPage()).toBe(4));
    expect(box).toHaveValue("5");
    await screen.findByRole("img", { name: humanText("Page 5 of 5") });
  });

  it("goes to a page with Home, End, Page Up and Page Down from the toolbar, and leaves them to the pages", async () => {
    const user = userEvent.setup();
    renderReader(pagesOf(5));
    await screen.findByRole("img", { name: humanText("Page 1 of 5") });
    const close = button("Close");
    close.focus();
    expect(fireEvent.keyDown(close, { key: "PageDown" })).toBe(false);
    await vi.waitFor(() => expect(topPage()).toBe(1));
    await user.keyboard("{End}");
    await vi.waitFor(() =>
      expect(
        screen.getByRole("textbox", { name: humanText("Page") }),
      ).toHaveValue("5"),
    );
    await user.keyboard("{Home}");
    await vi.waitFor(() => expect(topPage()).toBe(0));
    // With Ctrl, Alt, Shift or Cmd the key is the system's.
    for (const modifier of ["ctrlKey", "altKey", "shiftKey", "metaKey"])
      expect(fireEvent.keyDown(close, { key: "End", [modifier]: true })).toBe(
        true,
      );
    // In the pages the keys scroll them, as anywhere else.
    for (const key of ["Home", "End", "PageUp", "PageDown"])
      expect(fireEvent.keyDown(pages(), { key })).toBe(true);
  });

  // DocumentReader.tsx l.256, 930, 942 and 962, which the test above does not reach.
  it("goes back a page with Page Up, and leaves a key with no page to go to, or typed in the page box, to the system", async () => {
    const user = userEvent.setup();
    renderReader(pagesOf(5));
    await screen.findByRole("img", { name: humanText("Page 1 of 5") });
    const close = button("Close");
    const box = screen.getByRole("textbox", { name: humanText("Page") });
    // On the first page, Home and Page Up have nowhere to go: not taken.
    for (const key of ["Home", "PageUp"])
      expect(fireEvent.keyDown(close, { key }), key).toBe(true);
    expect(fireEvent.keyDown(close, { key: "PageDown" })).toBe(false);
    await vi.waitFor(() => expect(box).toHaveValue("2"));
    expect(fireEvent.keyDown(close, { key: "PageUp" })).toBe(false);
    await vi.waitFor(() => expect(box).toHaveValue("1"));
    // In the page box a page key is the box's own, not a page turn.
    expect(fireEvent.keyDown(box, { key: "PageDown" })).toBe(true);
    // An empty box and Enter go nowhere: the page in view stays.
    await user.click(box);
    await user.clear(box);
    await user.keyboard("{Enter}");
    expect(box).toHaveValue("1");
    expect(topPage()).toBe(0);
  });

  it("lets the keys scroll the page's text before going to the next page", async () => {
    const user = userEvent.setup();
    const lines = (index: number) =>
      Array.from(
        { length: 80 },
        (_, line) => `FAKE line ${line + 1} on page ${index + 1}`,
      ).join("\n");
    renderReader(
      vi.fn(async (index: number) => ({
        ...page(index, 5),
        text: lines(index),
      })),
    );
    await screen.findByRole("img", { name: humanText("Page 2 of 5") });
    await user.click(textToggle());
    const text = screen.getByRole("region", {
      name: humanText("Text on this page"),
    });
    expect(text.scrollHeight).toBeGreaterThan(text.clientHeight + 1);
    await user.click(text);
    for (const key of ["ArrowDown", "PageDown", "End"])
      expect(fireEvent.keyDown(text, { key })).toBe(true);
    text.scrollTop = text.scrollHeight;
    expect(fireEvent.keyDown(text, { key: "PageDown" })).toBe(false);
    // The text box stays open with the focus in it, and now holds page 2's text.
    await vi.waitFor(() =>
      expect(text).toHaveTextContent("FAKE line 1 on page 2"),
    );
    expect(text).toHaveFocus();
    expect(
      screen.getByRole("textbox", { name: humanText("Page") }),
    ).toHaveValue("2");
  });
});

describe("the reader's pages (#489)", () => {
  it("lays out every page before it is drawn, draws the nearest first, one at a time", async () => {
    const waiting: Array<{
      index: number;
      finish: (value: ViewedPage) => void;
    }> = [];
    const viewPage = vi.fn(
      (index: number) =>
        new Promise<ViewedPage>((finish) => waiting.push({ index, finish })),
    );
    renderReader(viewPage);
    await vi.waitFor(() => expect(waiting).toHaveLength(1));
    await act(async () => waiting[0].finish(page(0, 8)));
    // All eight pages have their place, in page 1's shape, before they are drawn.
    expect(sheets()).toHaveLength(8);
    const [first, ...rest] = sheets().map((sheet) =>
      sheet.getBoundingClientRect(),
    );
    for (const later of rest) {
      expect(later.width).toBe(first.width);
      expect(Math.abs(later.height - first.height)).toBeLessThanOrEqual(1);
    }
    // Then the next page, near the view; never two at once, and not the pages far below.
    await vi.waitFor(() => expect(waiting).toHaveLength(2));
    expect(waiting[1].index).toBe(1);
    await act(async () => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(waiting).toHaveLength(2);
    await act(async () => waiting[1].finish(page(1, 8)));
    await act(async () => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(viewPage.mock.calls.map(([index]) => index)).toEqual([0, 1]);
  });

  it("orders the draws from the page in view outward, within the pages near it", () => {
    expect(drawOrder(3, 0, 9)).toEqual([3, 4, 2, 5, 1]);
    expect(drawOrder(0, 0, 9)).toEqual([0, 1, 2, 3, 4]);
    expect(drawOrder(9, 6, 9)).toEqual([9, 8, 7, 6]);
    expect(drawOrder(0, 0, 0)).toEqual([0]);
  });

  it("puts the pages one under another with a gap, on a dark ground, as white paper", async () => {
    renderReader(pagesOf(3));
    await screen.findByRole("img", { name: humanText("Page 2 of 3") });
    const [one, two] = sheets().map((sheet) => sheet.getBoundingClientRect());
    expect(two.top - one.bottom).toBe(16);
    expect(Math.abs(one.left - two.left)).toBeLessThanOrEqual(0.5);
    expect(getComputedStyle(sheets()[0]).backgroundColor).toBe(
      "rgb(255, 255, 255)",
    );
    expect(getComputedStyle(pages()).backgroundColor).toBe("rgb(75, 88, 86)");
    // No Previous and Next: the pages scroll.
    expect(
      screen.queryByRole("button", {
        name: humanText(/Next page|Previous page/),
      }),
    ).toBeNull();
  });

  it("shows where the reader is in a pill over the pages, and says it once scrolling stops", async () => {
    renderReader(pagesOf(4));
    await screen.findByRole("img", { name: humanText("Page 2 of 4") });
    expect(pill()).toHaveHumanTextContent("Page 1 of 4");
    expect(pill()).toHaveAttribute("aria-hidden", "true");
    const area = pages();
    await act(async () => {
      area.scrollTop = sheets()[2].offsetTop;
      area.dispatchEvent(new Event("scroll"));
    });
    await vi.waitFor(() =>
      expect(pill()).toHaveHumanTextContent("Page 3 of 4"),
    );
    expect(
      screen.getByRole("textbox", { name: humanText("Page") }),
    ).toHaveValue("3");
    // The status line says it once the scroll has settled, not at each page passed.
    expect(screen.getByRole("status")).toHaveHumanTextContent("Page 1 of 4");
    await vi.waitFor(() =>
      expect(screen.getByRole("status")).toHaveHumanTextContent("Page 3 of 4"),
    );
    // "Text on this page" follows: it holds page 3's text now.
    await userEvent.setup().click(textToggle());
    await vi.waitFor(() =>
      expect(screen.getByText(humanText("FAKE text on page 3"))).toBeVisible(),
    );
  });

  it("keeps the page in view when zoomed", async () => {
    const user = userEvent.setup();
    renderReader(pagesOf(6));
    await screen.findByRole("img", { name: humanText("Page 2 of 6") });
    const box = screen.getByRole("textbox", { name: humanText("Page") });
    await user.click(box);
    await user.keyboard("4{Enter}");
    await vi.waitFor(() => expect(topPage()).toBe(3));
    await user.click(zoomIn());
    await user.click(zoomIn());
    // Still page 4, its top still at the column's top, at the larger size.
    expect(box).toHaveValue("4");
    const area = pages();
    const sheet = sheets()[3].getBoundingClientRect();
    expect(
      Math.abs(sheet.top - area.getBoundingClientRect().top - 16),
    ).toBeLessThanOrEqual(2);
    await user.click(zoomOut());
    await user.click(zoomOut());
    await user.click(zoomOut());
    expect(box).toHaveValue("4");
  });

  it("keeps the place when a page above is drawn in a shape of its own", async () => {
    const user = userEvent.setup();
    const waiting = new Map<number, (value: ViewedPage) => void>();
    const viewPage = vi.fn((index: number) =>
      index === 0
        ? Promise.resolve(page(0, 6))
        : new Promise<ViewedPage>((finish) => waiting.set(index, finish)),
    );
    renderReader(viewPage);
    await screen.findByRole("img", { name: humanText("Page 1 of 6") });
    await user.click(screen.getByRole("textbox", { name: humanText("Page") }));
    await user.keyboard("5{Enter}");
    await vi.waitFor(() => expect(topPage()).toBe(4));
    await vi.waitFor(() => expect(waiting.size).toBeGreaterThan(0));
    // Page 2 turns out to be a landscape page, much shorter than the others.
    for (let guard = 0; guard < 6 && !waiting.has(1); guard++) {
      const [index, finish] = waiting.entries().next().value!;
      waiting.delete(index);
      await act(async () => finish(page(index, 6)));
    }
    const finish = waiting.get(1)!;
    waiting.delete(1);
    await act(async () => finish({ ...page(1, 6), width: 1035, height: 800 }));
    expect(topPage()).toBe(4);
  });
});

describe("the reader's Details (#489)", () => {
  it("shows the imported document’s facts and keeps its page and zoom when the panel closes", async () => {
    const user = userEvent.setup();
    const { onClose } = renderReader(pagesOf(2), record, false, {
      placeLabel: "FAKE folder",
    });
    await screen.findByRole("img", { name: humanText("Page 1 of 2") });
    const pageBox = screen.getByRole("textbox", { name: humanText("Page") });
    await user.clear(pageBox);
    await user.type(pageBox, "2{Enter}");
    await vi.waitFor(() => expect(topPage()).toBe(1));
    await user.click(zoomIn());
    await waitFor(() => expect(pageBox).toHaveValue("2"));
    const details = button("Details");
    expect(details).toHaveAttribute("aria-expanded", "false");
    await user.click(details);
    expect(details).toHaveAttribute("aria-expanded", "true");
    const column = screen.getByRole("complementary", {
      name: humanText("Details"),
    });
    expect(within(column).getByText(humanText("FAKE folder"))).toBeVisible();
    expect(within(column).getByText(humanText(/^2\sKB$/))).toBeVisible();
    expect(within(column).getByText("Test result")).toBeVisible();
    expect(within(column).getByText("Unverified")).toBeVisible();
    expect(within(column).getByText("Manual import")).toBeVisible();
    expect(within(column).getByText("Date added")).toBeVisible();
    expect(within(column).getAllByRole("button")).toHaveLength(1);
    // Beside the pages, not over them.
    expect(column.getBoundingClientRect().left).toBeGreaterThanOrEqual(
      pages().getBoundingClientRect().right - 1,
    );
    await user.click(
      within(column).getByRole("button", {
        name: humanText("Close the details"),
      }),
    );
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(details).toHaveFocus();
    await waitFor(() => expect(pageBox).toHaveValue("2"));
    expect(button("125%, fit width")).toBe(fit());
    expect(pages().scrollTop).toBeGreaterThan(0);
    expect(onClose).not.toHaveBeenCalled();
  });
});

// The phone (Ben, 9 Dec): Details, Save a copy and the size go in a More menu, the summary is a
// tab, and every target is 44px.
describe("the reader on a phone (#489)", () => {
  it("keeps the title, More and Close in the bar, 44px each, and the rest in the More menu", async () => {
    const user = userEvent.setup();
    const onSaveCopy = vi.fn();
    await atSize(390, 844, async () => {
      const { onClose } = renderReader(pagesOf(3), record, false, {
        onSaveCopy,
      });
      await screen.findByRole("img", { name: humanText("Page 1 of 3") });
      const bar = document.querySelector<HTMLElement>(".native-reader-bar")!;
      const controls = within(bar).getAllByRole("button");
      expect(
        controls.map((control) => control.getAttribute("aria-label")),
      ).toEqual(["More", "Close"]);
      for (const control of controls) {
        const shape = control.getBoundingClientRect();
        expect(shape.height).toBeGreaterThanOrEqual(44);
        expect(shape.width).toBeGreaterThanOrEqual(44);
      }
      expect(bar.scrollWidth).toBeLessThanOrEqual(bar.clientWidth);
      // The pages fill the width, 8px from its edges, with the pill over them.
      expect(sheets()[0].getBoundingClientRect().left).toBeLessThanOrEqual(9);
      expect(pill()).toBeVisible();
      // The menu: its first item takes the focus, the arrows move in it, Escape closes it only.
      const more = button("More");
      await user.click(more);
      const menu = screen.getByRole("menu", { name: humanText("More") });
      const items = within(menu).getAllByRole("menuitem");
      expect(items.map((item) => visibleText(item.textContent ?? ""))).toEqual([
        "Details",
        "Save a copy",
        "Zoom in",
        "Zoom out",
        "100%, fit width",
      ]);
      expect(items[0]).toHaveFocus();
      for (const item of items)
        expect(item.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
      await user.keyboard("{ArrowDown}");
      expect(items[1]).toHaveFocus();
      await user.keyboard("{ArrowUp}{ArrowUp}");
      expect(items.at(-1)).toHaveFocus();
      // Zoom out and Fit width are listed as unavailable at their bound, and still reachable.
      expect(items[4]).toHaveAttribute("aria-disabled", "true");
      await user.keyboard("{Escape}");
      expect(screen.queryByRole("menu")).toBeNull();
      expect(more).toHaveFocus();
      expect(onClose).not.toHaveBeenCalled();
      await user.click(more);
      await user.click(
        screen.getByRole("menuitem", { name: humanText("Save a copy") }),
      );
      expect(onSaveCopy).toHaveBeenCalledTimes(1);
      expect(screen.queryByRole("menu")).toBeNull();
      // Details takes the pages' place, with its own Close back to More.
      await user.click(more);
      await user.click(
        screen.getByRole("menuitem", { name: humanText("Details") }),
      );
      expect(
        screen.getByRole("heading", { name: humanText("Details") }),
      ).toHaveFocus();
      expect(
        screen.queryByRole("region", { name: humanText("Document pages") }),
      ).toBeNull();
      await user.click(button("Close the details"));
      expect(pages()).toBeVisible();
      expect(more).toHaveFocus();
    });
  });

  it("closes the menu on a tap outside it", async () => {
    const user = userEvent.setup();
    await atSize(390, 844, async () => {
      renderReader(pagesOf(2), record, false, { onSaveCopy: vi.fn() });
      await screen.findByRole("img", { name: humanText("Page 1 of 2") });
      await user.click(button("More"));
      expect(screen.getByRole("menu")).toBeVisible();
      await user.click(pages());
      expect(screen.queryByRole("menu")).toBeNull();
    });
  });
});

// Touch gestures on the pages (#48): two fingers zoom, two quick taps zoom in and back. The
// Playwright journey (tests/reader-pinch.spec.ts) drives a real page; these run the handlers on
// real TouchEvents so that each branch is counted and a refactor of them is caught in unit time.
describe("the reader's touch gestures (#48)", () => {
  const touch = (target: Element, [x, y]: [number, number], id: number) =>
    new Touch({ identifier: id, target, clientX: x, clientY: y });

  /** Dispatch one touch event: `held` are the fingers still down, `moved` the ones that changed. */
  async function send(
    target: Element,
    type: "touchstart" | "touchmove" | "touchend" | "touchcancel",
    held: [number, number][],
    moved: [number, number][] = held,
  ) {
    const event = new TouchEvent(type, {
      bubbles: true,
      cancelable: true,
      touches: held.map((point, index) => touch(target, point, index)),
      changedTouches: moved.map((point, index) => touch(target, point, index)),
    });
    await act(async () => {
      target.dispatchEvent(event);
    });
    return event;
  }

  async function openReader() {
    const reader = renderReader();
    await screen.findByRole("img", { name: humanText("Page 1 of 1") });
    return { ...reader, area: pages() };
  }

  const percent = (value: string) =>
    expect(fit()).toHaveHumanTextContent(value);

  /** One quick tap (down and up at the same spot). */
  async function tap(area: Element, at: [number, number]) {
    await send(area, "touchstart", [at]);
    await send(area, "touchend", [], [at]);
  }

  it("zooms with the spread of two fingers, and never past the largest zoom", async () => {
    const { area } = await openReader();
    await send(area, "touchstart", [
      [100, 200],
      [200, 200],
    ]);
    // The fingers spread to twice the distance: twice the zoom.
    const moving = await send(area, "touchmove", [
      [50, 200],
      [250, 200],
    ]);
    percent("200%");
    // The page does not scroll under a two-finger move.
    expect(moving.defaultPrevented).toBe(true);
    await send(area, "touchmove", [
      [-400, 200],
      [900, 200],
    ]);
    percent("400%");
    await send(area, "touchend", [], [[-400, 200]]);
    await send(area, "touchend", [], [[900, 200]]);
    percent("400%");
  });

  it("settles a pinch that ends near the fitted size on the fitted size", async () => {
    const { area } = await openReader();
    await send(area, "touchstart", [
      [100, 200],
      [200, 200],
    ]);
    await send(area, "touchmove", [
      [99, 200],
      [202, 200],
    ]);
    percent("103%");
    await send(area, "touchend", [[99, 200]], [[202, 200]]);
    percent("100%");
  });

  it("changes nothing when two fingers move together, and leaves a later zoom no stale anchor", async () => {
    const { area } = await openReader();
    await send(area, "touchstart", [
      [100, 200],
      [200, 200],
    ]);
    const moving = await send(area, "touchmove", [
      [120, 210],
      [220, 210],
    ]);
    // Still taken from the browser, so the page and the fingers stay together.
    expect(moving.defaultPrevented).toBe(true);
    percent("100%");
    await send(area, "touchend", [[120, 210]], [[220, 210]]);
    percent("100%");
  });

  it("ignores a one-finger move and a move that has no pinch behind it", async () => {
    const { area } = await openReader();
    const lone = await send(area, "touchmove", [[100, 200]]);
    expect(lone.defaultPrevented).toBe(false);
    await send(area, "touchstart", [[100, 200]]);
    const sliding = await send(area, "touchmove", [[100, 320]]);
    // One finger scrolls the page the browser's own way.
    expect(sliding.defaultPrevented).toBe(false);
    percent("100%");
  });

  it("zooms in on a double tap, and back to the fitted size on the next", async () => {
    const { area } = await openReader();
    await tap(area, [150, 220]);
    percent("100%");
    await tap(area, [152, 222]);
    percent("200%");
    await tap(area, [150, 220]);
    await tap(area, [151, 221]);
    percent("100%");
  });

  it("does not zoom on one tap, on two taps far apart, or on a touch that moved", async () => {
    const { area } = await openReader();
    await tap(area, [100, 100]);
    percent("100%");
    // The second tap is nowhere near the first.
    await tap(area, [400, 400]);
    percent("100%");
    // A finger that slid (a scroll) is not a tap, and forgets the tap before it.
    await tap(area, [100, 100]);
    await send(area, "touchstart", [[100, 100]]);
    await send(area, "touchend", [], [[100, 190]]);
    await tap(area, [100, 100]);
    percent("100%");
  });

  it("does not take a slow touch for a tap", async () => {
    const { area } = await openReader();
    await send(area, "touchstart", [[100, 100]]);
    await new Promise((resolve) => setTimeout(resolve, 350));
    await send(area, "touchend", [], [[100, 100]]);
    await tap(area, [100, 100]);
    percent("100%");
  });

  it("does not take the lift of a pinch, or of a cancelled touch, for a tap", async () => {
    const { area } = await openReader();
    await tap(area, [100, 100]);
    // A second finger lands: a pinch, never a tap, and the first tap is forgotten.
    await send(area, "touchstart", [
      [100, 100],
      [200, 100],
    ]);
    await send(area, "touchend", [[100, 100]], [[200, 100]]);
    await send(area, "touchend", [], [[100, 100]]);
    await tap(area, [100, 100]);
    percent("100%");
  });

  it("does not take a cancelled touch for the first tap of a double tap", async () => {
    const { area } = await openReader();
    // The system cancelling a touch is not a lift: nothing is recorded, so one tap after it
    // is a first tap and not a second.
    await send(area, "touchstart", [[100, 100]]);
    await send(area, "touchcancel", [], [[100, 100]]);
    await tap(area, [100, 100]);
    percent("100%");
  });

  it("forgets a tap when a third finger lands, and a lift with nothing recorded", async () => {
    const { area } = await openReader();
    await tap(area, [100, 100]);
    await send(area, "touchstart", [
      [100, 100],
      [200, 100],
      [300, 100],
    ]);
    await send(area, "touchend", [], []);
    await tap(area, [100, 100]);
    percent("100%");
  });

  it("lets the page follow the fingers when two move together on a zoomed page", async () => {
    const { area } = await openReader();
    await tap(area, [150, 220]);
    await tap(area, [150, 220]);
    percent("200%");
    const before = area.scrollLeft;
    await send(area, "touchstart", [
      [150, 100],
      [250, 100],
    ]);
    await send(area, "touchmove", [
      [100, 100],
      [200, 100],
    ]);
    // The fingers moved 50 px left; the pages move with them.
    expect(area.scrollLeft).toBeGreaterThan(before);
    percent("200%");
  });
});
