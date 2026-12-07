import {
  render,
  screen,
  waitFor,
  act,
  fireEvent,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, onTestFinished, vi } from "vitest";
import { humanText, humanValue, visibleText } from "../test/humanText";
import { page } from "vitest/browser";
import { PortalDocuments } from "./PortalDocuments";
import type {
  PortalApprovalCheck,
  VaultBridge,
  VaultSnapshot,
  PortalLinkSummary,
} from "../vault";
import { vaultErrorMessage } from "../vault";
import { LOCALES, setLocaleOverride, translate, resolveText } from "../i18n";
import {
  PortalWaits,
  type ApprovalPoll,
  type PollApproval,
} from "./useApprovalPolling";

const deviceCode = "Ebz2sH2jVoqcdFhl1BmIOBRm1xuT-zW5bvFBcCeERPY";
const fingerprint = "11".repeat(32);
const link: PortalLinkSummary = {
  id: "fake-link",
  portalBase: "https://portal.example.test/patient",
  deviceName: "myCarlos on Windows",
  profileId: null,
  clinicName: "FAKE Clinic",
  fingerprints: [],
  incomplete: false,
  deviceKeyId: deviceCode,
  deviceFingerprint: fingerprint,
  approvalRequested: true,
  clinicApproved: false,
};
const snapshot: VaultSnapshot = {
  capture: { epoch: "00000000-0000-4000-8000-000000000185", sequence: 1 },
  profiles: [
    { id: "fake-person", displayName: "FAKE Patient", createdAtMs: 1 },
  ],
  folders: [],
  records: [],
  recovery: null,
  portalLinkingEnabled: true,
  portalLinks: [link],
};
function fixture(
  overrides: Partial<Parameters<typeof PortalDocuments>[0]> = {},
  bridgeExtra: Record<string, unknown> = {},
) {
  const bridge = {
    platform: vi.fn().mockResolvedValue("windows"),
    linkPortal: vi
      .fn()
      .mockRejectedValue({ code: "portal_link_code_rejected" }),
    connectPortal: vi
      .fn()
      .mockRejectedValue({ code: "portal_link_code_rejected" }),
    checkDocuments: vi
      .fn()
      .mockResolvedValue({ added: 0, refused: 0, receiptsPending: 0 }),
    requestDeviceApproval: vi.fn().mockResolvedValue(undefined),
    restartDeviceApproval: vi.fn().mockResolvedValue(undefined),
    submitApprovalCode: vi.fn().mockResolvedValue(undefined),
    removePortalLink: vi.fn().mockResolvedValue(undefined),
    ...bridgeExtra,
    stopCheckingPortalLink: vi.fn().mockResolvedValue(undefined),
    removeIncompletePortalLinks: vi.fn().mockResolvedValue(2),
  } as unknown as VaultBridge;
  const refresh = vi.fn().mockResolvedValue(snapshot);
  const failures: unknown[] = [];
  const run = async (operation: () => Promise<void>) => {
    try {
      await operation();
    } catch (error) {
      failures.push(error);
    }
  };
  const props = {
    bridge,
    snapshot,
    busy: false,
    readOnly: false,
    refresh,
    run,
    setNotice: vi.fn(),
    ...overrides,
  };
  return { ...render(<PortalDocuments {...props} />), props, bridge, failures };
}

/** No clinic linked yet: the link form is on the panel (#145). */
const unlinkedSnapshot: VaultSnapshot = { ...snapshot, portalLinks: [] };

async function fillConnectForm() {
  const user = userEvent.setup();
  await user.type(
    screen.getByLabelText("Portal HTTPS address"),
    "https://portal.example.test/patient",
  );
  await user.type(screen.getByLabelText("Linking code"), "01234567-89ABCDEFGH");
  return screen
    .getByRole("button", { name: "Connect and request approval" })
    .closest("form")!;
}

type ConnectResult = Awaited<
  ReturnType<NonNullable<VaultBridge["connectPortal"]>>
>;
function pendingConnect() {
  let finish!: (value: ConnectResult) => void;
  const promise = new Promise<ConnectResult>((resolve) => {
    finish = resolve;
  });
  return { promise, finish };
}

const noticeCalls = (
  setNotice: Parameters<typeof PortalDocuments>[0]["setNotice"],
) =>
  humanValue(
    vi.mocked(setNotice).mock.calls.map(([value]) => [resolveText(value)]),
  );

