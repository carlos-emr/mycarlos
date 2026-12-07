import { describe, expect, it, vi } from "vitest";
import type { PortalLinkSummary, VaultBridge, VaultSnapshot } from "../vault";
import { checkClinicDocuments, type DocumentCheck } from "./documentCheck";
import { PortalWaits } from "./useApprovalPolling";

// checkClinicDocuments (#128): one check for new clinic documents, then the
// vault read again. The text it leads to is tested in documentCheck.test.ts;
// this is what it does with the issues the check reports. FAKE links only.

const link = (id: string, portalBase: string) =>
  ({ id, portalBase }) as PortalLinkSummary;
const LINKS = [
  link("link-a", "https://portal-a.example.org"),
  link("link-b", "https://portal-b.example.org"),
];
const vault = {
  id: "FAKE vault read after the check",
} as unknown as VaultSnapshot;

const found = (issues?: DocumentCheck["issues"]): DocumentCheck => ({
  added: 1,
  refused: 0,
  receiptsPending: 0,
  ...(issues ? { issues } : {}),
});
const issue = (linkId: string, code: string) => ({
  linkId,
  clinicName: `FAKE Clinic ${linkId}`,
  code,
});

function setUp(check: () => Promise<DocumentCheck>) {
  const order: string[] = [];
  const bridge = {
    checkDocuments: vi.fn(async () => {
      order.push("check");
      return check();
    }),
  } as unknown as VaultBridge;
  const refresh = vi.fn(async () => {
    order.push("refresh");
    return vault;
  });
  return { bridge, refresh, order };
}

describe("checkClinicDocuments", () => {
  it("returns what the check found and the vault read after it", async () => {
    const result = found();
    const { bridge, refresh, order } = setUp(async () => result);

    const checked = await checkClinicDocuments({
      bridge,
      links: LINKS,
      refresh,
    });

    expect(checked).toEqual({ result, vault });
    expect(order).toEqual(["check", "refresh"]);
  });

  it("holds back only the portal that asked to wait, with the default wait", async () => {
    const waits = new PortalWaits();
    const { bridge, refresh } = setUp(async () =>
      found([issue("link-b", "portal_rate_limited")]),
    );

    await checkClinicDocuments({ bridge, links: LINKS, waits, refresh });

    expect(waits.waiting("https://portal-b.example.org")).toBe(true);
    expect(waits.waiting("https://portal-a.example.org")).toBe(false);
    expect(waits.isRemoved("link-b")).toBe(false);
  });

  it("remembers a device the portal removed, and nothing else for that link", async () => {
    const waits = new PortalWaits();
    const { bridge, refresh } = setUp(async () =>
      found([
        issue("link-a", "portal_device_removed"),
        issue("link-b", "portal_unreachable"),
      ]),
    );

    await checkClinicDocuments({ bridge, links: LINKS, waits, refresh });

    expect(waits.isRemoved("link-a")).toBe(true);
    expect(waits.isRemoved("link-b")).toBe(false);
    expect(waits.waiting("https://portal-a.example.org")).toBe(false);
    expect(waits.waiting("https://portal-b.example.org")).toBe(false);
  });

  it("ignores a wait asked for a link it was not given", async () => {
    const waits = new PortalWaits();
    const { bridge, refresh } = setUp(async () =>
      found([issue("link-gone", "portal_rate_limited")]),
    );

    await checkClinicDocuments({
      bridge,
      links: [LINKS[0]],
      waits,
      refresh,
    });

    for (const { portalBase } of LINKS) {
      expect(waits.waiting(portalBase)).toBe(false);
    }
  });

  it("keeps no wait or removal when a lock ended the session during the check", async () => {
    const waits = new PortalWaits();
    const { bridge, refresh } = setUp(async () => {
      waits.clear(); // the app locked while the check was out
      return found([
        issue("link-a", "portal_rate_limited"),
        issue("link-b", "portal_device_removed"),
      ]);
    });

    const checked = await checkClinicDocuments({
      bridge,
      links: LINKS,
      waits,
      refresh,
    });

    expect(checked.vault).toBe(vault);
    expect(waits.waiting("https://portal-a.example.org")).toBe(false);
    expect(waits.isRemoved("link-b")).toBe(false);
  });

  it("reads the vault again and passes the error on when the check fails", async () => {
    const waits = new PortalWaits();
    const failure = new Error("FAKE check failure");
    const { bridge, refresh, order } = setUp(async () => {
      throw failure;
    });

    await expect(
      checkClinicDocuments({ bridge, links: LINKS, waits, refresh }),
    ).rejects.toBe(failure);
    expect(order).toEqual(["check", "refresh"]);
    expect(refresh).toHaveBeenCalledTimes(1);
  });

  it("works with no waits to keep and a check that lists no issues", async () => {
    const { bridge, refresh } = setUp(async () =>
      found([
        issue("link-a", "portal_rate_limited"),
        issue("link-b", "portal_device_removed"),
      ]),
    );
    await expect(
      checkClinicDocuments({ bridge, links: LINKS, refresh }),
    ).resolves.toMatchObject({ vault });

    const empty = setUp(async () => found());
    await expect(
      checkClinicDocuments({
        bridge: empty.bridge,
        links: LINKS,
        waits: new PortalWaits(),
        refresh: empty.refresh,
      }),
    ).resolves.toMatchObject({ vault });
  });
});
