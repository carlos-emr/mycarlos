import { visibleText } from "../test/humanText";
import { translate } from "../i18n";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { VaultBridge, VaultSnapshot } from "../vault";
import { EvaluationBuildContext, EvaluationBuildProvider } from "./buildType";
import { OpenSourceNotices, type NoticesData } from "./OpenSourceNotices";
import { CreateVault, UnlockVault } from "./VaultAuth";
import { VaultLibrary } from "./VaultLibrary";

// The build switch on each screen (#728): an evaluation build keeps the synthetic-data banner; a
// release build has no synthetic-data title and no "Do not use real patient information", and the
// library says where the files are as a plain line. Everything here is FAKE.

const en = (key: Parameters<typeof translate>[1]) =>
  visibleText(translate("en", key));
const TITLE = en("frame.banner.title");
const WARNING = en("frame.banner.body");
const DEVICE_LINE = en(
  "interface.VaultLibrary.filesAndRecordDetailsAreEncryptedAnd",
);
const shown = () => visibleText(document.body.textContent ?? "");

function asBuild(evaluation: boolean, screenToShow: ReactNode) {
  return render(
    <EvaluationBuildContext.Provider value={evaluation}>
      {screenToShow}
    </EvaluationBuildContext.Provider>,
  );
}

const restoreBridge = {
  pickRestoreSource: vi.fn().mockResolvedValue(null),
  inspectRestore: vi.fn(),
  restore: vi.fn(),
};

const unlock = () => (
  <UnlockVault
    busy={false}
    notice=""
    autoLockMinutes={5}
    severalVaults={{}}
    onUnlock={vi.fn()}
    onRecover={vi.fn()}
    restoreBridge={restoreBridge}
    onRestored={vi.fn()}
    onReset={vi.fn()}
  />
);

const setUp = () => (
  <CreateVault
    busy={false}
    notice=""
    restoreBridge={restoreBridge}
    onRestored={vi.fn()}
    onCreate={vi.fn()}
  />
);

const vault = {
  capture: { epoch: "00000000-0000-4000-8000-000000000728", sequence: 1 },
  profiles: [{ id: "p1", displayName: "FAKE Avery", createdAtMs: 1 }],
  folders: [],
  records: [],
  recovery: null,
  recoveryKeySetAtMs: 1,
} as unknown as VaultSnapshot;

const library = () => {
  const bridge = {
    platform: vi.fn().mockResolvedValue("windows"),
    snapshot: vi.fn().mockImplementation(async () => structuredClone(vault)),
    isLockedPdf: vi.fn().mockResolvedValue(false),
    aiModelStatus: vi.fn().mockResolvedValue({ state: "notInstalled" }),
    aiCancel: vi.fn().mockResolvedValue(undefined),
  } as unknown as VaultBridge;
  return (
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
    />
  );
};

const noticesData: NoticesData = {
  ownLicence: "FAKE licence text",
  notices: { schema: 1, components: [], texts: {} },
};
const notices = () => (
  <OpenSourceNotices onBack={vi.fn()} load={async () => noticesData} />
);

afterEach(cleanup);

describe("the unlock screen by build type (#728)", () => {
  it("shows the synthetic-data banner in an evaluation build", () => {
    asBuild(true, unlock());
    expect(document.querySelector(".evaluation-banner")).not.toBeNull();
    expect(shown()).toContain(TITLE);
    expect(shown()).toContain(WARNING);
  });

  it("shows no synthetic-data title or warning in a release build", () => {
    asBuild(false, unlock());
    expect(document.querySelector(".evaluation-banner")).toBeNull();
    expect(shown()).not.toContain(TITLE);
    expect(shown()).not.toContain(WARNING);
  });
});

describe("the set-up screen by build type (#728)", () => {
  it("shows the synthetic-data banner in an evaluation build", () => {
    asBuild(true, setUp());
    expect(document.querySelector(".evaluation-banner")).not.toBeNull();
    expect(shown()).toContain(TITLE);
    expect(shown()).toContain(WARNING);
  });

  it("shows no synthetic-data title or warning in a release build", () => {
    asBuild(false, setUp());
    expect(document.querySelector(".evaluation-banner")).toBeNull();
    expect(shown()).not.toContain(TITLE);
    expect(shown()).not.toContain(WARNING);
  });
});

describe("the library by build type (#728)", () => {
  it("shows the synthetic-data banner with the device line in an evaluation build", () => {
    asBuild(true, library());
    const banner = document.querySelector(".evaluation-banner");
    expect(banner).not.toBeNull();
    expect(visibleText(banner?.textContent ?? "")).toContain(TITLE);
    expect(visibleText(banner?.textContent ?? "")).toContain(DEVICE_LINE);
    expect(document.querySelector(".library-device-note")).toBeNull();
  });

  it("keeps the device line as a plain line, with no synthetic-data title, in a release build", () => {
    asBuild(false, library());
    expect(document.querySelector(".evaluation-banner")).toBeNull();
    expect(shown()).not.toContain(TITLE);
    expect(shown()).not.toContain(WARNING);
    const line = document.querySelector(".library-device-note");
    expect(line?.tagName).toBe("P");
    expect(line?.getAttribute("role")).toBeNull();
    expect(visibleText(line?.textContent ?? "")).toBe(DEVICE_LINE);
  });
});

describe("the Open-source notices page names the build type (#728)", () => {
  it("says evaluation build in an evaluation build", async () => {
    asBuild(true, notices());
    await waitFor(() =>
      expect(
        visibleText(
          document.querySelector(".notice-build-type")?.textContent ?? "",
        ),
      ).toBe(en("interface.SecuritySettings.evaluationBuild")),
    );
  });

  it("says release build in a release build", async () => {
    asBuild(false, notices());
    await waitFor(() =>
      expect(
        visibleText(
          document.querySelector(".notice-build-type")?.textContent ?? "",
        ),
      ).toBe(en("interface.SecuritySettings.releaseBuild")),
    );
  });
});

describe("the app's own answer (#728)", () => {
  function Probe() {
    return (
      <EvaluationBuildContext.Consumer>
        {(evaluation) => (
          <p>{evaluation ? "FAKE evaluation" : "FAKE release"}</p>
        )}
      </EvaluationBuildContext.Consumer>
    );
  }

  it("stays an evaluation build when the app says evaluation", async () => {
    const buildType = vi.fn().mockResolvedValue("evaluation");
    render(
      <EvaluationBuildProvider bridge={{ buildType }}>
        <Probe />
      </EvaluationBuildProvider>,
    );
    await waitFor(() => expect(buildType).toHaveBeenCalledTimes(1));
    expect(screen.getByText("FAKE evaluation")).toBeVisible();
  });

  it("keeps the web build's answer when the app cannot say", async () => {
    const buildType = vi.fn().mockRejectedValue(new Error("FAKE: no app"));
    render(
      <EvaluationBuildProvider bridge={{ buildType }}>
        <Probe />
      </EvaluationBuildProvider>,
    );
    await waitFor(() => expect(buildType).toHaveBeenCalledTimes(1));
    // This test build is an evaluation build (vite.config.ts, no MYCARLOS_BUILD_TYPE).
    expect(screen.getByText("FAKE evaluation")).toBeVisible();
  });
});