describe("native clinic document controls", () => {
  it("uses one explicit composite action and never separately relinks or grants approval", async () => {
    const initial = { ...snapshot, portalLinks: [] };
    const { bridge, props, rerender } = fixture({ snapshot: initial });
    vi.mocked(bridge.connectPortal!).mockResolvedValue({
      link,
      approvalError: null,
    });
    vi.mocked(props.refresh).mockImplementation(async () => {
      rerender(<PortalDocuments {...props} snapshot={snapshot} />);
      return snapshot;
    });
    const form = await fillConnectForm();
    await act(async () => {
      fireEvent.submit(form);
    });
    await waitFor(() =>
      expect(noticeCalls(props.setNotice)).toContainEqual([
        "Device linked. Its approval status is shown in Security, under Connected clinics.",
      ]),
    );
    expect(bridge.connectPortal).toHaveBeenCalledOnce();
    expect(bridge.linkPortal).not.toHaveBeenCalled();
    expect(bridge.requestDeviceApproval).not.toHaveBeenCalled();
    expect(bridge.restartDeviceApproval).not.toHaveBeenCalled();
    // The portal answered the request, so the card says the clinic has it
    // (#131), and never that the device is approved.
    expect(
      screen.getByText(
        "Your clinic has the approval request. Waiting for clinic staff to approve this device.",
      ),
    ).toBeVisible();
    expect(
      screen.queryByText("The clinic approved this device."),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText("Full device fingerprint")).toHaveValue(
      fingerprint,
    );
  });

  it("clears the code before HTTP completion and coalesces repeated form callbacks", async () => {
    const { bridge } = fixture({ snapshot: unlinkedSnapshot });
    const pending = pendingConnect();
    vi.mocked(bridge.connectPortal!).mockReturnValue(pending.promise);
    const form = await fillConnectForm();
    await act(async () => {
      fireEvent.submit(form);
      fireEvent.submit(form);
    });
    await waitFor(() => expect(bridge.connectPortal).toHaveBeenCalledOnce());
    expect(screen.getByLabelText("Linking code")).toHaveValue("");
    expect(
      screen.getByRole("button", { name: "Connect and request approval" }),
    ).toBeDisabled();
    expect(
      screen.getByText("Connecting and requesting clinic approval…"),
    ).toBeVisible();
    await act(async () => pending.finish({ link, approvalError: null }));
    await act(async () => {
      fireEvent.submit(form);
    });
    expect(bridge.connectPortal).toHaveBeenCalledOnce();
    expect(bridge.linkPortal).not.toHaveBeenCalled();
  });

  it("keeps a completed link after approval failure and retries only its saved request", async () => {
    const initial = { ...snapshot, portalLinks: [] };
    const { bridge, props, rerender } = fixture({ snapshot: initial });
    vi.mocked(bridge.connectPortal!).mockResolvedValue({
      link,
      approvalError: {
        code: "portal_link_incomplete",
        message: "FAKE lost reply",
      },
    });
    vi.mocked(props.refresh).mockImplementation(async () => {
      rerender(<PortalDocuments {...props} snapshot={snapshot} />);
      return snapshot;
    });
    const submittedForm = await fillConnectForm();
    await act(async () => {
      fireEvent.submit(submittedForm);
    });
    await waitFor(() =>
      expect(noticeCalls(props.setNotice)).toContainEqual([
        "The portal request could not be completed. Check your connection and device clock, then try again. Device linked. Its approval status in Security, under Connected clinics, says what to do next.",
      ]),
    );
    await userEvent
      .setup()
      .click(
        screen.getByRole("button", { name: "Retry saved approval request" }),
      );
    expect(bridge.requestDeviceApproval).toHaveBeenCalledWith(link.id);
    expect(bridge.requestDeviceApproval).toHaveBeenCalledOnce();
    expect(bridge.connectPortal).toHaveBeenCalledOnce();
    expect(bridge.linkPortal).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Device code")).toHaveValue(deviceCode);
  });

  it.each([
    [
      "approval_refused",
      "The clinic refused this device approval request. Contact your clinic for next steps.",
      "portal.approvalRefused",
    ],
    [
      "approval_contact_clinic",
      "Clinic approval needs to be checked. Contact your clinic for next steps.",
      "portal.approvalContact",
    ],
    [
      "approval_expired",
      "This approval request expired. To ask again for this device, go to Security, under Connected clinics.",
      "portal.approvalExpired",
    ],
    [
      "approval_cancelled",
      "This approval request was cancelled. Check for updates before starting a new request.",
      "portal.approvalCancelled",
    ],
    [
      "portal_link_incomplete",
      "The portal request could not be completed. Check your connection and device clock, then try again.",
      "portal.errorIncomplete",
    ],
    ["FAKE_unknown_approval", "FAKE approval outcome", null],
  ] as const)(
    "keeps the specific %s reason before matching saved-link guidance",
    async (code, reason, reasonKey) => {
      const initial = { ...snapshot, portalLinks: [] };
      const savedLink: PortalLinkSummary = {
        ...link,
        approvalStatus:
          code === "approval_expired"
            ? "expired"
            : code === "approval_cancelled"
              ? "cancelled"
              : code === "portal_link_incomplete" ||
                  code === "FAKE_unknown_approval"
                ? "pending"
                : "refused",
      };
      const next = { ...snapshot, portalLinks: [savedLink] };
      const { bridge, props, rerender } = fixture({ snapshot: initial });
      vi.mocked(bridge.connectPortal!).mockResolvedValue({
        link: savedLink,
        approvalError: { code, message: "FAKE approval outcome" },
      });
      vi.mocked(props.refresh).mockImplementation(async () => {
        rerender(<PortalDocuments {...props} snapshot={next} />);
        return next;
      });
      const form = await fillConnectForm();
      await act(async () => fireEvent.submit(form));
      const guidance =
        "Device linked. Its approval status in Security, under Connected clinics, says what to do next.";
      await waitFor(() =>
        expect(noticeCalls(props.setNotice)).toContainEqual([
          `${reason} ${guidance}`,
        ]),
      );
      expect(bridge.connectPortal).toHaveBeenCalledOnce();
      expect(bridge.linkPortal).not.toHaveBeenCalled();
      expect(screen.getByLabelText("Device code")).toHaveValue(deviceCode);
      try {
        for (const locale of LOCALES) {
          act(() => setLocaleOverride(locale));
          const notice = vi.mocked(props.setNotice).mock.calls.at(-1)![0];
          expect(resolveText(notice)).toBe(
            `${reasonKey ? translate(locale, reasonKey) : reason} ${translate(locale, "portal.linkedApprovalIssue")}`,
          );
        }
      } finally {
        act(() => setLocaleOverride("en"));
      }
    },
  );

  it("keeps initial link loss visibly incomplete without pretending that it can resume", async () => {
    const initial = { ...snapshot, portalLinks: [] };
    const incomplete = {
      ...snapshot,
      portalLinks: [
        {
          ...link,
          incomplete: true,
          clinicName: null,
          approvalRequested: false,
        },
      ],
    };
    const { bridge, props, rerender } = fixture({ snapshot: initial });
    vi.mocked(bridge.connectPortal!).mockRejectedValue({
      code: "portal_link_incomplete",
    });
    vi.mocked(props.refresh).mockImplementation(async () => {
      rerender(<PortalDocuments {...props} snapshot={incomplete} />);
      return incomplete;
    });
    const submittedForm = await fillConnectForm();
    await act(async () => {
      fireEvent.submit(submittedForm);
    });
    // The attempt is kept, and listed with the earlier attempts: focus goes
    // to the button that shows them.
    const earlier = await screen.findByRole("button", {
      name: translate("en", "portal.earlierShow", { count: 1 }),
    });
    await waitFor(() => expect(earlier).toHaveFocus());
    expect(earlier).toHaveAttribute("aria-expanded", "false");
    expect(
      screen.queryByText(translate("en", "portal.incomplete")),
    ).not.toBeInTheDocument();
    fireEvent.click(earlier);
    expect(earlier).toHaveAttribute("aria-expanded", "true");
    expect(earlier).toHaveAccessibleName("Hide earlier attempts");
    expect(
      screen.getByText(translate("en", "portal.incomplete")),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Retry saved approval request" }),
    ).not.toBeInTheDocument();
    expect(bridge.requestDeviceApproval).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Device code")).toHaveValue(deviceCode);
  });

  it("lists only working links; earlier attempts and device details wait behind buttons", async () => {
    const attempt = (id: string): PortalLinkSummary => ({
      ...link,
      id,
      incomplete: true,
      clinicName: null,
      approvalRequested: false,
      deviceKeyId: `FAKE_${id}`,
    });
    fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [attempt("first-try"), link, attempt("second-try")],
      },
    });
    const user = userEvent.setup();
    const incomplete = translate("en", "portal.incomplete");
    expect(
      screen.getAllByRole("heading", { level: 3 }).map((h) => h.textContent),
    ).toEqual(["FAKE Clinic"]);
    expect(screen.queryByText(incomplete)).not.toBeInTheDocument();
    // The device code and fingerprint wait behind Show device details.
    expect(screen.getByLabelText("Device code")).not.toBeVisible();
    await user.click(screen.getByText("Show device details"));
    await waitFor(() =>
      expect(screen.getByLabelText("Device code")).toBeVisible(),
    );
    expect(screen.getByLabelText("Device code")).toHaveValue(deviceCode);
    expect(screen.getByText("Hide device details")).toBeVisible();
    const earlier = screen.getByRole("button", {
      name: translate("en", "portal.earlierShow", { count: 2 }),
    });
    expect(earlier).toHaveAttribute("aria-expanded", "false");
    await user.click(earlier);
    expect(earlier).toHaveAttribute("aria-expanded", "true");
    expect(earlier).toHaveAccessibleName("Hide earlier attempts");
    expect(screen.getAllByText(incomplete)).toHaveLength(2);
    await user.click(earlier);
    expect(screen.queryByText(incomplete)).not.toBeInTheDocument();
  });

  it("tells two cards for the same address apart by device name and the day linked (#160)", async () => {
    const day = (iso: string) => new Date(iso).getTime();
    const second: PortalLinkSummary = {
      ...link,
      id: "second-link",
      deviceName: "FAKE reception desktop",
      deviceKeyId: "FAKE_second",
      linkedAtMs: day("2026-11-12T12:00:00Z"),
    };
    fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [
          { ...link, linkedAtMs: day("2026-10-03T12:00:00Z") },
          second,
        ],
      },
    });
    const cards = screen
      .getAllByRole("heading", { level: 3 })
      .map((heading) => heading.closest(".portal-link") as HTMLElement);
    expect(cards).toHaveLength(2);
    const lines = cards.map(
      (card) => card.querySelector(".portal-device-line")!.textContent,
    );
    // Same clinic, same address; the lines differ, and each names its device and day.
    expect(lines[0]).not.toBe(lines[1]);
    expect(lines[0]).toContain("myCarlos on Windows");
    expect(lines[0]).toMatch(/Oct\w* 3, 2026/);
    expect(lines[1]).toContain("FAKE reception desktop");
    expect(lines[1]).toMatch(/Nov\w* 12, 2026/);
  });

  it("shows only the device name when the link's day is not known", () => {
    fixture({ snapshot: { ...snapshot, portalLinks: [link] } });
    expect(
      document.querySelector(".portal-device-line")!.textContent,
    ).toContain("myCarlos on Windows");
    expect(
      document.querySelector(".portal-device-line")!.textContent,
    ).not.toMatch(/linked/);
  });

  it("lists a device a check found removed with the earlier attempts, for the session", async () => {
    const approved: PortalLinkSummary = {
      ...link,
      clinicApproved: true,
      approvalStatus: "accepted",
    };
    const waits = new PortalWaits();
    const { bridge } = fixture({
      snapshot: { ...snapshot, portalLinks: [approved] },
      waits,
    });
    vi.mocked(bridge.checkDocuments!).mockResolvedValue({
      added: 0,
      refused: 0,
      receiptsPending: 0,
      issues: [
        {
          linkId: approved.id,
          clinicName: "FAKE Clinic",
          code: "portal_device_removed",
        },
      ],
    });
    expect(screen.getByRole("heading", { name: "FAKE Clinic" })).toBeVisible();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Check for new documents" }));
    expect(
      await screen.findByRole("button", {
        name: translate("en", "portal.earlierShow", { count: 1 }),
      }),
    ).toBeVisible();
    expect(
      screen.queryByRole("heading", { name: "FAKE Clinic" }),
    ).not.toBeInTheDocument();
    expect(waits.isRemoved(approved.id)).toBe(true);
    // Never saved: a lock forgets it with the waits.
    waits.clear();
    expect(waits.isRemoved(approved.id)).toBe(false);
  });

  it("still reports a completion after the clinic view unmounts", async () => {
    const { bridge, props, unmount } = fixture({ snapshot: unlinkedSnapshot });
    const pending = pendingConnect();
    vi.mocked(bridge.connectPortal!).mockReturnValue(pending.promise);
    const submittedForm = await fillConnectForm();
    await act(async () => {
      fireEvent.submit(submittedForm);
    });
    await waitFor(() => expect(bridge.connectPortal).toHaveBeenCalledOnce());
    unmount();
    await act(async () => pending.finish({ link, approvalError: null }));
    // The link exists whether or not the view is open: the patient is told
    // wherever they are. (The app clears the line when clinic work starts.)
    expect(props.setNotice).toHaveBeenCalledOnce();
    expect(noticeCalls(props.setNotice)).toEqual([
      [
        "Device linked. Its approval status is shown in Security, under Connected clinics.",
      ],
    ]);
  });

  it.each(["copied", "copyFailed"] as const)(
    "updates settled device-code %s feedback when the language changes",
    async (result) => {
      const user = userEvent.setup();
      const copy = vi.spyOn(navigator.clipboard, "writeText");
      if (result === "copied") copy.mockResolvedValue(undefined);
      else
        copy.mockRejectedValue(
          new DOMException("FAKE clipboard denied", "NotAllowedError"),
        );
      try {
        fixture();
        // The device code and Copy wait behind Show device details (#166).
        await user.click(screen.getByText("Show device details"));
        await user.click(
          screen.getByRole("button", { name: "Copy device code" }),
        );
        const status = screen.getByRole("status");
        await waitFor(() =>
          expect(status).toHaveTextContent(translate("en", `portal.${result}`)),
        );
        expect(copy).toHaveBeenCalledExactlyOnceWith(deviceCode);

        act(() => setLocaleOverride("fr"));
        expect(
          screen.getByRole("button", { name: translate("fr", "portal.copy") }),
        ).toBeVisible();
        expect(status).toHaveTextContent(translate("fr", `portal.${result}`));
        expect(status).not.toHaveTextContent(
          translate("en", `portal.${result}`),
        );
        expect(
          screen.getByLabelText(translate("fr", "portal.deviceCode")),
        ).toHaveValue(deviceCode);
        expect(
          screen.getByLabelText(translate("fr", "portal.fingerprint")),
        ).toHaveValue(fingerprint);
        act(() => setLocaleOverride("en"));
        expect(status).toHaveTextContent(translate("en", `portal.${result}`));
        expect(copy).toHaveBeenCalledOnce();
      } finally {
        copy.mockRestore();
      }
    },
  );

  it("updates copy guidance without a clipboard API when the language changes", async () => {
    const user = userEvent.setup();
    const descriptor = Object.getOwnPropertyDescriptor(navigator, "clipboard")!;
    const copy = vi.spyOn(navigator.clipboard, "writeText");
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      get: () => undefined,
    });
    try {
      fixture();
      await user.click(
        screen.getByRole("button", { name: "Copy device code" }),
      );
      const status = screen.getByRole("status");
      expect(status).toHaveTextContent(translate("en", "portal.copyFailed"));
      act(() => setLocaleOverride("fr"));
      expect(status).toHaveTextContent(translate("fr", "portal.copyFailed"));
      expect(
        screen.getByLabelText(translate("fr", "portal.deviceCode")),
      ).toHaveValue(deviceCode);
      expect(
        screen.getByLabelText(translate("fr", "portal.fingerprint")),
      ).toHaveValue(fingerprint);
      act(() => setLocaleOverride("en"));
      expect(status).toHaveTextContent(translate("en", "portal.copyFailed"));
      expect(screen.getByLabelText("Device code")).toHaveValue(deviceCode);
      expect(screen.getByLabelText("Full device fingerprint")).toHaveValue(
        fingerprint,
      );
      expect(copy).not.toHaveBeenCalled();
    } finally {
      Object.defineProperty(navigator, "clipboard", descriptor);
      copy.mockRestore();
    }
  });

  it("keeps all clinic controls hidden when native capability is off", async () => {
    const { container, bridge } = fixture({
      snapshot: { ...snapshot, portalLinkingEnabled: false },
    });
    expect(container).toBeEmptyDOMElement();
    expect(bridge.linkPortal).not.toHaveBeenCalled();
    expect(bridge.checkDocuments).not.toHaveBeenCalled();
    if (import.meta.env.VITE_CAPTURE_PORTAL_UI === "1")
      await page.screenshot({ path: "portal-disabled-before.png" });
  });
  it("does not imply a clinic request was sent before the intent is saved", () => {
    const { bridge } = fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [{ ...link, approvalRequested: false }],
      },
    });
    expect(
      screen.getByText(
        "Request clinic approval to receive documents on this device.",
      ),
    ).toBeVisible();
    expect(
      screen.queryByText(
        "Approval request saved. Check for updates or send it again.",
      ),
    ).not.toBeInTheDocument();
    expect(bridge.requestDeviceApproval).not.toHaveBeenCalled();
  });
  it("shows the complete selectable actual-device identifiers while approval is pending", async () => {
    fixture();
    expect(screen.getByLabelText("Device code")).toHaveValue(deviceCode);
    expect(screen.getByLabelText("Full device fingerprint")).toHaveValue(
      fingerprint,
    );
    expect(
      screen.getByText(
        "Approval request saved. Check for updates or send it again.",
      ),
    ).toBeVisible();
    expect(
      screen.queryByText("The clinic approved this device."),
    ).not.toBeInTheDocument();
    const user = userEvent.setup();
    await user.click(screen.getByLabelText("Device code"));
    const input = screen.getByLabelText("Device code") as HTMLInputElement;
    expect(input.selectionEnd! - input.selectionStart!).toBe(deviceCode.length);
    if (import.meta.env.VITE_CAPTURE_PORTAL_UI === "1") {
      const section = screen.getByRole("region", { name: "Connected clinics" });
      await page.viewport(1100, Math.ceil(section.scrollHeight) + 50);
      await page
        .getByRole("region", { name: "Connected clinics" })
        .screenshot({ path: "portal-pending-after.png" });
    }
    await page.viewport(360, 780);
    const oldSize = document.documentElement.style.fontSize;
    try {
      document.documentElement.style.fontSize = "200%";
      expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(360);
      const field = screen.getByLabelText(
        "Full device fingerprint",
      ) as HTMLTextAreaElement;
      expect(field.scrollHeight).toBeLessThanOrEqual(field.clientHeight + 2);
      if (import.meta.env.VITE_CAPTURE_PORTAL_UI === "1") {
        const section = screen.getByRole("region", {
          name: "Connected clinics",
        });
        await page.viewport(360, Math.ceil(section.scrollHeight) + 50);
        await page
          .getByRole("region", { name: "Connected clinics" })
          .screenshot({ path: "portal-pending-narrow-200.png" });
      }
    } finally {
      document.documentElement.style.fontSize = oldSize;
      await page.viewport(1100, 760);
    }
  });
  it("tells the person that the clinic sees the device name, in every language", async () => {
    // The portal stores this free text (audit of what myCarlos sends, F1): the help sits
    // under the field, is read with it, and asks for a device name, not a person's name.
    const bridge = {
      platform: vi.fn().mockResolvedValue("windows"),
      linkPortal: vi.fn(),
      connectPortal: vi.fn(),
      checkDocuments: vi.fn(),
    } as unknown as VaultBridge;
    const { unmount } = fixture({ bridge, snapshot: unlinkedSnapshot });
    const input = screen.getByLabelText("Name for this device");
    const help = screen.getByText(
      "The clinic sees this name. Use something like “Kitchen laptop”, not a person’s name.",
    );
    expect(input).toHaveAccessibleDescription(help.textContent ?? "");
    // The help is not part of the field's name.
    expect(input).toHaveAccessibleName("Name for this device");
    unmount();
    // One plain sentence in every language, read from the catalogue itself: a missing
    // variable would otherwise be quietly filled in by the translator.
    const catalogues = import.meta.glob("/src/i18n/locales/fluent/*.ftl", {
      query: "?raw",
      import: "default",
      eager: true,
    }) as Record<string, string>;
    for (const locale of LOCALES) {
      const source = catalogues[`/src/i18n/locales/fluent/${locale}.ftl`];
      const lines = source.split("\n");
      const at = lines.findIndex((line) =>
        line.startsWith("portal-deviceNameHelp ="),
      );
      expect(at, `${locale} has the help`).toBeGreaterThan(-1);
      const sentence = lines[at].slice(lines[at].indexOf("=") + 1).trim();
      expect(sentence, locale).not.toBe("");
      expect(sentence, locale).not.toMatch(/[{}$]/);
      // One sentence on one line: the next line is blank, not a continuation.
      expect(lines[at + 1], locale).toBe("");
      expect(translate(locale, "portal.deviceNameHelp"), locale).toBe(sentence);
    }
  });
  it("keeps a device name typed before platform detection finishes and submits that name", async () => {
    let detect!: (platform: string) => void;
    const platform = vi.fn(
      () =>
        new Promise<string>((resolve) => {
          detect = resolve;
        }),
    );
    // #136: the form links and asks for approval in one native call.
    const connectPortal = vi
      .fn()
      .mockResolvedValue({ link, approvalError: null });
    const bridge = {
      platform,
      linkPortal: vi.fn(),
      connectPortal,
      checkDocuments: vi.fn(),
    } as unknown as VaultBridge;
    // No clinic linked yet, so the form is on the panel (#145).
    const { props } = fixture({ bridge, snapshot: unlinkedSnapshot });
    const user = userEvent.setup();
    expect(platform).toHaveBeenCalledOnce();
    const device = screen.getByLabelText("Name for this device");
    expect(device).toHaveValue("myCarlos");
    await user.clear(device);
    await user.type(device, "FAKE waiting room laptop");
    expect(device).toHaveValue("FAKE waiting room laptop");
    expect(connectPortal).not.toHaveBeenCalled();
    await act(async () => detect("windows"));
    expect(screen.getByLabelText("Name for this device")).toHaveValue(
      "FAKE waiting room laptop",
    );
    await user.type(
      screen.getByLabelText("Portal HTTPS address"),
      "https://portal.example.test/patient",
    );
    await user.type(
      screen.getByLabelText("Linking code"),
      "01234567-89ABCDEFGH",
    );
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    await waitFor(() => expect(props.refresh).toHaveBeenCalledOnce());
    expect(bridge.linkPortal).not.toHaveBeenCalled();
    expect(connectPortal).toHaveBeenCalledExactlyOnceWith({
      portalBase: "https://portal.example.test/patient",
      code: "01234567-89ABCDEFGH",
      deviceName: "FAKE waiting room laptop",
      profileId: null,
    });
    expect(screen.getByLabelText("Name for this device")).toHaveValue(
      "FAKE waiting room laptop",
    );
    expect(screen.getByLabelText("Linking code")).toHaveValue("");
    expect(bridge.checkDocuments).not.toHaveBeenCalled();
    expect(platform).toHaveBeenCalledOnce();
  });
  it("sends a linking code only to native IPC and clears it after a refused attempt", async () => {
    const { bridge, failures } = fixture({ snapshot: unlinkedSnapshot });
    const user = userEvent.setup();
    await user.type(
      screen.getByLabelText("Portal HTTPS address"),
      "https://portal.example.test/patient",
    );
    await user.type(
      screen.getByLabelText("Linking code"),
      "01234567-89ABCDEFGH",
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Name for this device")).toHaveValue(
        "myCarlos on Windows",
      ),
    );
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    await waitFor(() =>
      expect(bridge.connectPortal).toHaveBeenCalledWith({
        portalBase: "https://portal.example.test/patient",
        code: "01234567-89ABCDEFGH",
        deviceName: "myCarlos on Windows",
        profileId: null,
      }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Linking code")).toHaveValue(""),
    );
    expect(failures).toHaveLength(1);
  });
  it.each(["success", "refusal"] as const)(
    "forgets a linking code after native %s while the vault refresh still waits",
    async (outcome) => {
      let finishLink!: (linked: ConnectResult) => void;
      let refuseLink!: (error: unknown) => void;
      const pendingLink = new Promise<ConnectResult>((resolve, reject) => {
        finishLink = resolve;
        refuseLink = reject;
      });
      let finishRefresh!: (updated: VaultSnapshot) => void;
      const pendingRefresh = new Promise<VaultSnapshot>((resolve) => {
        finishRefresh = resolve;
      });
      const refresh = vi.fn().mockReturnValue(pendingRefresh);
      // No clinic linked yet, so the form is on the panel (#145).
      const { bridge, failures } = fixture({
        refresh,
        snapshot: unlinkedSnapshot,
      });
      vi.mocked(bridge.connectPortal!).mockReturnValue(pendingLink);
      const user = userEvent.setup();
      const address = "https://portal.example.test/patient";
      const oneUseCode = "FAKE-ONE-USE-12345678";
      const deviceName = "FAKE bedside tablet";
      const refusal = { code: "portal_link_code_rejected" };
      try {
        await user.type(screen.getByLabelText("Portal HTTPS address"), address);
        await user.type(screen.getByLabelText("Linking code"), oneUseCode);
        const device = screen.getByLabelText("Name for this device");
        await waitFor(() => expect(device).toHaveValue("myCarlos on Windows"));
        await user.clear(device);
        await user.type(device, deviceName);
        await user.selectOptions(
          screen.getByLabelText("Whose records"),
          "fake-person",
        );
        await user.click(
          screen.getByRole("button", { name: "Connect and request approval" }),
        );
        expect(bridge.connectPortal).toHaveBeenCalledExactlyOnceWith({
          portalBase: address,
          code: oneUseCode,
          deviceName,
          profileId: "fake-person",
        });
        expect(refresh).not.toHaveBeenCalled();
        await act(async () => {
          if (outcome === "success") finishLink({ link, approvalError: null });
          else refuseLink(refusal);
        });
        // The native attempt ended, but its follow-up snapshot is still pending.
        // A stalled refresh must not keep the one-use code in the form.
        expect(refresh).toHaveBeenCalledOnce();
        expect(screen.getByLabelText("Linking code")).toHaveValue("");
        expect(screen.getByLabelText("Portal HTTPS address")).toHaveValue(
          address,
        );
        expect(device).toHaveValue(deviceName);
        expect(screen.getByLabelText("Whose records")).toHaveValue(
          "fake-person",
        );
        expect(failures).toEqual([]);
        await act(async () => finishRefresh(snapshot));
        expect(failures).toEqual(outcome === "success" ? [] : [refusal]);
        if (outcome === "refusal") expect(failures[0]).toBe(refusal);
        expect(screen.getByLabelText("Linking code")).toHaveValue("");
        expect(bridge.connectPortal).toHaveBeenCalledTimes(1);
        expect(bridge.linkPortal).not.toHaveBeenCalled();
        expect(refresh).toHaveBeenCalledOnce();
      } finally {
        await act(async () => {
          finishLink({ link, approvalError: null });
          finishRefresh(snapshot);
        });
      }
    },
  );
  it("names the device in the language in use until the patient changes it (#124 review)", async () => {
    act(() => setLocaleOverride("fr"));
    try {
      fixture({ snapshot: { ...snapshot, portalLinks: [] } });
      const nameField = (locale: "fr" | "pl") =>
        screen.getByLabelText(translate(locale, "portal.deviceName"));
      await waitFor(() =>
        expect(nameField("fr")).toHaveValue("myCarlos sur Windows"),
      );
      act(() => setLocaleOverride("pl"));
      expect(nameField("pl")).toHaveValue("myCarlos na Windows");
      // A name the patient typed is theirs: it stays in every language.
      const user = userEvent.setup();
      await user.clear(nameField("pl"));
      await user.type(nameField("pl"), "FAKE tablet");
      act(() => setLocaleOverride("fr"));
      expect(nameField("fr")).toHaveValue("FAKE tablet");
    } finally {
      act(() => setLocaleOverride(null));
    }
  });
  it("sends the default device name in the patient's language, with no invisible marks (#124 review)", async () => {
    act(() => setLocaleOverride("fr"));
    try {
      const { bridge } = fixture({
        snapshot: { ...snapshot, portalLinks: [] },
      });
      const user = userEvent.setup();
      await user.type(
        screen.getByLabelText(translate("fr", "portal.address")),
        "https://portal.example.test/patient",
      );
      await user.type(
        screen.getByLabelText(translate("fr", "portal.code")),
        "01234567-89ABCDEFGH",
      );
      await waitFor(() =>
        expect(
          screen.getByLabelText(translate("fr", "portal.deviceName")),
        ).toHaveValue("myCarlos sur Windows"),
      );
      await user.click(
        screen.getByRole("button", { name: translate("fr", "portal.link") }),
      );
      await waitFor(() =>
        expect(bridge.connectPortal).toHaveBeenCalledWith({
          portalBase: "https://portal.example.test/patient",
          code: "01234567-89ABCDEFGH",
          deviceName: "myCarlos sur Windows",
          profileId: null,
        }),
      );
    } finally {
      act(() => setLocaleOverride(null));
    }
  });
  it("checks only on explicit action and disables writes in recovery", async () => {
    const { bridge, props, rerender } = fixture();
    expect(bridge.checkDocuments).not.toHaveBeenCalled();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Check for new documents" }));
    await waitFor(() => expect(bridge.checkDocuments).toHaveBeenCalledOnce());
    rerender(<PortalDocuments {...props} readOnly />);
    expect(
      screen.getByRole("button", { name: "Check for new documents" }),
    ).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Retry saved approval request" }),
    ).toBeDisabled();
  });
  it("shows terminal states without implying approval is pending and makes restart a separate action", async () => {
    const { bridge, props, rerender } = fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [
          {
            ...link,
            approvalStatus: "expired",
            approvalReason: "challenge_expired",
            approvalCanRestart: true,
          },
        ],
      },
    });
    expect(
      screen.getByText(
        "This approval request expired. To ask again for this same device, choose Start a new approval request. Your documents and this device's link stay as they are.",
      ),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Retry saved approval request" }),
    ).toBeDisabled();
    await userEvent
      .setup()
      .click(
        screen.getByRole("button", { name: "Start a new approval request" }),
      );
    await waitFor(() =>
      expect(bridge.restartDeviceApproval).toHaveBeenCalledWith(link.id),
    );
    expect(bridge.requestDeviceApproval).not.toHaveBeenCalled();
    rerender(
      <PortalDocuments
        {...props}
        snapshot={{
          ...snapshot,
          portalLinks: [
            {
              ...link,
              approvalStatus: "refused",
              approvalReason: "staff_required",
              approvalCanRestart: false,
            },
          ],
        }}
      />,
    );
    expect(
      screen.getByText(
        "Clinic approval needs to be checked. Contact your clinic for next steps.",
      ),
    ).toBeVisible();
    expect(
      screen.queryByText(
        "Approval request saved. Check for updates or send it again.",
      ),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Start a new approval request" }),
    ).not.toBeInTheDocument();
  });
  it("shows pending pickup confirmation while preserving the number of documents saved", async () => {
    const { bridge, props } = fixture();
    vi.mocked(bridge.checkDocuments!).mockResolvedValue({
      added: 1,
      refused: 0,
      receiptsPending: 1,
    });
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Check for new documents" }));
    await waitFor(() =>
      expect(noticeCalls(props.setNotice)).toContainEqual([
        expect.stringContaining("New documents saved: 1."),
      ]),
    );
    expect(noticeCalls(props.setNotice)).toContainEqual([
      expect.stringContaining(
        "Saved documents awaiting pickup confirmation: 1. Check again to finish confirmation. Your saved copies stay in the vault.",
      ),
    ]);
    expect(noticeCalls(props.setNotice)).not.toContainEqual([
      expect.stringContaining("Picked up"),
    ]);
    const completed = vi.mocked(props.setNotice).mock.calls.at(-1)![0];
    act(() => setLocaleOverride("fr"));
    const french = humanValue(resolveText(completed));
    expect(french).toContain(
      humanValue(translate("fr", "portal.result", { added: 1, refused: 0 })),
    );
    expect(french).toContain(
      humanValue(translate("fr", "portal.confirmationsPending", { count: 1 })),
    );
    expect(bridge.checkDocuments).toHaveBeenCalledOnce();
  });
  it("shows clinic-specific partial guidance while preserving successful progress from other links", async () => {
    const { bridge, props } = fixture();
    vi.mocked(bridge.checkDocuments!).mockResolvedValue({
      added: 2,
      refused: 0,
      receiptsPending: 0,
      issues: [
        {
          linkId: "other-link",
          clinicName: "FAKE Other Clinic",
          code: "approval_expired",
        },
      ],
    });
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Check for new documents" }));
    await waitFor(() =>
      expect(noticeCalls(props.setNotice)).toContainEqual([
        expect.stringContaining(
          "Some clinic checks need attention. New documents saved: 2.",
        ),
      ]),
    );
    expect(noticeCalls(props.setNotice)).toContainEqual([
      expect.stringContaining(
        "FAKE Other Clinic: This approval request expired.",
      ),
    ]);
    const completed = vi.mocked(props.setNotice).mock.calls.at(-1)![0];
    act(() => setLocaleOverride("fr"));
    const french = humanValue(resolveText(completed));
    expect(french).toContain(
      humanValue(
        translate("fr", "portal.partialResult", { added: 2, refused: 0 }),
      ),
    );
    expect(french).toContain(
      humanValue(
        translate("fr", "portal.clinicIssue", {
          clinic: "FAKE Other Clinic",
          detail: translate("fr", "portal.approvalExpired"),
        }),
      ),
    );
    expect(bridge.checkDocuments).toHaveBeenCalledOnce();
  });
  it("keeps contact guidance and hides restart when the native request archive is full", () => {
    fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [
          {
            ...link,
            approvalStatus: "expired",
            approvalCanRestart: false,
            approvalRequestLimitReached: true,
          },
        ],
      },
    });
    expect(
      screen.getByText(
        "Clinic approval needs to be checked. Contact your clinic for next steps.",
      ),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Start a new approval request" }),
    ).not.toBeInTheDocument();
  });
  it("says before linking, in every supported language, that myCarlos contacts the portal at each unlock (#128)", () => {
    fixture({ snapshot: unlinkedSnapshot });
    for (const locale of LOCALES) {
      act(() => setLocaleOverride(locale));
      const said = screen.getByText(
        translate(locale, "portal.unlockCheckConsent"),
      );
      expect(said).toBeVisible();
      // Read before the button that links the device.
      const link = screen.getByRole("button", {
        name: translate(locale, "portal.link"),
      });
      expect(
        said.compareDocumentPosition(link) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
    }
  });
  it.each([
    ["in the same session", false, true],
    ["after a lock ended the session", true, false],
  ] as [string, boolean, boolean][])(
    "keeps a wait the portal asked of the patient's own check only %s (#128)",
    async (_, locked, kept) => {
      const waits = new PortalWaits();
      let reply!: (value: unknown) => void;
      const { bridge } = fixture({ waits });
      vi.mocked(bridge.checkDocuments!).mockReturnValue(
        new Promise((resolve) => {
          reply = resolve;
        }) as never,
      );
      await userEvent
        .setup()
        .click(screen.getByRole("button", { name: "Check for new documents" }));
      // A lock clears the session's waits while the reply is on its way.
      if (locked) waits.clear();
      await act(async () =>
        reply({
          added: 0,
          refused: 0,
          receiptsPending: 0,
          issues: [
            {
              linkId: link.id,
              clinicName: "FAKE Clinic",
              code: "portal_rate_limited",
            },
          ],
        }),
      );
      expect(waits.waiting(link.portalBase)).toBe(kept);
    },
  );
  it("renders the linking and fingerprint labels in every supported language", () => {
    fixture();
    for (const locale of LOCALES) {
      act(() => setLocaleOverride(locale));
      expect(
        screen.getByRole("button", { name: translate(locale, "portal.check") }),
      ).toBeVisible();
      expect(
        screen.getByLabelText(translate(locale, "portal.fingerprint")),
      ).toHaveValue(fingerprint);
    }
  });
});

