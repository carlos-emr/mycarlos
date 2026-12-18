import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import { atLargeText } from "./support/textSize";
import {
  FAKE_IDS,
  fakeCalls,
  fakeUuid,
  fakeVaultWith,
  myRecords,
  scriptFake,
  sidebar,
} from "./support/vaultFake";

// Sending a file to a clinic that asked for it (#282, slice 1): the request card, picking a PDF the
// patient added, the review with the emergency notice, Send, and the sent record. The native side
// is the FAKE vault with one approved FAKE clinic; the send commands are scripted with large FAKE
// data (60 requests with long words, 150 sent messages) at 390 px and 1280 px, and at 200% text.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "the widths are set here (390 px and 1280 px); sending is for desktop in v1",
  );
});

const NOW = Date.UTC(2026, 11, 15, 12);
const LONG =
  "FAKE: your home blood pressure readings for the last four weeks, morning and evening, with the arm used and any symptoms such as dizziness or headache written beside each reading";

const request = (n: number, open = true) => ({
  requestRef: `FAKE${String(n).padStart(18, "0")}`,
  provider: `Dr. FAKE Provider-With-A-Very-Long-Hyphenated-Name ${n}`,
  need: n === 0 ? "FAKE: your home blood pressure log" : `${LONG} (${n})`,
  why: "FAKE: so that your medication can be adjusted at your next visit without another appointment first.",
  createdAtMs: NOW - 86_400_000,
  expiresAtMs: NOW + 6 * 86_400_000,
  maxFiles: 1,
  maxBytes: 20 * 1024 * 1024,
  open,
});

const CLINICS = [
  {
    linkId: FAKE_IDS.link,
    clinicName: "FAKE Riverside Family Health Team and Walk-In Clinic",
    problem: null,
    requests: Array.from({ length: 60 }, (_, n) => request(n, n % 7 !== 6)),
    unreadable: 1,
  },
];

const PDFS = [
  {
    recordId: fakeUuid(501),
    profileId: FAKE_IDS.profile,
    name: "FAKE blood pressure log.pdf",
    size: 250_000,
    importedAtMs: NOW,
  },
  {
    recordId: fakeUuid(502),
    profileId: FAKE_IDS.profile,
    name: "FAKE a scanned binder with a very long file name from the clinic visit in March.pdf",
    size: 30 * 1024 * 1024,
    importedAtMs: NOW,
  },
];

const STATES = [
  "queued",
  "received",
  "collected",
  "filed",
  "refused",
  "expired",
  "cancelled",
] as const;
const SENT = {
  messages: Array.from({ length: 150 }, (_, n) => ({
    messageId: fakeUuid(1000 + n),
    linkId: FAKE_IDS.link,
    profileId: FAKE_IDS.profile,
    clinicName: "FAKE Riverside Family Health Team and Walk-In Clinic",
    status: STATES[n % STATES.length],
    statusAtMs: NOW,
    queuedAtMs: NOW - n * 3_600_000,
    expiresAtMs: NOW + 86_400_000,
    reason:
      STATES[n % STATES.length] === "refused"
        ? "scan_rejected"
        : STATES[n % STATES.length] === "cancelled"
          ? "interrupted"
          : null,
    files: [
      {
        name: `FAKE result ${n} with a long descriptive name.pdf`,
        mediaType: "application/pdf",
        size: 400_000,
      },
    ],
    unverifiedAck: n === 2,
    portalSays: n === 2 ? "expired" : null,
  })),
  pruned: 4,
};

async function openShared(page: Page, sends: number) {
  await fakeVaultWith(page, { start: "unlocked", portal: "linked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // One answer per load: the first look, then one after each send.
  for (let n = 0; n <= sends; n += 1) {
    await scriptFake(page, "vault_send_clinics", { resolve: CLINICS });
    await scriptFake(page, "vault_sent_messages", { resolve: SENT });
  }
  await sidebar(page)
    .getByRole("button", {
      name: en("interface.LibrarySidebar.sharedWithMe"),
      exact: true,
    })
    .click();
  await expect(
    page.getByRole("heading", { name: en("interface.send.heading") }),
  ).toBeVisible();
}

async function expectNoSideways(page: Page, where: string) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow, `${where}: no sideways scrolling`).toBeLessThanOrEqual(0);
}

