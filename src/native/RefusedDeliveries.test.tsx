import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
import { humanText } from "../test/humanText";
import type { PortalLinkSummary } from "../vault";
import { RefusedDeliveries } from "./RefusedDeliveries";

// A clinic's documents that failed their checks (#143): said, with a way to ask for another check.
// Clinic names and addresses are FAKE.
type Key = Parameters<typeof translate>[1];
type Args = Record<string, string | number>;
const text = (key: Key, args?: Args) => translate("en", key, args);
const en = (key: Key, args?: Args) => humanText(text(key, args));

const link = (extra: Partial<PortalLinkSummary> = {}): PortalLinkSummary => ({
  id: "link-1",
  portalBase: "https://portal.fake.example",
  deviceName: "FAKE Kitchen laptop",
  profileId: "p1",
  clinicName: "FAKE Example Clinic",
  fingerprints: [],
  incomplete: false,
  deviceKeyId: "k1",
  deviceFingerprint: "f1",
  approvalRequested: true,
  clinicApproved: true,
  ...extra,
});

describe("a clinic's documents that could not be verified", () => {
  afterEach(cleanup);

  it.each([undefined, 0])(
    "shows nothing when there are none (%s)",
    (refusedDeliveries) => {
      const { container } = render(
        <RefusedDeliveries
          link={link({ refusedDeliveries })}
          disabled={false}
          onTryAgain={vi.fn()}
        />,
      );
      expect(container).toBeEmptyDOMElement();
    },
  );

  it.each([1, 3])(
    "says how many (%s) and offers Try again for that clinic",
    (count) => {
      render(
        <RefusedDeliveries
          link={link({ refusedDeliveries: count })}
          disabled={false}
          onTryAgain={vi.fn()}
        />,
      );
      expect(
        screen.getByText(en("portal.refusedDocuments", { count })),
      ).toBeVisible();
      const again = screen.getByRole("button", {
        name: en("portal.tryAgainFor", { clinic: "FAKE Example Clinic" }),
      });
      // The button is described by the sentence, so that a screen reader says what it is about.
      expect(again).toHaveAccessibleDescription(
        text("portal.refusedDocuments", { count }),
      );
      expect(again).toHaveTextContent(text("portal.tryAgain"));
    },
  );

  it("names the clinic by its address when it has no name", () => {
    render(
      <RefusedDeliveries
        link={link({ refusedDeliveries: 2, clinicName: null })}
        disabled={false}
        onTryAgain={vi.fn()}
      />,
    );
    expect(
      screen.getByRole("button", {
        name: en("portal.tryAgainFor", {
          clinic: "https://portal.fake.example",
        }),
      }),
    ).toBeVisible();
  });

  it("asks to try again once when pressed, and not before", () => {
    const onTryAgain = vi.fn();
    render(
      <RefusedDeliveries
        link={link({ refusedDeliveries: 2 })}
        disabled={false}
        onTryAgain={onTryAgain}
      />,
    );
    expect(onTryAgain).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button"));
    expect(onTryAgain).toHaveBeenCalledOnce();
  });

  it("is turned off while something else is running", () => {
    const onTryAgain = vi.fn();
    render(
      <RefusedDeliveries
        link={link({ refusedDeliveries: 2 })}
        disabled
        onTryAgain={onTryAgain}
      />,
    );
    expect(screen.getByRole("button")).toBeDisabled();
    fireEvent.click(screen.getByRole("button"));
    expect(onTryAgain).not.toHaveBeenCalled();
  });

  it("only says so, with no button, where trying again cannot be asked for", () => {
    render(
      <RefusedDeliveries
        link={link({ refusedDeliveries: 2 })}
        disabled={false}
      />,
    );
    expect(
      screen.getByText(en("portal.refusedDocuments", { count: 2 })),
    ).toBeVisible();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("gives each clinic's button its own id, so that two clinics' buttons never share one", () => {
    render(
      <>
        <RefusedDeliveries
          link={link({ id: "a", refusedDeliveries: 1 })}
          disabled={false}
          onTryAgain={vi.fn()}
        />
        <RefusedDeliveries
          link={link({ id: "b", refusedDeliveries: 1 })}
          disabled={false}
          onTryAgain={vi.fn()}
        />
      </>,
    );
    const ids = screen.getAllByRole("button").map((button) => button.id);
    expect(ids).toEqual(["portal-try-again-a", "portal-try-again-b"]);
  });
});
