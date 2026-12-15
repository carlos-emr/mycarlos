import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LOCALES, setLocaleOverride, translate } from "../../i18n";
import type {
  ClinicSend,
  RequestCard,
  SendablePdf,
  SentList,
  SentSummary,
  VaultBridge,
} from "../../vault";
import { visibleText } from "../../test/humanText";
import { ClinicRequests as Panel } from "./ClinicRequests";

type PanelProps = Parameters<typeof Panel>[0];
/** The panel with an approved clinic link unless a test says otherwise. */
const ClinicRequests = (
  props: Omit<PanelProps, "linked"> & { linked?: boolean },
) => <Panel linked {...props} />;
import { NO_ANSWER_GRACE_MS, sentWords } from "./sendWords";

// The send screen (#282, slice 1) against a FAKE bridge. FAKE data only.

const AXE = {
  runOnly: {
    type: "tag" as const,
    values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"],
  },
};
const NOW = Date.UTC(2026, 11, 15, 12);
const EMERGENCY =
  "This is not for emergencies. If you need help now, call 911 or go to the nearest emergency department. The clinic may not read this for some days.";

afterEach(() => {
  cleanup();
  setLocaleOverride(null);
});

/** Matches an element whose own text is `expected` once Fluent's isolation marks are dropped. */
const shown =
  (expected: string) =>
  (_: string, node: Element | null): boolean =>
    node !== null &&
    [...node.childNodes].every((child) => child.nodeType === Node.TEXT_NODE) &&
    visibleText(node.textContent ?? "") === expected;

const t = (
  key: Parameters<typeof translate>[1],
  params?: Record<string, string | number>,
) => visibleText(translate("en", key, params));

function request(n: number, open = true): RequestCard {
  return {
    requestRef: `FAKE${String(n).padStart(18, "0")}`,
    provider: `Dr. FAKE Provider ${n}`,
    need: `FAKE: your home blood pressure log, week ${n}`,
    why: "FAKE: to adjust your medication at the next visit.",
    createdAtMs: NOW - 86_400_000,
    expiresAtMs: NOW + 6 * 86_400_000,
    maxFiles: 1,
    maxBytes: 20 * 1024 * 1024,
    open,
  };
}

function clinic(overrides: Partial<ClinicSend> = {}): ClinicSend {
  return {
    linkId: "FAKE-link-1",
    clinicName: "FAKE Family Clinic",
    problem: null,
    requests: [request(1)],
    unreadable: 0,
    ...overrides,
  };
}

const PDFS: SendablePdf[] = [
  {
    recordId: "FAKE-record-1",
    profileId: "FAKE-person",
    name: "FAKE blood pressure log.pdf",
    size: 250_000,
    importedAtMs: NOW,
  },
  {
    recordId: "FAKE-record-2",
    profileId: "FAKE-person",
    name: "FAKE scanned binder.pdf",
    size: 30 * 1024 * 1024,
    importedAtMs: NOW,
  },
];

function sentMessage(overrides: Partial<SentSummary> = {}): SentSummary {
  return {
    messageId: "FAKE-message-1",
    linkId: "FAKE-link-1",
    profileId: "FAKE-person",
    clinicName: "FAKE Family Clinic",
    status: "received",
    statusAtMs: NOW,
    queuedAtMs: NOW,
    expiresAtMs: NOW + 7 * 86_400_000,
    reason: null,
    files: [
      {
        name: "FAKE blood pressure log.pdf",
        mediaType: "application/pdf",
        size: 250_000,
      },
    ],
    unverifiedAck: false,
    portalSays: null,
    ...overrides,
  };
}

function bridge(
  clinics: ClinicSend[],
  sent: SentList = { messages: [], pruned: 0 },
): VaultBridge {
  return {
    sendClinics: vi.fn().mockResolvedValue(clinics),
    sentMessages: vi.fn().mockResolvedValue(sent),
    sendablePdfs: vi.fn().mockResolvedValue(PDFS),
    sendToClinic: vi.fn().mockResolvedValue({
      messageId: "FAKE-message-2",
      status: "received",
      problem: null,
    }),
    resumeSend: vi.fn().mockResolvedValue({
      messageId: "FAKE-message-2",
      status: "received",
      problem: null,
    }),
  } as unknown as VaultBridge;
}