describe("automatic approval status checks (#131)", () => {
  const pending: PortalLinkSummary = { ...link, approvalStatus: "pending" };
  const view = (shown: PortalLinkSummary): VaultSnapshot => ({
    ...snapshot,
    portalLinks: [shown],
  });
  let approvalCaptureSequence = snapshot.capture.sequence;
  const reply = (
    shown: PortalLinkSummary,
    extra: Partial<PortalApprovalCheck> = {},
  ): ApprovalPoll => ({
    check: {
      capture: { ...snapshot.capture, sequence: ++approvalCaptureSequence },
      link: shown,
      expiresInMs: null,
      issue: null,
      ...extra,
    },
  });
  const AWAITING =
    "Your clinic has the approval request. Waiting for clinic staff to approve this device.";
  const AUTO =
    "While this page is open, myCarlos checks for your clinic's answer automatically.";
  const UNREACHABLE =
    "myCarlos could not reach the clinic portal, so this request's status is not known yet.";
  const STOPPED =
    "Automatic checks have stopped. To check again, choose Check for new documents.";
  const EXPIRED =
    "This approval request expired. To ask again for this same device, choose Start a new approval request. Your documents and this device's link stay as they are.";

  /** Fake time, the page's steady clock included, from before the view
   * opens. */
  function fakeClock() {
    vi.useFakeTimers({
      toFake: [
        "setTimeout",
        "clearTimeout",
        "setInterval",
        "clearInterval",
        "Date",
        "performance",
      ],
    });
    onTestFinished(() => {
      vi.useRealTimers();
    });
  }
  const pass = (ms: number) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });
  /** The clinic view with a check that puts what it found into the vault on
   * screen, as the app does. `answer` says what the portal says each time. */
  function checked(
    answer: (call: number) => ApprovalPoll | Promise<ApprovalPoll>,
    first: PortalLinkSummary = pending,
    overrides: Partial<Parameters<typeof PortalDocuments>[0]> = {},
  ) {
    fakeClock();
    let show = (_: PortalLinkSummary) => {};
    const poll = vi.fn<PollApproval>(async () => {
      const outcome = await answer(poll.mock.calls.length);
      if (outcome && "check" in outcome) show(outcome.check.link);
      return outcome;
    });
    const result = fixture({ snapshot: view(first), poll, ...overrides });
    let mounted = true;
    // The app keeps the vault on screen after the view closes; here there is
    // nothing left to show it in.
    show = (next) => {
      if (mounted)
        result.rerender(
          <PortalDocuments {...result.props} snapshot={view(next)} />,
        );
    };
    const unmount = () => {
      mounted = false;
      result.unmount();
    };
    return { ...result, unmount, poll };
  }
  const status = () => screen.getAllByRole("status").at(-1)!;

  it("checks an open request on a bounded backoff that only reads, and then stops", async () => {
    const { poll, bridge } = checked(() => reply(pending));
    await pass(9_999);
    expect(poll).not.toHaveBeenCalled();
    await pass(1);
    expect(poll).toHaveBeenCalledOnce();
    expect(poll).toHaveBeenCalledWith(link.id);
    expect(screen.getByText(AWAITING)).toBeVisible();
    expect(screen.getByText(AUTO)).toBeVisible();
    // 10 s, then 20, 40 and 60 s apart.
    await pass(19_999);
    expect(poll).toHaveBeenCalledTimes(1);
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(2);
    await pass(40_000);
    expect(poll).toHaveBeenCalledTimes(3);
    await pass(60_000);
    expect(poll).toHaveBeenCalledTimes(4);
    await pass(60_000);
    expect(poll).toHaveBeenCalledTimes(5);
    // No more than 15 minutes in all: 16 checks, then a note that they
    // stopped and how to check again.
    await pass(15 * 60_000);
    expect(poll).toHaveBeenCalledTimes(16);
    await pass(30 * 60_000);
    expect(poll).toHaveBeenCalledTimes(16);
    expect(
      screen.getByText(
        humanText(
          "Automatic checks have stopped. To check again, choose Check for new documents.",
        ),
      ),
    ).toBeVisible();
    expect(screen.queryByText(AUTO)).not.toBeInTheDocument();
    // Checks never send, re-send or start anything, and say nothing when
    // nothing changed.
    expect(bridge.requestDeviceApproval).not.toHaveBeenCalled();
    expect(bridge.restartDeviceApproval).not.toHaveBeenCalled();
    expect(bridge.connectPortal).not.toHaveBeenCalled();
    expect(bridge.checkDocuments).not.toHaveBeenCalled();
    expect(status()).toBeEmptyDOMElement();
  });

  it("keeps checking slowly, past the 15-minute window, while the portal says a long (v2) request is still open, and stops when it ends", async () => {
    // A staff request open for 3 hours by the portal's clock; every reply says how much is left.
    const END = 3 * 60 * 60_000;
    const { poll } = checked(() =>
      reply(pending, { expiresInMs: Math.max(1, END - performance.now()) }),
    );
    await pass(15 * 60_000);
    const atWindow = poll.mock.calls.length;
    expect(atWindow).toBeGreaterThan(10);
    // Past the window: one check every 5 minutes, not every minute, and no "stopped" note.
    await pass(60 * 60_000);
    const hour = poll.mock.calls.length - atWindow;
    expect(hour).toBeGreaterThanOrEqual(11);
    expect(hour).toBeLessThanOrEqual(13);
    expect(screen.queryByText(STOPPED)).not.toBeInTheDocument();
    expect(screen.getByText(AUTO)).toBeVisible();
    // Hidden: nothing is asked while the page is not on screen.
    const visibility = vi
      .spyOn(document, "visibilityState", "get")
      .mockReturnValue("hidden");
    act(() => document.dispatchEvent(new Event("visibilitychange")));
    const hidden = poll.mock.calls.length;
    await pass(30 * 60_000);
    expect(poll.mock.calls.length).toBe(hidden);
    visibility.mockReturnValue("visible");
    act(() => document.dispatchEvent(new Event("visibilitychange")));
    // The request ends by the portal's clock: the checks end with it, they do not go on for ever.
    await pass(END);
    const ended = poll.mock.calls.length;
    await pass(60 * 60_000);
    expect(poll.mock.calls.length).toBeLessThanOrEqual(ended + 1);
  });

  it("says each change once and politely, and approved only from the verified saved state", async () => {
    // A control the patient left focus on, which the checks leave alone.
    const code = () =>
      screen.getByRole("button", { name: "Link another clinic" });
    const { poll } = checked(
      (call) =>
        [
          reply(pending),
          reply({ ...link, approvalStatus: "challenge_ready" }),
          reply({ ...link, approvalStatus: "challenge_ready" }),
          // The portal says accepted, but the proof did not verify.
          reply({ ...link, approvalStatus: "accepted", clinicApproved: false }),
          reply({ ...link, approvalStatus: "accepted", clinicApproved: true }),
        ][call - 1],
    );
    code().focus();
    await pass(10_000);
    // The portal has the request the card called saved: nothing to say.
    expect(status()).toBeEmptyDOMElement();
    await pass(20_000);
    const started =
      "Your clinic's records system has picked up this request. Waiting for clinic staff to approve this device.";
    expect(status()).toHaveTextContent(started);
    expect(screen.getAllByText(started)).toHaveLength(2);
    // Heard, not shown twice: the card already shows it.
    expect(status().querySelector(".sr-only")).toHaveTextContent(started);
    await pass(40_000);
    expect(poll).toHaveBeenCalledTimes(3);
    expect(status()).toHaveTextContent(started);
    await pass(60_000);
    expect(poll).toHaveBeenCalledTimes(4);
    expect(
      screen.queryByText("The clinic approved this device."),
    ).not.toBeInTheDocument();
    expect(status()).toHaveTextContent(
      "Clinic approval needs to be checked. Contact your clinic for next steps.",
    );
    // Nothing open is left to check after that.
    await pass(10 * 60_000);
    expect(poll).toHaveBeenCalledTimes(4);
    expect(document.querySelector("[role=alert]")).toBeNull();
    expect(code()).toHaveFocus();
  });

  it("announces a verified approval and stops checking", async () => {
    const { poll } = checked((call) =>
      call === 1
        ? reply(pending)
        : reply({ ...link, approvalStatus: "accepted", clinicApproved: true }),
    );
    await pass(30_000);
    expect(status()).toHaveTextContent("The clinic approved this device.");
    expect(
      screen.getAllByText("The clinic approved this device."),
    ).toHaveLength(2);
    expect(screen.queryByText(AUTO)).not.toBeInTheDocument();
    await pass(10 * 60_000);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("counts down quietly by the portal's clock and asks again just after the time runs out", async () => {
    // This device's clock says the request already ran out (restart is
    // offered by it), but the portal gives it two minutes more.
    const local: PortalLinkSummary = { ...pending, approvalCanRestart: true };
    const expiry = 125_000;
    const { poll } = checked(() => {
      const now = performance.now();
      const left = Math.max(expiry - now, 0);
      // As the native check does: a new request is offered by the portal's
      // clock once it is past the request's end.
      if (now < expiry + 3_000)
        return reply(
          { ...local, approvalCanRestart: left === 0 },
          { expiresInMs: left },
        );
      return reply({
        ...link,
        approvalStatus: "expired",
        approvalReason: "challenge_expired",
        approvalCanRestart: true,
      });
    }, local);
    const restart = () =>
      screen.queryByRole("button", { name: "Start a new approval request" });
    expect(restart()).toBeVisible();
    await pass(10_000);
    const left = screen.getByText(
      humanText("Time left for this request: about 2 minutes."),
    );
    expect(left.closest("[role=status],[aria-live]")).toBeNull();
    expect(restart()).not.toBeInTheDocument();
    // It moves without a check, and is never read out.
    await pass(15_000);
    expect(poll).toHaveBeenCalledTimes(1);
    expect(
      screen.getByText(
        humanText("Time left for this request: about 2 minutes."),
      ),
    );
    await pass(50_000);
    expect(
      screen.getByText(
        humanText("Time left for this request: about 1 minute."),
      ),
    ).toBeVisible();
    expect(status()).toBeEmptyDOMElement();
    // Checks at 10, 30 and 70 s; the next comes 2 s after the time runs out
    // by the portal's clock, sooner than the 60 s step.
    expect(poll).toHaveBeenCalledTimes(3);
    await pass(51_999);
    expect(poll).toHaveBeenCalledTimes(3);
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(4);
    // Still "pending" on the portal, but past its end by its clock: a new
    // request is offered, with plain guidance.
    expect(
      screen.getByText(
        humanText(
          "The time for this request has run out. If your clinic has not approved this device, choose Start a new approval request.",
        ),
      ),
    ).toBeVisible();
    expect(restart()).toBeVisible();
    // Only the portal's own answer says it expired.
    expect(screen.queryByText(EXPIRED)).not.toBeInTheDocument();
    await pass(60_000);
    expect(poll).toHaveBeenCalledTimes(5);
    expect(screen.getAllByText(EXPIRED)).toHaveLength(2);
    expect(restart()).toBeVisible();
    await pass(10 * 60_000);
    expect(poll).toHaveBeenCalledTimes(5);
  });

  it("keeps a connection failure or a portal asking to wait apart from expiry, and backs off as asked", async () => {
    const answers: ApprovalPoll[] = [
      reply(pending, { issue: { code: "portal_link_incomplete" } }),
      reply(pending, { issue: { code: "portal_link_incomplete" } }),
      { error: { code: "portal_busy", message: "FAKE busy" } },
      reply(pending, {
        issue: { code: "portal_rate_limited", retryAfterMs: 300_000 },
      }),
      reply(pending),
    ];
    const { poll } = checked((call) => answers[call - 1]);
    await pass(10_000);
    expect(screen.getAllByText(UNREACHABLE)).toHaveLength(2);
    for (const wrong of [
      EXPIRED,
      "The clinic refused this device approval request. Contact your clinic for next steps.",
      "Start a new approval request",
    ])
      expect(screen.queryByText(wrong)).not.toBeInTheDocument();
    // The same failure again says nothing new; another clinic operation
    // holding the guard says nothing at all.
    await pass(20_000);
    expect(poll).toHaveBeenCalledTimes(2);
    expect(status()).toHaveTextContent(UNREACHABLE);
    await pass(40_000);
    expect(poll).toHaveBeenCalledTimes(3);
    expect(screen.getAllByText(UNREACHABLE)).toHaveLength(2);
    await pass(60_000);
    expect(poll).toHaveBeenCalledTimes(4);
    const wait = "The clinic portal asked myCarlos to check less often.";
    expect(status()).toHaveTextContent(wait);
    // Not before the five minutes the portal asked for.
    await pass(299_999);
    expect(poll).toHaveBeenCalledTimes(4);
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(5);
    expect(status()).toHaveTextContent(AWAITING);
  });

  it("says why a check failed for another reason, and does not check that request again by itself", async () => {
    const { poll } = checked(() => ({
      error: { code: "zzz_unknown", message: "FAKE the check failed" },
    }));
    await pass(10_000);
    expect(poll).toHaveBeenCalledOnce();
    expect(status()).toHaveTextContent("FAKE the check failed");
    expect(screen.queryByText(AUTO)).not.toBeInTheDocument();
    // Nothing more is asked of the portal, and what was said stays on screen.
    await pass(30 * 60_000);
    expect(poll).toHaveBeenCalledOnce();
    expect(status()).toHaveTextContent("FAKE the check failed");
  });

  it("stops for a request the portal does not have until the patient sends it again", async () => {
    const answers: ApprovalPoll[] = [
      reply(pending, { issue: { code: "approval_missing" } }),
      reply(pending),
    ];
    const { poll, bridge } = checked((call) => answers[call - 1]);
    await pass(10_000);
    const missing =
      "Your saved approval request was not found on the portal. Send the saved request again.";
    expect(screen.getAllByText(missing)).toHaveLength(2);
    await pass(10 * 60_000);
    expect(poll).toHaveBeenCalledOnce();
    expect(bridge.requestDeviceApproval).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(
        screen.getByRole("button", { name: "Retry saved approval request" }),
      );
    });
    await pass(0);
    expect(bridge.requestDeviceApproval).toHaveBeenCalledWith(link.id);
    expect(screen.getByText(AWAITING)).toBeVisible();
    await pass(10_000);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("waits while hidden and while other work runs, and stops when the view closes", async () => {
    let finish!: (outcome: ApprovalPoll) => void;
    const { poll, props, rerender, unmount } = checked((call) =>
      call < 3
        ? reply(pending)
        : new Promise<ApprovalPoll>((resolve) => {
            finish = resolve;
          }),
    );
    const visibility = vi
      .spyOn(document, "visibilityState", "get")
      .mockReturnValue("hidden");
    onTestFinished(() => visibility.mockRestore());
    await act(async () => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await pass(2 * 60_000);
    expect(poll).not.toHaveBeenCalled();
    visibility.mockReturnValue("visible");
    await act(async () => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    // Overdue: checked a second after the page is back.
    await pass(1_000);
    expect(poll).toHaveBeenCalledOnce();
    rerender(<PortalDocuments {...props} busy />);
    await pass(3 * 60_000);
    expect(poll).toHaveBeenCalledOnce();
    rerender(<PortalDocuments {...props} busy={false} />);
    await pass(20_000);
    expect(poll).toHaveBeenCalledTimes(2);
    await pass(40_000);
    expect(poll).toHaveBeenCalledTimes(3);
    unmount();
    // A reply after the view closed is not shown and starts nothing.
    await act(async () =>
      finish(
        reply({ ...link, approvalStatus: "accepted", clinicApproved: true }),
      ),
    );
    await pass(30 * 60_000);
    expect(poll).toHaveBeenCalledTimes(3);
  });

  it("does not check in recovery mode, in the compact control, or without an open request", async () => {
    for (const overrides of [
      { readOnly: true },
      { compact: true },
      {
        snapshot: view({
          ...link,
          approvalStatus: "expired",
          approvalCanRestart: true,
        }),
      },
      { snapshot: view({ ...link, approvalRequested: false }) },
      { snapshot: view({ ...link, clinicApproved: true }) },
    ]) {
      const { poll, unmount } = checked(
        () => reply(pending),
        pending,
        overrides,
      );
      await pass(5 * 60_000);
      expect(poll).not.toHaveBeenCalled();
      expect(screen.queryByText(AUTO)).not.toBeInTheDocument();
      unmount();
      vi.useRealTimers();
    }
  });

  it("starts over after the patient's own request, which no check overlaps", async () => {
    let finishRequest!: () => void;
    const { poll, bridge } = checked(() => reply(pending));
    vi.mocked(bridge.requestDeviceApproval!).mockReturnValue(
      new Promise<void>((resolve) => {
        finishRequest = resolve;
      }),
    );
    await pass(10_000);
    expect(poll).toHaveBeenCalledOnce();
    await pass(15_000);
    await act(async () => {
      fireEvent.click(
        screen.getByRole("button", { name: "Retry saved approval request" }),
      );
    });
    // A check falls due while the request runs: it waits.
    await pass(5 * 60_000);
    expect(poll).toHaveBeenCalledOnce();
    await act(async () => finishRequest());
    await pass(0);
    await pass(9_999);
    expect(poll).toHaveBeenCalledOnce();
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("says a reply that did not verify, stops checking it, and never calls it approved", async () => {
    const invalid =
      "The clinic portal's answer about this request could not be verified, so it was not used. Contact your clinic.";
    const { poll } = checked(() =>
      reply(pending, {
        issue: { code: "approval_reply_invalid", message: "Native text." },
      }),
    );
    await pass(10_000);
    expect(screen.getAllByText(invalid)).toHaveLength(2);
    expect(screen.getByText(humanText(STOPPED))).toBeVisible();
    for (const wrong of [UNREACHABLE, AUTO, "The clinic approved this device."])
      expect(screen.queryByText(wrong)).not.toBeInTheDocument();
    await pass(10 * 60_000);
    expect(poll).toHaveBeenCalledOnce();
  });

  it("says a local fault as it is, not as a connection failure, and stops checking", async () => {
    const { poll } = checked(() => ({
      error: { code: "storage", message: "FAKE storage fault text." },
    }));
    await pass(10_000);
    expect(screen.getAllByText("FAKE storage fault text.")).toHaveLength(2);
    expect(screen.getByText(humanText(STOPPED))).toBeVisible();
    expect(screen.queryByText(UNREACHABLE)).not.toBeInTheDocument();
    await pass(10 * 60_000);
    expect(poll).toHaveBeenCalledOnce();
  });

  it("stops at once when the portal asks for a wait past the end of the checks", async () => {
    for (const retryAfterMs of [
      20 * 60_000,
      2 ** 31,
      Number.MAX_SAFE_INTEGER,
    ]) {
      const { poll, unmount } = checked(() =>
        reply(pending, {
          issue: { code: "portal_rate_limited", retryAfterMs },
        }),
      );
      await pass(10_000);
      expect(poll).toHaveBeenCalledOnce();
      expect(
        screen.getAllByText(
          "The clinic portal asked myCarlos to check less often.",
        ),
      ).toHaveLength(2);
      expect(screen.getByText(humanText(STOPPED))).toBeVisible();
      // No timer fires at once, nor later.
      await pass(1_000);
      await pass(30 * 60_000);
      expect(poll).toHaveBeenCalledOnce();
      unmount();
      vi.useRealTimers();
    }
  });

  it("keeps the portal's wait across the patient's own action, which it does not hold", async () => {
    const answers: ApprovalPoll[] = [
      reply(pending, {
        issue: { code: "portal_rate_limited", retryAfterMs: 5 * 60_000 },
      }),
      reply(pending),
    ];
    const { poll, bridge } = checked((call) => answers[call - 1]);
    await pass(10_000);
    expect(poll).toHaveBeenCalledOnce();
    await pass(10_000);
    await act(async () => {
      fireEvent.click(
        screen.getByRole("button", { name: "Retry saved approval request" }),
      );
    });
    await pass(0);
    expect(bridge.requestDeviceApproval).toHaveBeenCalledOnce();
    // Not 10 s after the action: 5 minutes after the portal asked.
    await pass(289_999);
    expect(poll).toHaveBeenCalledOnce();
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("checks every open request, says which clinic changed, and keeps checking the others", async () => {
    fakeClock();
    const second: PortalLinkSummary = {
      ...pending,
      id: "fake-link-2",
      clinicName: "FAKE Second Clinic",
      deviceKeyId: "FAKE_SECOND_DEVICE",
    };
    const shown = { ...snapshot, portalLinks: [pending, second] };
    const poll = vi.fn<PollApproval>(async (linkId) =>
      linkId === second.id
        ? reply(second, { issue: { code: "approval_missing" } })
        : reply(pending),
    );
    fixture({ snapshot: shown, poll });
    await pass(10_000);
    expect(poll.mock.calls).toEqual([[pending.id], [second.id]]);
    expect(status()).toHaveHumanTextContent(
      "FAKE Second Clinic: Your saved approval request was not found on the portal. Send the saved request again.",
    );
    await pass(20_000);
    expect(poll.mock.calls).toEqual([[pending.id], [second.id], [pending.id]]);
  });

  it("moves focus to the device's heading only when a check removes or disables the focused control", async () => {
    for (const [first, next, control] of [
      [
        pending,
        { ...link, approvalStatus: "accepted", clinicApproved: true },
        "Retry saved approval request",
      ],
      [
        pending,
        { ...link, approvalStatus: "expired", approvalCanRestart: true },
        "Retry saved approval request",
      ],
      [
        { ...pending, approvalCanRestart: true },
        { ...pending, approvalCanRestart: true },
        "Start a new approval request",
      ],
    ] as const) {
      const { unmount } = checked(
        () => reply(next, { expiresInMs: 5 * 60_000 }),
        first,
      );
      screen.getByRole("button", { name: control }).focus();
      expect(screen.getByRole("button", { name: control })).toHaveFocus();
      await pass(10_000);
      expect(
        screen.getByRole("heading", { name: "FAKE Clinic", level: 3 }),
      ).toHaveFocus();
      unmount();
      vi.useRealTimers();
    }
  });

  describe("a check that puts the vault into read-only recovery", () => {
    const accepted = {
      ...link,
      approvalStatus: "accepted",
      clinicApproved: true,
    } as const;

    it("waits for the vault to turn read-only, then moves focus from the control it took away to the device's heading", async () => {
      const { rerender, props } = checked(
        () => reply(accepted, { recovery: true }),
        pending,
      );
      screen
        .getByRole("button", { name: "Retry saved approval request" })
        .focus();
      await pass(10_000);
      // Not before: the control is only taken away once the app reads the vault again.
      expect(
        screen.getByRole("heading", { name: "FAKE Clinic", level: 3 }),
      ).not.toHaveFocus();
      rerender(
        <PortalDocuments {...props} snapshot={view(accepted)} readOnly />,
      );
      expect(
        screen.getByRole("heading", { name: "FAKE Clinic", level: 3 }),
      ).toHaveFocus();
    });

    it("leaves focus where the patient moved it while the vault was still turning read-only", async () => {
      const { rerender, props } = checked(
        () => reply(accepted, { recovery: true }),
        pending,
      );
      screen
        .getByRole("button", { name: "Retry saved approval request" })
        .focus();
      await pass(10_000);
      // The patient goes on to another control meanwhile.
      // (A read-only vault disables the buttons: the details disclosure stays usable.)
      const elsewhere = screen.getByText("Show device details");
      act(() => elsewhere.focus());
      expect(elsewhere).toHaveFocus();
      rerender(
        <PortalDocuments {...props} snapshot={view(accepted)} readOnly />,
      );
      expect(elsewhere).toHaveFocus();
      expect(
        screen.getByRole("heading", { name: "FAKE Clinic", level: 3 }),
      ).not.toHaveFocus();
    });
  });

  it("does not say it is checking once the time runs out after checks stopped", async () => {
    // Clocks apart: the portal gives this request 16 minutes, more than
    // automatic checks last.
    const end = 16 * 60_000;
    checked(() =>
      reply(pending, { expiresInMs: Math.max(end - performance.now(), 0) }),
    );
    await pass(end + 60_000);
    expect(screen.getByText(humanText(STOPPED))).toBeVisible();
    expect(
      screen.getByText("The time for this request has run out."),
    ).toBeVisible();
    expect(
      screen.queryByText(/Checking with your clinic/),
    ).not.toBeInTheDocument();
  });

  it("waits only for the portal that asked, and keeps checking the others", async () => {
    fakeClock();
    const other: PortalLinkSummary = {
      ...pending,
      id: "fake-link-other-portal",
      portalBase: "https://other-portal.example.test/patient",
      clinicName: "FAKE Other Clinic",
      deviceKeyId: "FAKE_OTHER_DEVICE",
    };
    const poll = vi.fn<PollApproval>(async (linkId) =>
      linkId === pending.id
        ? reply(pending, {
            issue: { code: "portal_rate_limited", retryAfterMs: 20 * 60_000 },
          })
        : reply(other),
    );
    fixture({ snapshot: { ...snapshot, portalLinks: [pending, other] }, poll });
    await pass(10_000);
    expect(poll.mock.calls).toEqual([[pending.id], [other.id]]);
    // 10 minutes on: the other clinic was checked on its own schedule, the
    // one that asked to wait was not asked again, and nothing says stopped.
    await pass(10 * 60_000);
    const asked = (id: string) =>
      poll.mock.calls.filter(([linkId]) => linkId === id).length;
    expect(asked(pending.id)).toBe(1);
    expect(asked(other.id)).toBeGreaterThan(10);
    expect(screen.queryByText(humanText(STOPPED))).not.toBeInTheDocument();
    expect(screen.getAllByText(AUTO)).toHaveLength(2);
  });

  it("keeps a portal's wait when the view closes and opens again", async () => {
    fakeClock();
    const waits = new PortalWaits();
    const poll = vi.fn<PollApproval>(
      async (): Promise<ApprovalPoll> =>
        poll.mock.calls.length === 1
          ? reply(pending, {
              issue: { code: "portal_rate_limited", retryAfterMs: 5 * 60_000 },
            })
          : reply(pending),
    );
    const first = fixture({ snapshot: view(pending), poll, waits });
    await pass(10_000);
    expect(poll).toHaveBeenCalledOnce();
    first.unmount();
    await pass(10_000);
    fixture({ snapshot: view(pending), poll, waits });
    // Not 10 s after it opens again: 5 minutes after the portal asked.
    await pass(289_999);
    expect(poll).toHaveBeenCalledOnce();
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("keeps a wait the portal asked of the patient's own request", async () => {
    const waits = new PortalWaits();
    const { poll, bridge } = checked(() => reply(pending), pending, { waits });
    vi.mocked(bridge.requestDeviceApproval!).mockRejectedValue({
      code: "portal_rate_limited",
      message: "FAKE native text",
      retryAfterMs: 120_000,
    });
    await act(async () => {
      fireEvent.click(
        screen.getByRole("button", { name: "Retry saved approval request" }),
      );
    });
    await pass(0);
    expect(bridge.requestDeviceApproval).toHaveBeenCalledOnce();
    await pass(119_999);
    expect(poll).not.toHaveBeenCalled();
    await pass(1);
    expect(poll).toHaveBeenCalledOnce();
  });

  it("moves an open Link another clinic dialog to the panel when a check finds the last working device removed (#293)", async () => {
    const offered: PortalLinkSummary = { ...pending, approvalCanRestart: true };
    const gone = checked(
      () =>
        reply(offered, {
          issue: { code: "portal_device_removed", message: "Native text." },
        }),
      offered,
    );
    const address = () => screen.queryByLabelText("Portal HTTPS address");
    fireEvent.click(
      screen.getByRole("button", { name: "Link another clinic" }),
    );
    expect(screen.getByRole("dialog")).toBeVisible();
    fireEvent.change(address()!, {
      target: { value: "https://portal.example.test/patient" },
    });
    // The poll's own answer (not the check button's) says the device was removed.
    await pass(10_000);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Link another clinic" }),
    ).toBeNull();
    expect(address()).toBeVisible();
    expect(address()).toHaveValue("https://portal.example.test/patient");
    expect(address()).toHaveFocus();
    gone.unmount();
    vi.useRealTimers();
  });

  it("says a removed device plainly and stops, and words other refusals neutrally", async () => {
    const removed =
      "This device was removed from your clinic portal account. To use it again, connect it again with a new linking code from your patient portal.";
    // This device's clock offers a new request; neither can work now.
    const offered: PortalLinkSummary = { ...pending, approvalCanRestart: true };
    const gone = checked(
      () =>
        reply(offered, {
          issue: { code: "portal_device_removed", message: "Native text." },
        }),
      offered,
    );
    const button = (name: string) => screen.getByRole("button", { name });
    expect(button("Retry saved approval request")).toBeEnabled();
    expect(button("Start a new approval request")).toBeEnabled();
    await pass(10_000);
    // Said in the panel; the card goes to the earlier attempts.
    expect(screen.getAllByText(removed)).toHaveLength(1);
    expect(
      screen.queryByRole("heading", { name: "FAKE Clinic" }),
    ).not.toBeInTheDocument();
    fireEvent.click(
      button(translate("en", "portal.earlierShow", { count: 1 })),
    );
    expect(screen.getAllByText(removed)).toHaveLength(2);
    expect(button("Retry saved approval request")).toBeDisabled();
    expect(button("Start a new approval request")).toBeDisabled();
    // Checking again cannot help: no "check again" line, and no checks.
    expect(screen.queryByText(humanText(STOPPED))).not.toBeInTheDocument();
    await pass(10 * 60_000);
    expect(gone.poll).toHaveBeenCalledOnce();
    gone.unmount();
    vi.useRealTimers();
    const unanswered =
      "myCarlos could not get this request's status from the clinic portal.";
    const { poll } = checked(() =>
      reply(pending, { issue: { code: "portal_refused", message: "Native." } }),
    );
    await pass(10_000);
    expect(screen.getAllByText(unanswered)).toHaveLength(2);
    expect(screen.queryByText(UNREACHABLE)).not.toBeInTheDocument();
    expect(screen.getByText(AUTO)).toBeVisible();
    // Retried, like a connection failure.
    await pass(20_000);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("checks early only once for a request whose end the portal's clock keeps near", async () => {
    // A stuck date: every reply leaves the request one second.
    const { poll } = checked(() => reply(pending, { expiresInMs: 1_000 }));
    await pass(10_000);
    expect(poll).toHaveBeenCalledOnce();
    // The one early check: 2 s after the second left, not 20 s.
    await pass(2_999);
    expect(poll).toHaveBeenCalledOnce();
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(2);
    // Then the schedule only: 40 s, then every 60 s, to the end.
    await pass(39_999);
    expect(poll).toHaveBeenCalledTimes(2);
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(3);
    await pass(16 * 60_000);
    // The 16 checks of the schedule, and one early one.
    expect(poll).toHaveBeenCalledTimes(17);
  });

  // Not covered: (1) the `>=` that sets `pastWindow` and the `>=` in the first
  // guard of `tick` are not pinned at exactly 900_000 ms. That needs a check
  // landing on that instant for a request still open, and the plain schedule
  // has none (850 s, then 910 s). (2) Whether the check kept for a request's
  // end, once the window is over, still asks the portal is left open on
  // purpose (the first guard of `tick` stops it today); no case freezes it.
  describe("the edges of the 15-minute window of checks", () => {
    // The page's steady clock starts at 0 when the view opens, so the window
    // ends at 900_000 ms. Checks of the plain schedule fall at 10, 30, 70,
    // 130 s and then every 60 s: the 16th is at 850 s, the next would be at 910 s.
    const WINDOW = 15 * 60_000;
    const left = (end: number) => ({
      expiresInMs: Math.max(end - performance.now(), 0),
    });

    it.each<[number, number, boolean]>([
      // The first check is at 10 s and the portal asks for a wait of
      // `retry`: the next one lands at 10 s + retry.
      [WINDOW - 10_000 - 1, 2, false],
      [WINDOW - 10_000, 1, true],
    ])(
      "a wait of %i ms asked at the first check: %i check(s) in all, and stopped: %s",
      async (retryAfterMs, checks, stopped) => {
        const { poll } = checked(() =>
          reply(pending, {
            issue: { code: "portal_rate_limited", retryAfterMs },
          }),
        );
        await pass(10_000);
        expect(poll).toHaveBeenCalledOnce();
        // Decided when the wait is asked, not when its time comes: a check that
        // would land on the end of the window is not scheduled at all.
        if (stopped) expect(screen.getByText(humanText(STOPPED))).toBeVisible();
        else expect(screen.queryByText(humanText(STOPPED))).toBeNull();
        await pass(retryAfterMs - 1);
        expect(poll).toHaveBeenCalledTimes(1);
        await pass(1);
        expect(poll).toHaveBeenCalledTimes(checks);
        await pass(30 * 60_000);
        expect(poll).toHaveBeenCalledTimes(checks);
        expect(screen.getByText(humanText(STOPPED))).toBeVisible();
      },
    );

    it("checks a request the portal keeps open every 5 minutes after the window, to the millisecond", async () => {
      const END = 3 * 60 * 60_000;
      const { poll } = checked(() => reply(pending, left(END)));
      // The 16th check of the plain schedule is at 850 s; the next one is
      // still on the 60 s step, at 910 s, because it began inside the window.
      await pass(909_999);
      expect(poll).toHaveBeenCalledTimes(16);
      await pass(1);
      expect(poll).toHaveBeenCalledTimes(17);
      // From there the portal says the request is open: 5 minutes, not 60 s.
      await pass(299_999);
      expect(poll).toHaveBeenCalledTimes(17);
      await pass(1);
      expect(poll).toHaveBeenCalledTimes(18);
      await pass(299_999);
      expect(poll).toHaveBeenCalledTimes(18);
      await pass(1);
      expect(poll).toHaveBeenCalledTimes(19);
      expect(screen.queryByText(humanText(STOPPED))).toBeNull();
    });

    it.each<[number, boolean]>([
      // At 910 s the next check would be 5 minutes later, at 1_210_000 ms.
      // It is kept while that is no later than 2 s after the request's end.
      [1_208_000, true],
      [1_207_999, false],
    ])(
      "a request the portal ends at %i ms: the checks go on to its end only if they can reach it (%s)",
      async (end, goesOn) => {
        const { poll } = checked(() => reply(pending, left(end)));
        await pass(910_000);
        expect(poll).toHaveBeenCalledTimes(17);
        if (goesOn) {
          expect(screen.queryByText(humanText(STOPPED))).toBeNull();
          expect(screen.getByText(AUTO)).toBeVisible();
        } else {
          expect(screen.getByText(humanText(STOPPED))).toBeVisible();
          expect(screen.queryByText(AUTO)).not.toBeInTheDocument();
        }
        // Whether the check kept for the request's end still asks is left open
        // on purpose; only that the checks have stopped by then is pinned.
        await pass(60 * 60_000);
        expect(screen.getByText(humanText(STOPPED))).toBeVisible();
        if (!goesOn) expect(poll).toHaveBeenCalledTimes(17);
      },
    );
  });

  it("keeps a wait asked with a refusal, as during maintenance", async () => {
    const answers: ApprovalPoll[] = [
      reply(pending, {
        issue: {
          code: "portal_refused",
          message: "Native.",
          retryAfterMs: 300_000,
        },
      }),
      reply(pending),
    ];
    const { poll } = checked((call) => answers[call - 1]);
    await pass(10_000);
    expect(poll).toHaveBeenCalledOnce();
    // Not 20 s later, as for a refusal that says nothing: 5 minutes.
    await pass(299_999);
    expect(poll).toHaveBeenCalledOnce();
    await pass(1);
    expect(poll).toHaveBeenCalledTimes(2);
  });

  it("keeps a wait the portal asked while connecting", async () => {
    fakeClock();
    const waits = new PortalWaits();
    const poll = vi.fn<PollApproval>(async () => reply(pending));
    const empty = { ...snapshot, portalLinks: [] };
    const result = fixture({ snapshot: empty, poll, waits });
    vi.mocked(result.bridge.connectPortal!).mockResolvedValue({
      link: pending,
      approvalError: {
        code: "portal_rate_limited",
        message: "FAKE native text",
        retryAfterMs: 120_000,
      },
    });
    vi.mocked(result.props.refresh).mockImplementation(async () => {
      result.rerender(
        <PortalDocuments {...result.props} snapshot={view(pending)} />,
      );
      return view(pending);
    });
    fireEvent.change(screen.getByLabelText("Portal HTTPS address"), {
      target: { value: "https://portal.example.test/patient" },
    });
    fireEvent.change(screen.getByLabelText("Linking code"), {
      target: { value: "01234567-89ABCDEFGH" },
    });
    await act(async () => {
      fireEvent.submit(
        screen
          .getByRole("button", { name: "Connect and request approval" })
          .closest("form")!,
      );
    });
    await pass(0);
    expect(result.bridge.connectPortal).toHaveBeenCalledOnce();
    // Not 10 s after the connection: the 2 minutes the portal asked for.
    await pass(119_999);
    expect(poll).not.toHaveBeenCalled();
    await pass(1);
    expect(poll).toHaveBeenCalledOnce();
  });

  it("keeps a wait the compact document check was asked for", async () => {
    const waits = new PortalWaits();
    const { bridge } = fixture({ compact: true, waits });
    vi.mocked(bridge.checkDocuments!).mockResolvedValue({
      added: 0,
      refused: 0,
      receiptsPending: 0,
      issues: [
        {
          linkId: link.id,
          clinicName: "FAKE Clinic",
          code: "portal_rate_limited",
        },
      ],
    });
    const before = performance.now();
    await act(async () => {
      fireEvent.click(
        screen.getByRole("button", { name: "Check for new documents" }),
      );
    });
    await waitFor(() => expect(bridge.checkDocuments).toHaveBeenCalledOnce());
    await waitFor(() =>
      expect(waits.notBefore(link.portalBase)).toBeGreaterThanOrEqual(
        before + 60_000,
      ),
    );
  });

  it("shows the new states in every supported language", async () => {
    checked(() => reply(pending, { expiresInMs: 4 * 60_000 }));
    await pass(10_000);
    for (const locale of LOCALES) {
      act(() => setLocaleOverride(locale));
      for (const text of [
        translate(locale, "portal.awaitingClinic"),
        translate(locale, "portal.autoChecking"),
        translate(locale, "portal.approvalTimeLeft", { count: 4 }),
      ])
        expect(screen.getByText(text)).toBeVisible();
    }
    act(() => setLocaleOverride(null));
  });

  it("says how long a request that staff may answer later stays open, not a minute countdown (#144)", async () => {
    checked(() => reply(pending, { expiresInMs: 24 * 3_600_000 }));
    await pass(10_000);
    // A day left (a few seconds gone): said in hours, rounded, with where the answer is looked for.
    expect(
      screen.getByText(
        translate("en", "portal.approvalStaffOpen", { count: 24 }),
      ),
    ).toBeVisible();
    expect(screen.queryByText(/Time left for this request/)).toBeNull();
    for (const locale of LOCALES) {
      act(() => setLocaleOverride(locale));
      expect(
        screen.getByText(
          translate(locale, "portal.approvalStaffOpen", { count: 24 }),
        ),
      ).toBeVisible();
    }
    act(() => setLocaleOverride(null));
  });
});

describe("the code a clinic emails (#141)", () => {
  const asked: PortalLinkSummary = {
    ...link,
    approvalStatus: "challenge_ready",
    approvalByCode: true,
  };
  const showing = (changes: Partial<PortalLinkSummary> = {}) => ({
    ...snapshot,
    portalLinks: [{ ...asked, ...changes }],
  });
  const codeBox = () =>
    screen.queryByRole("textbox", { name: "Code from your clinic's email" });
  const hint =
    "Enter the 9-digit code your clinic emailed you. Never use a code shown on a website.";
  const mismatch =
    "This code doesn't match this clinic. Check that you linked your clinic's real portal address, then try again.";
  const locked =
    "Too many codes were tried for this request, so myCarlos won't take another one. Contact your clinic.";

  it("asks for the code only when the clinic's verified challenge asks for one", () => {
    const { props, rerender } = fixture({ snapshot: showing() });
    expect(
      screen.getByText(
        "Your clinic emailed you a code to confirm this device. Enter it below.",
      ),
    ).toBeVisible();
    const box = codeBox()!;
    expect(box).toBeVisible();
    expect(box).toHaveAttribute("inputmode", "numeric");
    expect(box).toHaveAttribute("autocomplete", "one-time-code");
    expect(box).toHaveAttribute("spellcheck", "false");
    expect(box).toHaveAccessibleDescription(hint);
    expect(screen.getByRole("button", { name: "Confirm code" })).toBeEnabled();
    const states: [Partial<PortalLinkSummary>, string][] = [
      // Staff approval: no code is asked for.
      [
        { approvalByCode: false },
        "Your clinic's records system has picked up this request. Waiting for clinic staff to approve this device.",
      ],
      [
        { approvalCodeSubmitted: true },
        "Code sent. Waiting for your clinic to confirm this device. If it isn't confirmed within 10 minutes, ask again.",
      ],
      [{ approvalCodeLocked: true }, locked],
      [{ approvalStatus: "refused", approvalReason: "code_attempts" }, locked],
      [
        { approvalStatus: "accepted", clinicApproved: true },
        "Your clinic confirmed this device by code.",
      ],
    ];
    for (const [changes, said] of states) {
      rerender(<PortalDocuments {...props} snapshot={showing(changes)} />);
      expect(screen.getByText(said)).toBeVisible();
      expect(codeBox()).not.toBeInTheDocument();
    }
    rerender(<PortalDocuments {...props} snapshot={showing()} readOnly />);
    expect(codeBox()).not.toBeInTheDocument();
  });

  it("leaves focus where the patient moved it while the code was being sent", async () => {
    const { bridge, props, rerender, failures } = fixture({
      snapshot: showing(),
    });
    let refuse!: (error: unknown) => void;
    vi.mocked(bridge.submitApprovalCode!).mockImplementationOnce(
      () =>
        new Promise<void>((_, reject) => {
          refuse = reject;
        }),
    );
    const user = userEvent.setup();
    await user.type(codeBox()!, "482193645");
    const confirm = screen.getByRole("button", { name: "Confirm code" });
    await user.click(confirm);
    rerender(<PortalDocuments {...props} busy working />);
    expect(confirm).toBeDisabled();
    act(() => confirm.blur());
    expect(document.activeElement).toBe(document.body);
    // The patient goes on to another control while it is being sent.
    const elsewhere = screen.getByText("Show device details");
    act(() => elsewhere.focus());
    expect(elsewhere).toHaveFocus();
    refuse({ code: "approval_code_refused" });
    await waitFor(() => expect(failures).toHaveLength(1));
    rerender(<PortalDocuments {...props} />);
    // Not pulled back to the control that sent the code.
    expect(elsewhere).toHaveFocus();
    expect(confirm).not.toHaveFocus();
  });

  it("sends the code as typed to the native side only, and says it was sent", async () => {
    const { bridge, props, rerender, failures } = fixture({
      snapshot: showing(),
    });
    // As in the app, the vault read after the code was taken says so.
    const sent = showing({ approvalCodeSubmitted: true });
    vi.mocked(props.refresh).mockImplementation(async () => {
      rerender(<PortalDocuments {...props} snapshot={sent} />);
      return sent;
    });
    const user = userEvent.setup();
    await user.type(codeBox()!, "482 193 644");
    await user.click(screen.getByRole("button", { name: "Confirm code" }));
    await waitFor(() =>
      expect(bridge.submitApprovalCode).toHaveBeenCalledWith(
        link.id,
        "482 193 644",
      ),
    );
    expect(bridge.submitApprovalCode).toHaveBeenCalledOnce();
    await waitFor(() => expect(codeBox()).not.toBeInTheDocument());
    expect(failures).toEqual([]);
    expect(screen.getByRole("status")).toHaveTextContent(
      "Code sent. Waiting for your clinic to confirm this device. If it isn't confirmed within 10 minutes, ask again.",
    );
    // The form went with focus in it: focus moves to this device's
    // heading, not to the page.
    await waitFor(() =>
      expect(document.activeElement).toBe(
        document.getElementById(`portal-link-title-${link.id}`),
      ),
    );
  });

  it("puts focus back on the control it left once the clinic work is over", async () => {
    const { bridge, props, rerender, failures } = fixture({
      snapshot: showing(),
    });
    let refuse!: (error: unknown) => void;
    vi.mocked(bridge.submitApprovalCode!).mockImplementationOnce(
      () =>
        new Promise<void>((_, reject) => {
          refuse = reject;
        }),
    );
    const user = userEvent.setup();
    await user.type(codeBox()!, "482193645");
    const confirm = screen.getByRole("button", { name: "Confirm code" });
    await user.click(confirm);
    // The app disables clinic controls while the work runs, and focus falls
    // to the page.
    rerender(<PortalDocuments {...props} busy working />);
    expect(confirm).toBeDisabled();
    act(() => confirm.blur());
    expect(document.activeElement).toBe(document.body);
    // A failure that is not about the code itself (a code to correct takes
    // focus to its field instead, below).
    refuse({ code: "approval_code_refused" });
    await waitFor(() => expect(failures).toHaveLength(1));
    // Not while it is still disabled; then back where it was.
    expect(document.activeElement).toBe(document.body);
    rerender(<PortalDocuments {...props} />);
    await waitFor(() => expect(document.activeElement).toBe(confirm));
  });

  it("says beside it when a code does not match this clinic, and keeps it to correct", async () => {
    const { bridge, failures } = fixture({ snapshot: showing() });
    vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce({
      code: "approval_code_mismatch",
      message: "native text",
    });
    const user = userEvent.setup();
    await user.type(codeBox()!, "482193645");
    const confirm = screen.getByRole("button", { name: "Confirm code" });
    await user.click(confirm);
    await waitFor(() => expect(screen.getByText(mismatch)).toBeVisible());
    expect(codeBox()).toHaveAttribute("aria-invalid", "true");
    expect(codeBox()).toHaveAccessibleDescription(`${hint} ${mismatch}`);
    expect(codeBox()).toHaveValue("482193645");
    // Said politely where it is, and nothing else is reported. Focus goes
    // from Confirm code to the field, which the reason describes, even though
    // it never left Confirm code (as when the error comes back before the
    // browser moves focus off the disabled button).
    expect(screen.getByText(mismatch)).toHaveAttribute("aria-live", "polite");
    expect(failures).toEqual([]);
    await waitFor(() => expect(codeBox()).toHaveFocus());
    // Correcting it clears the message.
    await user.type(codeBox()!, "{Backspace}4");
    expect(screen.queryByText(mismatch)).not.toBeInTheDocument();
    expect(codeBox()).not.toHaveAttribute("aria-invalid");
    vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce({
      code: "approval_code_format",
    });
    await user.click(confirm);
    expect(
      await screen.findByText(
        "Enter the 9 digits of the code from your clinic's email.",
      ),
    ).toBeVisible();
  });

  it("says when no more codes are taken, and passes other failures on", async () => {
    const { bridge, failures } = fixture({ snapshot: showing() });
    const user = userEvent.setup();
    vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce({
      code: "approval_code_locked",
    });
    await user.type(codeBox()!, "482193644");
    await user.click(screen.getByRole("button", { name: "Confirm code" }));
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent(locked),
    );
    expect(codeBox()).toHaveValue("");
    expect(failures).toEqual([]);
    const offline = { code: "portal_link_incomplete" };
    vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce(offline);
    await user.type(codeBox()!, "482193644");
    await user.click(screen.getByRole("button", { name: "Confirm code" }));
    await waitFor(() => expect(failures).toEqual([offline]));
  });

  it("says what a code met in the app's language, also after it changes", async () => {
    const { bridge } = fixture({ snapshot: showing() });
    const user = userEvent.setup();
    const confirm = () => screen.getByRole("button", { name: "Confirm code" });
    try {
      // Sent: the panel's status line.
      await user.type(codeBox()!, "482193644");
      await user.click(confirm());
      await waitFor(() =>
        expect(screen.getByRole("status")).toHaveTextContent(
          translate("en", "portal.codeSubmitted"),
        ),
      );
      act(() => setLocaleOverride("fr"));
      expect(screen.getByRole("status")).toHaveTextContent(
        translate("fr", "portal.codeSubmitted"),
      );
      expect(screen.getByRole("status")).not.toHaveTextContent(
        translate("en", "portal.codeSubmitted"),
      );
      act(() => setLocaleOverride("en"));
      // Not this clinic's code: the message beside the field.
      vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce({
        code: "approval_code_mismatch",
      });
      await user.type(codeBox()!, "482193645");
      await user.click(confirm());
      await screen.findByText(mismatch);
      act(() => setLocaleOverride("fr"));
      expect(
        screen.getByText(translate("fr", "portal.codeMismatch")),
      ).toBeVisible();
      expect(screen.queryByText(mismatch)).not.toBeInTheDocument();
      act(() => setLocaleOverride("en"));
      // No more codes taken: the panel's status line again.
      vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce({
        code: "approval_code_locked",
      });
      await user.click(confirm());
      await waitFor(() =>
        expect(screen.getByRole("status")).toHaveTextContent(locked),
      );
      act(() => setLocaleOverride("fr"));
      expect(screen.getByRole("status")).toHaveTextContent(
        translate("fr", "portal.codeLocked"),
      );
      expect(screen.getByRole("status")).not.toHaveTextContent(locked);
    } finally {
      act(() => setLocaleOverride("en"));
    }
  });

  it("fits a 360 px window at 200% text, message included", async () => {
    const { bridge } = fixture({ snapshot: showing() });
    vi.mocked(bridge.submitApprovalCode!).mockRejectedValueOnce({
      code: "approval_code_mismatch",
    });
    const user = userEvent.setup();
    await user.type(codeBox()!, "482193645");
    await user.click(screen.getByRole("button", { name: "Confirm code" }));
    await screen.findByText(mismatch);
    await page.viewport(360, 780);
    const oldSize = document.documentElement.style.fontSize;
    try {
      document.documentElement.style.fontSize = "200%";
      expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(360);
      const button = screen.getByRole("button", { name: "Confirm code" });
      for (const control of [codeBox()!, button]) {
        const box = control.getBoundingClientRect();
        expect(box.left).toBeGreaterThanOrEqual(0);
        expect(box.right).toBeLessThanOrEqual(360);
        expect(box.height).toBeGreaterThanOrEqual(44);
      }
      expect(button.scrollWidth).toBeLessThanOrEqual(button.clientWidth);
      if (import.meta.env.VITE_CAPTURE_PORTAL_UI === "1") {
        const section = screen.getByRole("region", {
          name: "Connected clinics",
        });
        await page.viewport(360, Math.ceil(section.scrollHeight) + 50);
        await page
          .getByRole("region", { name: "Connected clinics" })
          .screenshot({ path: "portal-code-narrow-200.png" });
      }
    } finally {
      document.documentElement.style.fontSize = oldSize;
      await page.viewport(1100, 760);
    }
  });

  it("asks for the code in every supported language", () => {
    fixture({ snapshot: showing() });
    for (const locale of LOCALES) {
      act(() => setLocaleOverride(locale));
      expect(
        screen.getByRole("textbox", {
          name: translate(locale, "portal.codeLabel"),
        }),
      ).toHaveAccessibleDescription(translate(locale, "portal.codeHint"));
      expect(
        screen.getByText(translate(locale, "portal.codeNeeded")),
      ).toBeVisible();
      expect(
        screen.getByRole("button", {
          name: translate(locale, "portal.codeSubmit"),
        }),
      ).toBeVisible();
    }
    act(() => setLocaleOverride(null));
  });
});

describe("clinic documents that failed their checks (#143)", () => {
  it("says on the clinic's card how many could not be verified, and Try again checks them again", async () => {
    const refused: PortalLinkSummary = {
      ...link,
      clinicApproved: true,
      approvalStatus: "accepted",
      refusedDeliveries: 2,
    };
    const { bridge, props, rerender } = fixture({
      snapshot: { ...snapshot, portalLinks: [refused] },
    });
    const forget = vi.fn().mockResolvedValue(undefined);
    bridge.forgetRefusedDeliveries = forget;
    let finish!: () => void;
    vi.mocked(bridge.checkDocuments!).mockReturnValue(
      new Promise((resolve) => {
        finish = () => resolve({ added: 0, refused: 0, receiptsPending: 0 });
      }),
    );
    rerender(<PortalDocuments {...props} />);
    const line = screen.getByText(
      humanText(
        "2 documents from this clinic could not be verified. Ask the clinic to send them again.",
      ),
    );
    expect(line).toBeVisible();
    const tryAgain = screen.getByRole("button", {
      name: humanText("Try again for FAKE Clinic"),
    });
    expect(tryAgain).toHaveTextContent("Try again");
    expect(tryAgain).toHaveAccessibleDescription(line.textContent!);
    await userEvent.setup().click(tryAgain);
    await waitFor(() => expect(bridge.checkDocuments).toHaveBeenCalledOnce());
    expect(forget).toHaveBeenCalledExactlyOnceWith("fake-link");
    // Forgotten first, then checked again, in the same operation.
    expect(forget.mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(bridge.checkDocuments!).mock.invocationCallOrder[0],
    );
    // While it runs the button is disabled and focus falls to the page (as
    // the browser does for a disabled control); once it has ended and the
    // document is still not verified, focus is back on Try again.
    rerender(<PortalDocuments {...props} busy />);
    expect(tryAgain).toBeDisabled();
    act(() => tryAgain.blur());
    expect(document.body).toHaveFocus();
    act(() => finish());
    await waitFor(() => expect(bridge.checkDocuments).toHaveBeenCalledOnce());
    expect(document.body).toHaveFocus();
    rerender(<PortalDocuments {...props} />);
    await waitFor(() => expect(tryAgain).toHaveFocus());

    // Nothing to try again with while the vault is read-only.
    rerender(<PortalDocuments {...props} readOnly />);
    expect(
      screen.queryByRole("button", {
        name: humanText("Try again for FAKE Clinic"),
      }),
    ).not.toBeInTheDocument();
    expect(line).toBeVisible();

    // None remembered: nothing is said.
    rerender(
      <PortalDocuments
        {...props}
        snapshot={{
          ...snapshot,
          portalLinks: [{ ...refused, refusedDeliveries: 0 }],
        }}
      />,
    );
    expect(line).not.toBeInTheDocument();
  });
  it("gives focus to the clinic's name when its documents verified on Try again", async () => {
    const refused: PortalLinkSummary = {
      ...link,
      clinicApproved: true,
      approvalStatus: "accepted",
      refusedDeliveries: 1,
    };
    const { bridge, props, rerender } = fixture({
      snapshot: { ...snapshot, portalLinks: [refused] },
    });
    bridge.forgetRefusedDeliveries = vi.fn().mockResolvedValue(undefined);
    let finish!: () => void;
    vi.mocked(bridge.checkDocuments!).mockReturnValue(
      new Promise((resolve) => {
        finish = () => resolve({ added: 1, refused: 0, receiptsPending: 0 });
      }),
    );
    rerender(<PortalDocuments {...props} />);
    await userEvent.setup().click(
      screen.getByRole("button", {
        name: humanText("Try again for FAKE Clinic"),
      }),
    );
    await waitFor(() => expect(bridge.checkDocuments).toHaveBeenCalledOnce());
    // The document verified: none is remembered any more.
    rerender(
      <PortalDocuments
        {...props}
        snapshot={{
          ...snapshot,
          portalLinks: [{ ...refused, refusedDeliveries: 0 }],
        }}
      />,
    );
    act(() => finish());
    await waitFor(() =>
      expect(
        screen.getByRole("heading", { name: "FAKE Clinic" }),
      ).toHaveFocus(),
    );
  });
  it("says it with each language's plural forms, and names the button with its words first", () => {
    for (const locale of LOCALES) {
      for (const count of [1, 2, 5, 22]) {
        const text = translate(locale, "portal.refusedDocuments", { count });
        expect(humanValue(text), `${locale} ${count}`).toContain(String(count));
      }
      const name = humanValue(
        translate(locale, "portal.tryAgainFor", { clinic: "FAKE Clinic" }),
      );
      expect(name).toContain("FAKE Clinic");
      // Label in name: the accessible name starts with the visible words.
      expect(
        name.startsWith(translate(locale, "portal.tryAgain")),
        locale,
      ).toBe(true);
    }
    // Polish: the genitive after the negated verb, in each plural form.
    const pl = (count: number) =>
      humanValue(translate("pl", "portal.refusedDocuments", { count }));
    expect(pl(1)).toBe(
      "Nie udało się zweryfikować 1 dokumentu z tej przychodni. Proszę zwrócić się do przychodni o ponowne wysłanie.",
    );
    for (const count of [2, 5, 22])
      expect(pl(count)).toBe(
        `Nie udało się zweryfikować ${count} dokumentów z tej przychodni. Proszę zwrócić się do przychodni o ponowne wysłanie.`,
      );
  });
});

// Gap tests (24 Nov), placed here, not at the end, so that the stacked #448 can add its own cases
// below without a clash.
describe("the identifiers and the emailed code, where they had no test", () => {
  const asked: PortalLinkSummary = {
    ...link,
    approvalStatus: "challenge_ready",
    approvalByCode: true,
  };
  const withCode = { ...snapshot, portalLinks: [asked] };
  const codeBox = () =>
    screen.getByRole("textbox", { name: "Code from your clinic's email" });

  it("selects the whole device code and fingerprint when they are reached by keyboard or by a click", async () => {
    fixture();
    const user = userEvent.setup();
    const code = screen.getByLabelText("Device code") as HTMLInputElement;
    const print = screen.getByLabelText(
      "Full device fingerprint",
    ) as HTMLTextAreaElement;
    // By keyboard: Tab onto the fields selects everything, to copy it whole.
    fireEvent.focus(code);
    expect(code.selectionEnd! - code.selectionStart!).toBe(code.value.length);
    fireEvent.focus(print);
    expect(print.selectionEnd! - print.selectionStart!).toBe(
      print.value.length,
    );
    // By a click that lands inside the text: still the whole of it.
    code.setSelectionRange(2, 2);
    await user.click(code);
    expect(code.selectionEnd! - code.selectionStart!).toBe(code.value.length);
    print.setSelectionRange(3, 3);
    await user.click(print);
    expect(print.selectionEnd! - print.selectionStart!).toBe(
      print.value.length,
    );
  });

  it("keeps the portal's wait when a code is refused as sent too often", async () => {
    const waits = new PortalWaits();
    const { bridge, failures } = fixture({ snapshot: withCode, waits });
    vi.mocked(bridge.submitApprovalCode!).mockRejectedValue({
      code: "portal_rate_limited",
      retryAfterMs: 120_000,
    });
    const user = userEvent.setup();
    await user.type(codeBox(), "482193644");
    const before = performance.now();
    await user.click(screen.getByRole("button", { name: "Confirm code" }));
    await waitFor(() =>
      expect(bridge.submitApprovalCode).toHaveBeenCalledOnce(),
    );
    await waitFor(() =>
      expect(waits.notBefore(asked.portalBase)).toBeGreaterThanOrEqual(
        before + 120_000,
      ),
    );
    // The code stays to be sent again once the wait is over.
    expect(codeBox()).toHaveValue("482193644");
    // The refusal also goes on to the app's own handling of a clinic failure.
    expect(failures).toEqual([
      { code: "portal_rate_limited", retryAfterMs: 120_000 },
    ]);
  });

  it("shows the compact check as working, and off, while clinic work runs, and as ready again after", () => {
    const { props, rerender } = fixture({ compact: true, working: true });
    const button = screen.getByRole("button", {
      name: "Clinic operation in progress…",
    });
    expect(button).toBeDisabled();
    expect(
      screen.queryByRole("button", { name: "Check for new documents" }),
    ).toBeNull();
    rerender(<PortalDocuments {...props} working={false} />);
    expect(
      screen.getByRole("button", { name: "Check for new documents" }),
    ).toBeEnabled();
  });
});

describe("Link another clinic (#145)", () => {
  const unlinked = unlinkedSnapshot;
  const addressBox = () => screen.queryByLabelText("Portal HTTPS address");
  const linkAnother = () =>
    screen.queryByRole("button", { name: "Link another clinic" });

  it("keeps the link form on the panel until a clinic is linked", () => {
    const { rerender, props } = fixture({ snapshot: unlinked });
    expect(addressBox()).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Connect and request approval" }),
    ).toBeVisible();
    expect(linkAnother()).toBeNull();
    // An attempt left incomplete is not a linked clinic: the form stays.
    rerender(
      <PortalDocuments
        {...props}
        snapshot={{ ...snapshot, portalLinks: [{ ...link, incomplete: true }] }}
      />,
    );
    expect(addressBox()).toBeVisible();
    expect(linkAnother()).toBeNull();
  });

  it("shows the form directly when the only clinic's device was removed from its portal (#293)", () => {
    const waits = new PortalWaits();
    const { props, rerender } = fixture({ waits });
    // A working link: the form waits behind the button.
    expect(addressBox()).toBeNull();
    expect(linkAnother()).not.toBeNull();
    // The portal says this device was removed: that link no longer counts as linked.
    waits.deviceRemoved(link.id);
    rerender(<PortalDocuments {...props} waits={waits} />);
    expect(addressBox()).toBeVisible();
    expect(linkAnother()).toBeNull();
    // A second, working clinic brings the button back, and the removed one stays an earlier attempt.
    rerender(
      <PortalDocuments
        {...props}
        waits={waits}
        snapshot={{
          ...snapshot,
          portalLinks: [
            link,
            { ...link, id: "link-2", clinicName: "FAKE Second Clinic" },
          ],
        }}
      />,
    );
    expect(addressBox()).toBeNull();
    expect(linkAnother()).not.toBeNull();
  });

  it("keeps what was typed and puts the focus on the panel's form when the last working link is removed under an open dialog (#293)", async () => {
    const waits = new PortalWaits();
    const { props, rerender } = fixture({ waits });
    const user = userEvent.setup();
    await user.click(linkAnother()!);
    const dialog = screen.getByRole("dialog");
    await user.type(
      within(dialog).getByLabelText("Portal HTTPS address"),
      "https://portal.example.test/patient",
    );
    // The portal says the only working device was removed, while the dialog is open.
    waits.deviceRemoved(link.id);
    rerender(<PortalDocuments {...props} waits={waits} />);
    // Not left in a dialog with no button to return to: the dialog is gone, the same form stands
    // on the panel with what was typed, and the focus is on its first field (not on the page).
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(linkAnother()).toBeNull();
    expect(addressBox()).toBeVisible();
    expect(addressBox()).toHaveValue("https://portal.example.test/patient");
    expect(addressBox()).toHaveFocus();
    expect(document.body).not.toHaveFocus();
  });

  it("keeps a dialog that is still behind a working link when another clinic's device is removed", async () => {
    const waits = new PortalWaits();
    const second = { ...link, id: "link-2", clinicName: "FAKE Second Clinic" };
    const { props, rerender } = fixture({
      waits,
      snapshot: { ...snapshot, portalLinks: [link, second] },
    });
    await userEvent.setup().click(linkAnother()!);
    waits.deviceRemoved(link.id);
    rerender(<PortalDocuments {...props} waits={waits} />);
    // One working clinic is left: the dialog stays open and the form stays behind the button.
    expect(screen.getByRole("dialog")).toBeVisible();
  });

  it("puts the linked clinics first, and the form behind Link another clinic", () => {
    fixture();
    expect(addressBox()).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Connect and request approval" }),
    ).toBeNull();
    // What the form's own sentences say goes with it into the dialog.
    expect(
      screen.queryByText(
        "Link myCarlos using the address and code shown in your patient portal.",
      ),
    ).toBeNull();
    const heading = screen.getByRole("heading", { name: "FAKE Clinic" });
    const button = linkAnother()!;
    expect(button).toBeVisible();
    expect(button).toHaveAttribute("aria-haspopup", "dialog");
    expect(
      heading.compareDocumentPosition(button) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    // Checking for new documents stays on the panel.
    expect(
      screen.getByRole("button", { name: "Check for new documents" }),
    ).toBeVisible();
  });

  it("opens the form in a dialog with focus in it, and Escape gives the focus back", async () => {
    fixture();
    const user = userEvent.setup();
    const button = linkAnother()!;
    await user.click(button);
    const dialog = screen.getByRole("dialog", { name: "Link another clinic" });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(dialog).toHaveAccessibleDescription(
      "Link myCarlos using the address and code shown in your patient portal.",
    );
    expect(document.activeElement).toBe(addressBox());
    expect(
      within(dialog).getByRole("button", {
        name: "Connect and request approval",
      }),
    ).toBeVisible();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(button);
    // Cancel and a click outside close it the same way.
    await user.click(button);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(button);
    await user.click(button);
    fireEvent.mouseDown(document.querySelector(".dialog-backdrop")!);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("sends a link from the dialog, closes it, and opens it empty for the next clinic", async () => {
    const second: PortalLinkSummary = {
      ...link,
      id: "fake-second-link",
      clinicName: "FAKE Second Clinic",
      portalBase: "https://second.example.test/patient",
    };
    const { bridge, props, rerender } = fixture();
    vi.mocked(bridge.connectPortal!).mockResolvedValue({
      link: second,
      approvalError: null,
    } as never);
    const next = { ...snapshot, portalLinks: [link, second] };
    vi.mocked(props.refresh).mockResolvedValue(next);
    const user = userEvent.setup();
    await user.click(linkAnother()!);
    await user.type(addressBox()!, "https://second.example.test/patient");
    await user.type(
      screen.getByLabelText("Linking code"),
      "01234567-89ABCDEFGH",
    );
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() =>
      expect(bridge.connectPortal).toHaveBeenCalledWith(
        expect.objectContaining({
          portalBase: "https://second.example.test/patient",
          code: "01234567-89ABCDEFGH",
        }),
      ),
    );
    rerender(<PortalDocuments {...props} snapshot={next} />);
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("heading", { name: "FAKE Second Clinic" }),
      ),
    );
    await user.click(linkAnother()!);
    expect(addressBox()).toHaveValue("");
  });

  it("says Link another clinic in every supported language", () => {
    onTestFinished(() => setLocaleOverride(null));
    for (const locale of LOCALES) {
      setLocaleOverride(locale);
      const { unmount } = fixture();
      expect(
        screen.getByRole("button", {
          name: translate(locale, "portal.linkAnother"),
        }),
      ).toBeVisible();
      unmount();
    }
  });
});

describe("what a screen reader is told in the clinic panel (clinic audit)", () => {
  const asked: PortalLinkSummary = {
    ...link,
    approvalStatus: "challenge_ready",
    approvalByCode: true,
  };
  const codeBox = () =>
    screen.getByRole("textbox", { name: "Code from your clinic's email" });
  const hint =
    "Enter the 9-digit code your clinic emailed you. Never use a code shown on a website.";
  const mismatch =
    "This code doesn't match this clinic. Check that you linked your clinic's real portal address, then try again.";
  const panelHeading = () =>
    screen.getByRole("heading", { name: "Connected clinics" });

  it("takes focus to a code's field when it needs correcting, so the reason is heard (S1)", async () => {
    const { bridge, props, rerender } = fixture({
      snapshot: { ...snapshot, portalLinks: [asked] },
    });
    let refuse!: (error: unknown) => void;
    vi.mocked(bridge.submitApprovalCode!).mockImplementationOnce(
      () =>
        new Promise<void>((_, reject) => {
          refuse = reject;
        }),
    );
    const user = userEvent.setup();
    await user.type(codeBox(), "482193645");
    const confirm = screen.getByRole("button", { name: "Confirm code" });
    await user.click(confirm);
    // The app disables clinic controls while the work runs: focus falls.
    rerender(<PortalDocuments {...props} busy working />);
    act(() => confirm.blur());
    refuse({ code: "approval_code_mismatch" });
    await screen.findByText(mismatch);
    rerender(<PortalDocuments {...props} />);
    // Not back to Confirm code, which says nothing of why: to the field,
    // which the reason describes.
    await waitFor(() => expect(codeBox()).toHaveFocus());
    expect(codeBox()).toHaveAccessibleDescription(`${hint} ${mismatch}`);
    expect(codeBox()).toHaveAttribute("aria-invalid", "true");
  });

  it("says which clinic each card's buttons act for (C3)", () => {
    const second: PortalLinkSummary = {
      ...link,
      id: "fake-second-link",
      clinicName: "FAKE Second Clinic",
      portalBase: "https://second.example.test/patient",
      approvalStatus: "expired",
      approvalCanRestart: true,
    };
    fixture({ snapshot: { ...snapshot, portalLinks: [asked, second] } });
    // The visible words stay the name; the clinic is the description.
    const copies = screen.getAllByRole("button", { name: "Copy device code" });
    expect(copies).toHaveLength(2);
    const [firstCopy, secondCopy] = copies;
    expect(firstCopy).toHaveAccessibleDescription("FAKE Clinic");
    expect(secondCopy).toHaveAccessibleDescription("FAKE Second Clinic");
    expect(
      screen.getByRole("button", { name: "Confirm code" }),
    ).toHaveAccessibleDescription("FAKE Clinic");
    const retries = screen.getAllByRole("button", {
      name: "Retry saved approval request",
    });
    expect(retries).toHaveLength(2);
    expect(retries[0]).toHaveAccessibleDescription("FAKE Clinic");
    expect(retries[1]).toHaveAccessibleDescription("FAKE Second Clinic");
    expect(
      screen.getByRole("button", { name: "Start a new approval request" }),
    ).toHaveAccessibleDescription("FAKE Second Clinic");
    // And the fields every card repeats.
    expect(
      screen.getAllByRole("textbox", { name: "Device code" })[1],
    ).toHaveAccessibleDescription("FAKE Second Clinic");
    expect(
      screen.getAllByRole("textbox", { name: "Full device fingerprint" })[0],
    ).toHaveAccessibleDescription("FAKE Clinic");
  });

  it("keeps focus on the panel's heading while a link is made, then on the clinic (C2)", async () => {
    const { bridge, props, rerender } = fixture({ snapshot: unlinkedSnapshot });
    const connect = pendingConnect();
    vi.mocked(bridge.connectPortal!).mockReturnValueOnce(connect.promise);
    const next = { ...snapshot, portalLinks: [link] };
    vi.mocked(props.refresh).mockResolvedValue(next);
    const user = userEvent.setup();
    await fillConnectForm();
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    // The form is disabled while the link is made: focus waits on the
    // panel's heading, not on the page.
    await waitFor(() => expect(panelHeading()).toHaveFocus());
    await act(async () =>
      connect.finish({ link, approvalError: null } as never),
    );
    rerender(<PortalDocuments {...props} snapshot={next} />);
    await waitFor(() =>
      expect(
        screen.getByRole("heading", { name: "FAKE Clinic" }),
      ).toHaveFocus(),
    );
  });

  it("leaves focus on the panel's heading when no link came of it, so the reason is heard (C2)", async () => {
    const { bridge, props } = fixture({ snapshot: unlinkedSnapshot });
    let refuse!: (error: unknown) => void;
    vi.mocked(bridge.connectPortal!).mockReturnValueOnce(
      new Promise((_, reject) => {
        refuse = reject;
      }) as never,
    );
    vi.mocked(props.refresh).mockResolvedValue(unlinkedSnapshot);
    const user = userEvent.setup();
    await fillConnectForm();
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    // Parked on the heading, which says what is happening.
    await waitFor(() => expect(panelHeading()).toHaveFocus());
    expect(panelHeading()).toHaveAccessibleDescription(
      "Connecting and requesting clinic approval…",
    );
    await act(async () => refuse({ code: "portal_link_code_rejected" }));
    // No focus move to talk over the reason, which the app's status line
    // gives; the form is the next stop from the heading.
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Connect and request approval" }),
      ).toBeEnabled(),
    );
    expect(panelHeading()).toHaveFocus();
    expect(panelHeading()).not.toHaveAccessibleDescription();
    expect(panelHeading()).not.toHaveAttribute("aria-describedby");
  });

  it("parks focus from the send, while the app first waits for other clinic work (C2)", async () => {
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    // As the app may: the link waits for an automatic check to finish.
    const run = async (operation: () => Promise<void>) => {
      await gate;
      await operation().catch(() => undefined);
    };
    const { bridge, props, rerender } = fixture({
      snapshot: unlinkedSnapshot,
      run,
    });
    vi.mocked(bridge.connectPortal!).mockReturnValueOnce(
      new Promise(() => undefined) as never,
    );
    const user = userEvent.setup();
    await fillConnectForm();
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    rerender(<PortalDocuments {...props} busy working />);
    await waitFor(() => expect(panelHeading()).toHaveFocus());
    expect(panelHeading()).toHaveAccessibleDescription(
      "Clinic operation in progress…",
    );
    expect(bridge.connectPortal).not.toHaveBeenCalled();
    release();
  });

  it("never pulls focus back from where the patient moved it during a link (C2)", async () => {
    const { bridge, props, rerender } = fixture({ snapshot: unlinkedSnapshot });
    let refuse!: (error: unknown) => void;
    vi.mocked(bridge.connectPortal!).mockReturnValueOnce(
      new Promise((_, reject) => {
        refuse = reject;
      }) as never,
    );
    vi.mocked(props.refresh).mockResolvedValue(unlinkedSnapshot);
    const outside = document.createElement("button");
    outside.textContent = "FAKE elsewhere";
    document.body.append(outside);
    onTestFinished(() => outside.remove());
    const user = userEvent.setup();
    await fillConnectForm();
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    await waitFor(() => expect(panelHeading()).toHaveFocus());
    act(() => outside.focus());
    // Clinic work state changes while linking re-run the park: it must
    // leave focus the patient moved.
    rerender(<PortalDocuments {...props} busy working />);
    expect(outside).toHaveFocus();
    rerender(<PortalDocuments {...props} />);
    await act(async () => refuse({ code: "portal_link_code_rejected" }));
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Connect and request approval" }),
      ).toBeEnabled(),
    );
    expect(outside).toHaveFocus();
  });

  it("keeps focus on the panel's heading while a link from the dialog is made (C2)", async () => {
    const { bridge } = fixture();
    const connect = pendingConnect();
    vi.mocked(bridge.connectPortal!).mockReturnValueOnce(connect.promise);
    const user = userEvent.setup();
    await user.click(
      screen.getByRole("button", { name: "Link another clinic" }),
    );
    await user.type(
      screen.getByLabelText("Portal HTTPS address"),
      "https://second.example.test/patient",
    );
    await user.type(
      screen.getByLabelText("Linking code"),
      "01234567-89ABCDEFGH",
    );
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(panelHeading()).toHaveFocus());
  });

  it("gives focus back to Link another clinic from the heading after a refused link (C2)", async () => {
    const { bridge } = fixture();
    let refuse!: (error: unknown) => void;
    vi.mocked(bridge.connectPortal!).mockReturnValueOnce(
      new Promise((_, reject) => {
        refuse = reject;
      }) as never,
    );
    const user = userEvent.setup();
    await user.click(
      screen.getByRole("button", { name: "Link another clinic" }),
    );
    await user.type(
      screen.getByLabelText("Portal HTTPS address"),
      "https://second.example.test/patient",
    );
    await user.type(
      screen.getByLabelText("Linking code"),
      "01234567-89ABCDEFGH",
    );
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    await waitFor(() => expect(panelHeading()).toHaveFocus());
    await act(async () => refuse({ code: "portal_link_code_rejected" }));
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Link another clinic" }),
      ).toHaveFocus(),
    );
  });
});