for (const width of [390, 1280]) {
  test(`a request is answered with a PDF the patient added, reviewed with the emergency notice, at ${width} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await openShared(page, 1);
    await scriptFake(page, "vault_sendable_pdfs", { resolve: PDFS });
    await scriptFake(page, "vault_send_to_clinic", {
      resolve: { messageId: fakeUuid(900), status: "received", problem: null },
    });

    const panel = page.locator(".send-panel");
    await expect(
      panel.getByRole("button", { name: /^Send a file/ }),
    ).toHaveCount(CLINICS[0].requests.filter((r) => r.open).length);
    await expect(
      panel.getByText(en("interface.send.unreadable", { count: 1 })),
    ).toBeVisible();
    await expect(
      panel.getByText(en("interface.send.status", { status: "filed" })),
    ).toHaveCount(SENT.messages.filter((m) => m.status === "filed").length);
    await expect(
      panel.getByText(en("interface.send.unverifiedAck")),
    ).toBeVisible();
    await expectNoSideways(page, `list at ${width}`);
    await expectNoAxeViolations(page, `list at ${width}`);

    await panel
      .getByRole("button", {
        name: en("interface.send.sendFileNamed", { need: request(0).need }),
      })
      .click();
    const pickHeading = page.getByRole("heading", {
      name: en("interface.send.pickHeading"),
    });
    await expect(pickHeading).toBeFocused();
    await expect(
      panel.getByRole("button", { name: /FAKE a scanned binder/ }),
    ).toBeDisabled();
    await expectNoSideways(page, `picker at ${width}`);
    await panel
      .getByRole("button", { name: /FAKE blood pressure log\.pdf/ })
      .click();

    await expect(
      page.getByRole("heading", { name: en("interface.send.reviewHeading") }),
    ).toBeFocused();
    await expect(panel.getByRole("note")).toHaveText(
      en("interface.send.emergency"),
    );
    await expect(
      panel.getByText(
        en("interface.send.to", { clinic: CLINICS[0].clinicName }),
      ),
    ).toBeVisible();
    await expectNoSideways(page, `review at ${width}`);
    await expectNoAxeViolations(page, `review at ${width}`);

    await panel
      .getByRole("button", { name: en("interface.send.send"), exact: true })
      .click();
    await expect(panel.getByRole("status")).toHaveText(
      en("interface.send.sent"),
    );
    expect(await fakeCalls(page, "vault_send_to_clinic")).toEqual([
      {
        request: {
          linkId: FAKE_IDS.link,
          requestRef: request(0).requestRef,
          recordId: fakeUuid(501),
        },
      },
    ]);
    await expectOnlyFakedCommands(page);
  });
}

test("the send screen reads at 200% text with no sideways scrolling, at 390 px", async ({
  page,
}) => {
  await atLargeText(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await openShared(page, 0);
  await scriptFake(page, "vault_sendable_pdfs", { resolve: PDFS });
  await expectNoSideways(page, "list at 200%");
  await page
    .locator(".send-panel")
    .getByRole("button", {
      name: en("interface.send.sendFileNamed", { need: request(0).need }),
    })
    .click();
  await page
    .locator(".send-panel")
    .getByRole("button", { name: /FAKE blood pressure log\.pdf/ })
    .click();
  await expect(page.locator(".send-panel").getByRole("note")).toBeVisible();
  await expectNoSideways(page, "review at 200%");
  await expectNoAxeViolations(page, "review at 200%");
  // Going back keeps the patient's place: the picker's heading has the focus.
  await page
    .getByRole("button", { name: en("interface.send.back"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("interface.send.pickHeading") }),
  ).toBeFocused();
});

test("nothing about sending shows while the clinic does not offer it", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", portal: "linked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // The fake's own answers: no clinic offers sending, nothing was sent.
  await sidebar(page)
    .getByRole("button", {
      name: en("interface.LibrarySidebar.sharedWithMe"),
      exact: true,
    })
    .click();
  await expect(
    page.getByRole("heading", {
      name: en("interface.LibrarySidebar.sharedWithMe"),
      level: 1,
    }),
  ).toBeVisible();
  await expect.poll(() => fakeCalls(page, "vault_sent_messages")).toEqual([{}]);
  await expect(page.locator(".send-panel")).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});