describe("the requests from a clinic", () => {
  it("shows nothing while no clinic offers sending and nothing was sent", async () => {
    const fake = bridge([clinic({ problem: "notOffered", requests: [] })]);
    const { container } = render(<ClinicRequests bridge={fake} />);
    await waitFor(() => expect(fake.sentMessages).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });

  it("shows nothing on a bridge without sending", () => {
    const { container } = render(<ClinicRequests bridge={{} as VaultBridge} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("asks no portal anything while no clinic has approved this device", async () => {
    const fake = bridge([clinic()], {
      messages: [sentMessage()],
      pruned: 0,
    });
    const { container } = render(
      <ClinicRequests bridge={fake} linked={false} />,
    );
    // Give a load the time to have started, had it been allowed to.
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(fake.sendClinics).not.toHaveBeenCalled();
    expect(fake.sentMessages).not.toHaveBeenCalled();
    expect(container).toBeEmptyDOMElement();
  });

  it("shows the clinic's own words, says how many requests were left out, and offers no Send for a closed one", async () => {
    const fake = bridge([
      clinic({ requests: [request(1), request(2, false)], unreadable: 2 }),
    ]);
    render(<ClinicRequests bridge={fake} />);
    await screen.findByRole("heading", { name: "Requests from your clinic" });
    expect(screen.getByText(request(1).need)).toBeInTheDocument();
    expect(
      screen.getByText(shown(t("interface.send.unreadable", { count: 2 }))),
    ).toBeInTheDocument();
    expect(screen.getByText("This request is closed.")).toBeInTheDocument();
    const sends = screen.getAllByRole("button", { name: /^Send a file/ });
    expect(sends).toHaveLength(1);
    // The visible words lead the name, then what is asked for (WCAG 2.5.3).
    expect(visibleText(sends[0].getAttribute("aria-label") ?? "")).toBe(
      `Send a file, ${request(1).need}`,
    );
  });

  it("says why a clinic offers no sending now, without any request", async () => {
    render(
      <ClinicRequests
        bridge={bridge([clinic({ problem: "keyUnverified", requests: [] })])}
      />,
    );
    expect(
      await screen.findByText(
        "The clinic's key could not be checked, so nothing was sent.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Send a file/ })).toBeNull();
  });

  it("picks a PDF, reviews it with the emergency notice, and sends the ids only", async () => {
    const user = userEvent.setup();
    const fake = bridge([clinic()]);
    render(<ClinicRequests bridge={fake} />);
    await user.click(
      await screen.findByRole("button", { name: /^Send a file/ }),
    );
    expect(
      await screen.findByRole("heading", { name: "Choose a PDF you added" }),
    ).toBeInTheDocument();
    // Larger than the request allows: offered, but not choosable.
    expect(
      screen.getByRole("button", { name: /FAKE scanned binder\.pdf/ }),
    ).toBeDisabled();
    await user.click(
      screen.getByRole("button", { name: /FAKE blood pressure log\.pdf/ }),
    );
    await screen.findByRole("heading", { name: "Check before you send" });
    for (const line of [
      "To: FAKE Family Clinic",
      `Asked by: ${request(1).provider}`,
      "File: FAKE blood pressure log.pdf",
      "Type: PDF",
    ]) {
      expect(
        screen.getByText(
          (_, node) =>
            node?.tagName === "LI" &&
            visibleText(node.textContent ?? "") === line,
        ),
      ).toBeInTheDocument();
    }
    expect(screen.getByRole("note")).toHaveTextContent(EMERGENCY);
    const results = await axe.run(document.body, AXE);
    expect(results.violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Send" }));
    expect(fake.sendToClinic).toHaveBeenCalledWith(
      "FAKE-link-1",
      request(1).requestRef,
      "FAKE-record-1",
    );
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Sent. The clinic's portal has it.",
    );
  });

  it("offers Try again after a dropped connection, and resumes that message", async () => {
    const user = userEvent.setup();
    const fake = bridge([clinic()]);
    vi.mocked(fake.sendToClinic!).mockResolvedValue({
      messageId: "FAKE-message-2",
      status: "sending",
      problem: "unreachable",
    });
    render(<ClinicRequests bridge={fake} />);
    await user.click(
      await screen.findByRole("button", { name: /^Send a file/ }),
    );
    await user.click(
      await screen.findByRole("button", {
        name: /FAKE blood pressure log\.pdf/,
      }),
    );
    await user.click(await screen.findByRole("button", { name: "Send" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "The clinic's portal could not be reached. Try again.",
    );
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(fake.resumeSend).toHaveBeenCalledWith("FAKE-message-2");
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Try again" })).toBeNull(),
    );
  });

  it("sends nothing in a read-only vault", async () => {
    render(<ClinicRequests bridge={bridge([clinic()])} readOnly />);
    expect(
      await screen.findByRole("button", { name: /^Send a file/ }),
    ).toBeDisabled();
  });

  it("lists many requests and a long sent record (FAKE data)", async () => {
    const requests = Array.from({ length: 60 }, (_, n) => request(n));
    const messages = Array.from({ length: 200 }, (_, n) =>
      sentMessage({
        messageId: `FAKE-message-${n}`,
        status: n % 2 ? "filed" : "received",
      }),
    );
    render(
      <ClinicRequests
        bridge={bridge([clinic({ requests })], { messages, pruned: 3 })}
      />,
    );
    expect(
      await screen.findAllByRole("button", { name: /^Send a file/ }),
    ).toHaveLength(60);
    expect(
      screen.getAllByText(
        "Waiting for review at the clinic. It is not in your chart yet.",
      ),
    ).toHaveLength(100);
    expect(
      screen.getByText(shown(t("interface.send.pruned", { count: 3 }))),
    ).toBeInTheDocument();
  });
});

describe("the words of the sent record", () => {
  const words = (message: Partial<SentSummary>, now = NOW) =>
    sentWords(t, sentMessage(message), now);

  it("says each state as the contract does, never more", () => {
    expect(words({ status: "queued" })).toEqual([
      "Kept on this device. Nothing has been sent yet.",
    ]);
    expect(words({ status: "received" })).toEqual([
      "The clinic's portal says it has all of it. The clinic's system has not collected it yet.",
    ]);
    expect(words({ status: "filed" })).toEqual([
      "Waiting for review at the clinic. It is not in your chart yet.",
    ]);
    expect(words({ status: "refused", reason: "scan_rejected" })).toEqual([
      "Not accepted by the clinic: the virus check found something in the file.",
    ]);
    // The portal's own refusal carries no reason the app could check.
    expect(words({ status: "refused", reason: null })).toEqual([
      "The portal says it was not accepted.",
    ]);
    expect(words({ status: "cancelled", reason: "interrupted" })).toEqual([
      "Not sent: it was interrupted. Send it again if you still need to.",
    ]);
    const all = LOCALES.flatMap((locale) =>
      (
        [
          "queued",
          "sending",
          "received",
          "collected",
          "filed",
          "expired",
          "recalled",
        ] as const
      ).map((status) => translate(locale, "interface.send.status", { status })),
    ).join(" ");
    expect(all).not.toMatch(/\b(read|seen|reviewed)\b/i);
  });

  it("adds what only the portal claims, an answer that did not verify, and a clinic that never answered", () => {
    expect(
      words({
        status: "collected",
        portalSays: "expired",
        unverifiedAck: true,
      }),
    ).toEqual([
      "The clinic's system collected and checked it.",
      "The portal says the time ran out, but the clinic's system has not said so.",
      "An answer arrived that could not be checked as your clinic's. It was not used.",
    ]);
    const late = sentMessage({
      status: "collected",
      expiresAtMs: NOW,
    }).expiresAtMs;
    expect(
      words(
        { status: "collected", expiresAtMs: late },
        late + NO_ANSWER_GRACE_MS,
      ),
    ).toHaveLength(1);
    expect(
      words(
        { status: "collected", expiresAtMs: late },
        late + NO_ANSWER_GRACE_MS + 1,
      ),
    ).toContain("No answer from the clinic's system. Ask the clinic.");
  });

  it("gives the emergency notice in every language, with the number to call", () => {
    for (const locale of LOCALES) {
      const notice = translate(locale, "interface.send.emergency");
      expect(notice, locale).toContain("911");
    }
    expect(translate("en", "interface.send.emergency")).toBe(EMERGENCY);
  });
});