it("keeps manual check available for an explicit retry after bounded preemption is busy", async () => {
  setLocaleOverride("en");
  try {
    const { bridge, failures, props } = fixture();
    const user = userEvent.setup();
    vi.mocked(bridge.checkDocuments!)
      .mockRejectedValueOnce({
        code: "document_check_busy",
        message: "FAKE raw native detail",
      })
      .mockResolvedValue({ added: 0, refused: 0, receiptsPending: 0 });
    const button = screen.getByRole("button", {
      name: "Check for new documents",
    });
    await user.click(button);
    await waitFor(() => expect(failures).toHaveLength(1));
    expect(vaultErrorMessage(failures[0])).toBe(
      "A document check is stopping. Choose Check for new documents again in a moment.",
    );
    expect(button).toBeEnabled();
    expect(bridge.checkDocuments).toHaveBeenCalledTimes(1);
    await user.click(button);
    await waitFor(() => expect(bridge.checkDocuments).toHaveBeenCalledTimes(2));
    expect(props.setNotice).toHaveBeenCalled();
  } finally {
    setLocaleOverride(null);
  }
});

describe("Remove this link (#160)", () => {
  it("asks first, names the clinic and the device, removes only on confirm and says so", async () => {
    const user = userEvent.setup();
    const { bridge, props } = fixture();
    await user.click(screen.getByRole("button", { name: "Remove this link" }));
    const dialog = screen.getByRole("alertdialog");
    const text = visibleText(dialog.textContent ?? "");
    expect(text).toContain("FAKE Clinic");
    expect(text).toContain("myCarlos on Windows");
    expect(text).toContain("may still list this device");
    expect(bridge.removePortalLink).not.toHaveBeenCalled();
    await user.click(
      within(dialog).getByRole("button", { name: "Remove link" }),
    );
    await waitFor(() =>
      expect(bridge.removePortalLink).toHaveBeenCalledWith("fake-link"),
    );
    await waitFor(() => expect(props.refresh).toHaveBeenCalled());
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await waitFor(() =>
      expect(screen.getByRole("status").textContent).toContain("Link removed."),
    );
  });

  it("Cancel removes nothing and returns focus to the Remove button", async () => {
    const user = userEvent.setup();
    const { bridge } = fixture();
    await user.click(screen.getByRole("button", { name: "Remove this link" }));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(bridge.removePortalLink).not.toHaveBeenCalled();
    await waitFor(() =>
      expect(document.activeElement?.id).toBe("portal-remove-fake-link"),
    );
  });

  it("reads the card again when the vault refuses, and does not move focus", async () => {
    const user = userEvent.setup();
    const { bridge, props } = fixture();
    (bridge.removePortalLink as ReturnType<typeof vi.fn>).mockRejectedValue({
      code: "invalid",
    });
    await user.click(screen.getByRole("button", { name: "Remove this link" }));
    await user.click(screen.getByRole("button", { name: "Remove link" }));
    // The card is read again to say why; nothing else moves.
    await waitFor(() => expect(props.refresh).toHaveBeenCalled());
    expect(document.activeElement?.id).not.toBe("portal-link-title-fake-link");
  });

  it("offers no removal while notices are on for the clinic, and says so", () => {
    fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [{ ...link, noticesEnrolled: true }],
      },
    });
    expect(
      screen.queryByRole("button", { name: "Remove this link" }),
    ).toBeNull();
    expect(screen.getByText(/Document notices are on/)).toBeVisible();
  });

  it("offers no removal for a clinic whose documents are saved, and says why", () => {
    const { bridge } = fixture({
      snapshot: {
        ...snapshot,
        portalLinks: [{ ...link, hasDocuments: true }],
      },
    });
    bridge.removePortalLink = vi.fn();
    // The bridge was read at render; render again with the method present.
    const { unmount } = render(
      <PortalDocuments
        bridge={bridge}
        snapshot={{
          ...snapshot,
          portalLinks: [{ ...link, hasDocuments: true }],
        }}
        busy={false}
        readOnly={false}
        refresh={vi.fn()}
        run={async (operation) => operation()}
        setNotice={vi.fn()}
      />,
    );
    expect(
      screen.queryByRole("button", { name: "Remove this link" }),
    ).toBeNull();
    expect(
      screen.getAllByText(/saved in your vault, so this link stays/).length,
    ).toBeGreaterThan(0);
    unmount();
  });

  it("offers nothing in a read-only vault", () => {
    const { bridge } = fixture({ readOnly: true });
    expect(bridge.removePortalLink).not.toHaveBeenCalled();
    expect(
      screen.queryByRole("button", { name: "Remove this link" }),
    ).toBeNull();
  });

  it("puts focus on the next card's heading, else the previous one's", async () => {
    const user = userEvent.setup();
    const second = {
      ...link,
      id: "second-link",
      clinicName: "FAKE Second Clinic",
    };
    const both: VaultSnapshot = { ...snapshot, portalLinks: [link, second] };
    const { bridge } = fixture({ snapshot: both });
    await user.click(
      screen.getAllByRole("button", { name: "Remove this link" })[0],
    );
    await user.click(screen.getByRole("button", { name: "Remove link" }));
    await waitFor(() =>
      expect(bridge.removePortalLink).toHaveBeenCalledWith("fake-link"),
    );
    // The heading that follows the removed card is the one the focus rule names.
    await waitFor(() =>
      expect(document.activeElement?.id).toBe("portal-link-title-second-link"),
    );
  });
});

describe("scanning the portal's link QR (#639)", () => {
  const scanned = {
    portalUrl: "https://portal.example.test/patient",
    code: "FAKE0001-FAKE7-Q2M4K",
  };
  /** A phone with a stubbed scanner and a stubbed native reader: nothing opens a camera. */
  function phone(
    platform: string,
    scan: unknown = { status: "text", text: "FAKE-PAYLOAD" },
    parse: unknown = scanned,
  ) {
    const scanLinkQr = vi.fn().mockResolvedValue(scan);
    const parseLinkQr =
      parse instanceof Error
        ? vi.fn().mockRejectedValue(parse)
        : vi.fn().mockResolvedValue(parse);
    const made = fixture(
      { snapshot: unlinkedSnapshot },
      {
        platform: vi.fn().mockResolvedValue(platform),
        scanLinkQr,
        parseLinkQr,
      },
    );
    return { ...made, scanLinkQr, parseLinkQr };
  }
  const scanButton = () =>
    screen.getByRole("button", { name: "Scan the QR code" });

  // Android only: the iPhone scanner is not in this build (see the iPhone test below).
  it.each(["android"])(
    "fills the address and the code on %s, opens the camera only on the tap and sends nothing until Connect",
    async (platform) => {
      const { bridge, scanLinkQr, parseLinkQr } = phone(platform);
      const user = userEvent.setup();
      const button = await screen.findByRole("button", {
        name: "Scan the QR code",
      });
      // The camera is not opened by showing the form, only by the tap.
      expect(scanLinkQr).not.toHaveBeenCalled();
      expect(
        screen.getByText(/The camera opens only when you tap this/),
      ).toBeInTheDocument();
      await user.click(button);
      await waitFor(() =>
        expect(screen.getByLabelText("Portal HTTPS address")).toHaveValue(
          scanned.portalUrl,
        ),
      );
      expect(screen.getByLabelText("Linking code")).toHaveValue(scanned.code);
      // The scanned text went to native to be read, once, and nothing else was called.
      expect(scanLinkQr).toHaveBeenCalledTimes(1);
      expect(parseLinkQr).toHaveBeenCalledWith("FAKE-PAYLOAD");
      expect(bridge.connectPortal).not.toHaveBeenCalled();
      expect(bridge.linkPortal).not.toHaveBeenCalled();
      expect(screen.getByRole("status")).toHaveTextContent(
        "The address and code were filled in from the QR code.",
      );
      // A scan skips the step where the patient reads and types the address, so the line says to check it.
      expect(screen.getByRole("status")).toHaveTextContent(
        "Check that the address is your clinic's",
      );
      // The patient still chooses the name and taps Connect.
      await user.click(
        screen.getByRole("button", { name: "Connect and request approval" }),
      );
      await waitFor(() =>
        expect(bridge.connectPortal).toHaveBeenCalledWith({
          portalBase: scanned.portalUrl,
          code: scanned.code,
          deviceName: expect.stringContaining("myCarlos on"),
          profileId: null,
        }),
      );
      expect(bridge.connectPortal).toHaveBeenCalledTimes(1);
    },
  );

  it.each(["windows", "macos", "linux"])(
    "shows no scan button on %s, where the address and code are typed",
    async (platform) => {
      phone(platform);
      await screen.findByLabelText("Name for this device");
      expect(
        screen.queryByRole("button", { name: "Scan the QR code" }),
      ).not.toBeInTheDocument();
    },
  );

  it("shows no scan button when the build has no scanner", async () => {
    fixture(
      { snapshot: unlinkedSnapshot },
      { platform: vi.fn().mockResolvedValue("android") },
    );
    await screen.findByLabelText("Name for this device");
    expect(
      screen.queryByRole("button", { name: "Scan the QR code" }),
    ).not.toBeInTheDocument();
  });

  it("keeps typed entry working when the camera permission is refused", async () => {
    const { bridge, parseLinkQr } = phone("android", { status: "denied" });
    const user = userEvent.setup();
    await user.type(
      await screen.findByLabelText("Portal HTTPS address"),
      "https://portal.example.test/typed",
    );
    await user.click(scanButton());
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent(
        "The camera is off for myCarlos.",
      ),
    );
    // What was typed stays, nothing was read, and the form still works by hand.
    expect(screen.getByLabelText("Portal HTTPS address")).toHaveValue(
      "https://portal.example.test/typed",
    );
    expect(parseLinkQr).not.toHaveBeenCalled();
    await user.type(
      screen.getByLabelText("Linking code"),
      "01234567-89ABCDEFGH",
    );
    await user.click(
      screen.getByRole("button", { name: "Connect and request approval" }),
    );
    await waitFor(() =>
      expect(bridge.connectPortal).toHaveBeenCalledWith(
        expect.objectContaining({
          portalBase: "https://portal.example.test/typed",
          code: "01234567-89ABCDEFGH",
        }),
      ),
    );
  });

  it("shows no Scan button on an iPhone, whose scanner is not in this build, and the typed form stays", async () => {
    const { bridge, scanLinkQr } = phone("ios");
    // The platform answer arrives after the first render: wait for it before looking for the button.
    await waitFor(() => expect(bridge.platform).toHaveBeenCalled());
    await act(async () => {
      await Promise.resolve();
    });
    expect(
      screen.queryByRole("button", { name: "Scan the QR code" }),
    ).toBeNull();
    expect(
      screen.queryByText(/The camera opens only when you tap this/),
    ).toBeNull();
    expect(screen.getByLabelText("Portal HTTPS address")).toBeInTheDocument();
    expect(screen.getByLabelText("Linking code")).toBeInTheDocument();
    expect(scanLinkQr).not.toHaveBeenCalled();
  });

  it("changes nothing when the camera is closed without a scan", async () => {
    const { bridge, parseLinkQr } = phone("android", { status: "cancelled" });
    const user = userEvent.setup();
    await user.click(
      await screen.findByRole("button", { name: "Scan the QR code" }),
    );
    await waitFor(() => expect(scanButton()).toBeEnabled());
    expect(screen.getByLabelText("Portal HTTPS address")).toHaveValue("");
    expect(screen.getByLabelText("Linking code")).toHaveValue("");
    expect(parseLinkQr).not.toHaveBeenCalled();
    expect(bridge.connectPortal).not.toHaveBeenCalled();
  });

  it("says one plain thing for a QR code that is not the portal's, and fills nothing", async () => {
    const refusal = Object.assign(new Error("refused"), {
      code: "portal_link_qr",
      messageKey: "portal.errorQr",
    });
    const { bridge } = phone("android", undefined, refusal);
    const user = userEvent.setup();
    await user.click(
      await screen.findByRole("button", { name: "Scan the QR code" }),
    );
    await waitFor(() => expect(scanButton()).toBeEnabled());
    expect(screen.getByLabelText("Portal HTTPS address")).toHaveValue("");
    expect(screen.getByLabelText("Linking code")).toHaveValue("");
    expect(screen.getByRole("status")).toHaveTextContent(
      "That is not a myCarlos link code.",
    );
    expect(bridge.connectPortal).not.toHaveBeenCalled();
    expect(bridge.linkPortal).not.toHaveBeenCalled();
  });

  it("turns the button off while a scan is open, so a second tap cannot open a second camera", async () => {
    let finish!: (value: unknown) => void;
    const pending = new Promise((resolve) => {
      finish = resolve;
    });
    const scanLinkQr = vi.fn().mockReturnValue(pending);
    fixture(
      { snapshot: unlinkedSnapshot },
      {
        platform: vi.fn().mockResolvedValue("android"),
        scanLinkQr,
        parseLinkQr: vi.fn().mockResolvedValue(scanned),
      },
    );
    const user = userEvent.setup();
    await user.click(
      await screen.findByRole("button", { name: "Scan the QR code" }),
    );
    expect(scanButton()).toBeDisabled();
    await user.click(scanButton());
    expect(scanLinkQr).toHaveBeenCalledTimes(1);
    finish({ status: "cancelled" });
    await waitFor(() => expect(scanButton()).toBeEnabled());
  });

  it("has the scan wording in every language", () => {
    for (const locale of LOCALES) {
      for (const key of [
        "portal.scan",
        "portal.scanHelp",
        "portal.scanFilled",
        "portal.scanDenied",
        "portal.errorQr",
      ] as const) {
        const text = translate(locale, key);
        expect(text.trim(), `${locale} ${key}`).not.toBe("");
      }
      expect(translate(locale, "portal.scan")).not.toBe(
        translate(locale === "en" ? "es" : "en", "portal.scan"),
      );
    }
  });
});

describe("Stop checking and remove all attempts (#160)", () => {
  const kept = { ...link, hasDocuments: true, clinicApproved: true };
  const withLinks = (...links: PortalLinkSummary[]): VaultSnapshot => ({
    ...snapshot,
    portalLinks: links,
  });

  it("offers Stop checking, not Remove, for a clinic with saved documents, and asks first", async () => {
    const user = userEvent.setup();
    const { bridge, props } = fixture({ snapshot: withLinks(kept) });
    expect(
      screen.queryByRole("button", { name: "Remove this link" }),
    ).toBeNull();
    await user.click(
      screen.getByRole("button", { name: "Stop checking this clinic" }),
    );
    const dialog = screen.getByRole("alertdialog");
    expect(visibleText(dialog.textContent ?? "")).toContain("FAKE Clinic");
    expect(bridge.stopCheckingPortalLink).not.toHaveBeenCalled();
    await user.click(
      within(dialog).getByRole("button", { name: "Stop checking" }),
    );
    await waitFor(() =>
      expect(bridge.stopCheckingPortalLink).toHaveBeenCalledWith("fake-link"),
    );
    await waitFor(() => expect(props.refresh).toHaveBeenCalled());
    await waitFor(() =>
      expect(screen.getByRole("status").textContent).toContain(
        "No longer checking this clinic.",
      ),
    );
  });

  it("lists a stopped clinic with the earlier attempts, with its date and no check buttons", async () => {
    const user = userEvent.setup();
    fixture({
      snapshot: withLinks({ ...kept, stoppedAtMs: 1_700_000_000_000 }),
    });
    await user.click(
      await screen.findByRole("button", { name: /earlier attempt/ }),
    );
    expect(screen.getByText(/^Stopped on /)).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Stop checking this clinic" }),
    ).toBeNull();
  });

  // #675: the app sent `stoppedAtMs: null` for a link that was never stopped (the fakes left it
  // out, so no test saw it), and the card said "Stopped on 1969-12-31" and left the working list.
  it("keeps a link whose stopped time is null working, with no stopped date", () => {
    fixture({ snapshot: withLinks({ ...kept, stoppedAtMs: null }) });
    expect(
      screen.getByRole("button", { name: "Stop checking this clinic" }),
    ).toBeVisible();
    expect(screen.queryByText(/^Stopped on /)).toBeNull();
    expect(screen.queryByText(/1969|1970/)).toBeNull();
    expect(
      screen.queryByRole("button", { name: /earlier attempt/ }),
    ).toBeNull();
  });

  it("lists a clinic that removed this device, from what was saved, with the earlier attempts", async () => {
    const user = userEvent.setup();
    fixture({ snapshot: withLinks({ ...kept, clinicRemoved: true }) });
    await user.click(
      await screen.findByRole("button", { name: /earlier attempt/ }),
    );
    expect(
      screen.getByText(/was removed from your clinic portal account/),
    ).toBeVisible();
  });

  it("removes all incomplete attempts after asking, with the count in the button", async () => {
    const user = userEvent.setup();
    const attempt = (id: string): PortalLinkSummary => ({
      ...link,
      id,
      incomplete: true,
    });
    const { bridge, props } = fixture({
      snapshot: withLinks(kept, attempt("a1"), attempt("a2")),
    });
    await user.click(
      await screen.findByRole("button", { name: /earlier attempts/ }),
    );
    await user.click(
      screen.getByRole("button", {
        // The count is isolated for right-to-left text, so match the words and the count apart.
        name: (name) =>
          visibleText(name) === "Remove all incomplete attempts (2)",
      }),
    );
    const dialog = screen.getByRole("alertdialog");
    expect(bridge.removeIncompletePortalLinks).not.toHaveBeenCalled();
    await user.click(
      within(dialog).getByRole("button", { name: "Remove attempts" }),
    );
    await waitFor(() =>
      expect(bridge.removeIncompletePortalLinks).toHaveBeenCalledTimes(1),
    );
    await waitFor(() => expect(props.refresh).toHaveBeenCalled());
  });

  it("offers neither in a read-only vault", async () => {
    fixture({ readOnly: true, snapshot: withLinks(kept) });
    expect(
      screen.queryByRole("button", { name: "Stop checking this clinic" }),
    ).toBeNull();
  });
});

// Consent to receive a clinic's documents is implied by linking (Ben, 3 Dec 2026,
// pilot decision 3), so the patient is told how to unlink where the link is made.
describe("how to unlink, shown where a clinic is linked (pilot decision 3)", () => {
  const unlinkNotice =
    "To stop receiving a clinic's documents on this device, you can unlink it at any time: in Security, under Connected clinics, choose “Remove this link”, or “Stop checking this clinic” once documents from it are saved here. If document notices are on for that clinic, turn them off first. The clinic is not told when you unlink: it may still list this device and keep sending documents. To stop the clinic sending them, tell the clinic.";

  it("shows the notice beside the first link form, before anything is connected", () => {
    const { bridge } = fixture({ snapshot: unlinkedSnapshot });
    const notice = screen.getByText(unlinkNotice);
    expect(notice).toBeVisible();
    // Read before the button that makes the link.
    const connect = screen.getByRole("button", {
      name: "Connect and request approval",
    });
    expect(
      notice.compareDocumentPosition(connect) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(bridge.connectPortal).not.toHaveBeenCalled();
  });

  it("shows it in the Link another clinic dialog and keeps it beside the linked clinic's controls", async () => {
    fixture();
    // The panel of a linked clinic still says it, next to the control it names.
    expect(screen.getByText(unlinkNotice)).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Remove this link" }),
    ).toBeVisible();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Link another clinic" }));
    const dialog = screen.getByRole("dialog", { name: "Link another clinic" });
    expect(within(dialog).getByText(unlinkNotice)).toBeVisible();
  });

  it("names the real page, section and button labels in every language", () => {
    for (const locale of LOCALES) {
      const notice = translate(locale, "portal.unlinkNotice");
      for (const key of [
        "security.title",
        "portal.title",
        "portal.removeLink",
        "portal.stopLink",
      ] as const)
        expect(notice, `${locale}: ${key}`).toContain(translate(locale, key));
    }
  });

  // Unlinking is local to this device (#662 review, M1): the clinic is never told, so the
  // notice must not promise that the clinic stops; and both controls are hidden while
  // document notices are on (S1), so it says to turn those off first.
  it("says the clinic is not told and that notices must be turned off first", () => {
    const notice = translate("en", "portal.unlinkNotice");
    expect(notice).toContain("The clinic is not told when you unlink");
    expect(notice).toContain(
      "To stop the clinic sending them, tell the clinic.",
    );
    expect(notice).toContain(
      "If document notices are on for that clinic, turn them off first.",
    );
  });
});
