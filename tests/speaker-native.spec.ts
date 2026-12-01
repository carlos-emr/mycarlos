import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { translate } from "./support/fluent";
import { fakeCalls, fakeEndClip, fakeVaultWith } from "./support/vaultFake";

// The speaker of the microphone test where the web view cannot route sound itself (WKWebView on a
// Mac, #636 follow-up): the app lists the outputs and plays the test's clip on the chosen one.
//
// Chromium has `AudioContext.setSinkId`; this spec removes it before the page loads, which is what
// WebKit looks like to the page. The native side is the fake vault (support/vaultFake.ts): its
// `audio_outputs` answers a list of FAKE names and its `audio_play_clip` records what it was sent and
// plays nothing, so this proves the page's side of the route (the list, the choice, what is sent, the
// Stop). That the sound comes out of the chosen output needs a real Mac.

test.use({
  channel: "chromium",
  launchOptions: {
    args: [
      "--use-fake-device-for-media-stream",
      "--use-fake-ui-for-media-stream",
    ],
  },
});

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);
const OUTPUTS = ["FAKE Built-in speakers", "FAKE Headphones"];
const KEY = "mycarlos.testSpeaker.v1";

test.beforeEach(async ({ page, context }) => {
  await context.grantPermissions(["camera", "microphone"]);
  await page.addInitScript(() => {
    // The dialog offers video only where the recorder can write MP4; this Chromium may not.
    const supported = MediaRecorder.isTypeSupported.bind(MediaRecorder);
    MediaRecorder.isTypeSupported = (type: string) =>
      type.startsWith("video/mp4") ? true : supported(type);
    // Whether the page played the clip itself: it must not, when the app does.
    const sources: AudioBufferSourceNode[] = [];
    const createSource = AudioContext.prototype.createBufferSource;
    AudioContext.prototype.createBufferSource = function () {
      const node = createSource.call(this);
      sources.push(node);
      return node;
    };
    Reflect.set(window, "__playbackSources", sources);
    try {
      window.localStorage.removeItem("mycarlos.testSpeaker.v1");
    } catch {
      // Storage is not available: nothing was remembered.
    }
  });
});

/** Takes `setSinkId` away before the page loads: what WebKit looks like to the page. */
async function asWebKit(page: Page) {
  await page.addInitScript(() => {
    delete (AudioContext.prototype as { setSinkId?: unknown }).setSinkId;
  });
}

async function openPreview(page: Page, outputs: string[]) {
  await fakeVaultWith(page, {
    start: "unlocked",
    platform: "macos",
    audioOutputs: outputs,
  });
  await page.goto("/");
  await page
    .getByRole("button", {
      name: en("interface.RecordDialog.recordAVideo"),
      exact: true,
    })
    .click();
  const dialog = page.getByRole("dialog", {
    name: en("interface.RecordDialog.recordAVideo"),
  });
  await dialog
    .getByRole("button", {
      name: en("interface.RecordDialog.useTheCameraAndMicrophone"),
    })
    .click();
  await expect(
    dialog.getByRole("button", {
      name: en("interface.RecordDialog.startRecording"),
    }),
  ).toBeEnabled();
  return dialog;
}

const sourcesMade = (page: Page) =>
  page.evaluate(
    () => (Reflect.get(window, "__playbackSources") as unknown[]).length,
  );

test("a web view without setSinkId lists the app's outputs, plays the clip through the app on the chosen one, and remembers it", async ({
  page,
}) => {
  await asWebKit(page);
  const dialog = await openPreview(page, OUTPUTS);
  const speaker = dialog.getByRole("combobox", {
    name: en("interface.RecordDialog.speaker"),
  });
  await expect(speaker).toBeVisible();
  // The app's names, with the system's default shown until one is chosen.
  await expect(speaker.locator("option")).toHaveText([
    en("interface.RecordDialog.systemDefaultDevice"),
    ...OUTPUTS,
  ]);
  await expectNoAxeViolations(page, "the recorder with the app's speaker list");
  await speaker.selectOption({ label: "FAKE Headphones" });
  expect(await page.evaluate((key) => localStorage.getItem(key), KEY)).toBe(
    '"FAKE-output-2"',
  );

  await dialog
    .getByRole("button", { name: en("interface.RecordDialog.testMicrophone") })
    .click();
  await expect(
    dialog.getByText(en("interface.RecordDialog.microphoneTestRecording")),
  ).toBeVisible();
  // About three seconds later the app is asked to play the clip, on the chosen output.
  await expect(
    dialog.getByText(en("interface.RecordDialog.microphoneTestPlaying")),
  ).toBeVisible({ timeout: 10_000 });
  const calls = await fakeCalls(page, "audio_play_clip");
  expect(calls).toHaveLength(1);
  const request = calls[0].request as {
    outputId: string;
    sampleRate: number;
    channels: number;
    pcm: string;
  };
  expect(Object.keys(request).sort()).toEqual([
    "channels",
    "outputId",
    "pcm",
    "sampleRate",
  ]);
  expect(request.outputId).toBe("FAKE-output-2");
  expect(request.sampleRate).toBeGreaterThanOrEqual(8_000);
  expect([1, 2]).toContain(request.channels);
  // About three seconds of 16-bit sound, in base64: not empty, and within what the app accepts.
  const bytes = Buffer.from(request.pcm, "base64").length;
  expect(bytes).toBeGreaterThan(request.sampleRate * request.channels * 2 * 1);
  expect(bytes).toBeLessThanOrEqual(480_000 * 2 * 2);
  // The page did not play it itself too.
  expect(await sourcesMade(page)).toBe(0);
  // It ends by itself when the app says the clip ended, and nothing failed.
  await fakeEndClip(page);
  await expect(
    dialog.getByRole("button", {
      name: en("interface.RecordDialog.testMicrophone"),
    }),
  ).toBeVisible({ timeout: 10_000 });
  await expect(
    dialog.getByText(en("interface.RecordDialog.microphoneTestFailed")),
  ).toHaveCount(0);
  // The vault was not touched.
  expect(await fakeCalls(page, "vault_video_start")).toHaveLength(0);
});

test("Stop while the app plays the clip ends it in the app", async ({
  page,
}) => {
  await asWebKit(page);
  const dialog = await openPreview(page, OUTPUTS);
  await dialog
    .getByRole("combobox", { name: en("interface.RecordDialog.speaker") })
    .selectOption({ label: "FAKE Built-in speakers" });
  await dialog
    .getByRole("button", { name: en("interface.RecordDialog.testMicrophone") })
    .click();
  await expect(
    dialog.getByText(en("interface.RecordDialog.microphoneTestPlaying")),
  ).toBeVisible({ timeout: 10_000 });
  await dialog
    .getByRole("button", {
      name: en("interface.RecordDialog.stopTestingMicrophone"),
    })
    .click();
  await expect
    .poll(async () => (await fakeCalls(page, "audio_stop_clip")).length)
    .toBeGreaterThanOrEqual(1);
  await expect(
    dialog.getByRole("button", {
      name: en("interface.RecordDialog.testMicrophone"),
    }),
  ).toBeVisible();
});

test("with the default output (none chosen) the page plays the clip itself, as before", async ({
  page,
}) => {
  await asWebKit(page);
  const dialog = await openPreview(page, OUTPUTS);
  await dialog
    .getByRole("button", { name: en("interface.RecordDialog.testMicrophone") })
    .click();
  await expect(
    dialog.getByText(en("interface.RecordDialog.microphoneTestPlaying")),
  ).toBeVisible({ timeout: 10_000 });
  expect(await fakeCalls(page, "audio_play_clip")).toHaveLength(0);
  expect(await sourcesMade(page)).toBe(1);
});

for (const [what, outputs] of [
  ["no native outputs", []],
  ["one native output", ["FAKE Built-in speakers"]],
] as const) {
  test(`a platform with ${what} shows no speaker list and says nothing`, async ({
    page,
  }) => {
    await asWebKit(page);
    const dialog = await openPreview(page, [...outputs]);
    await expect(
      dialog.getByRole("combobox", {
        name: en("interface.RecordDialog.speaker"),
      }),
    ).toHaveCount(0);
    await expect(dialog.getByText("FAKE Built-in speakers")).toHaveCount(0);
  });
}

test("Chromium keeps its own route: the app's outputs are not listed, and the clip is not sent to the app", async ({
  page,
}) => {
  // setSinkId is there: the page routes the sound itself (its own list, from the browser), whatever
  // the app could list.
  const dialog = await openPreview(page, OUTPUTS);
  for (const name of OUTPUTS) {
    await expect(dialog.getByRole("option", { name })).toHaveCount(0);
  }
  await dialog
    .getByRole("button", { name: en("interface.RecordDialog.testMicrophone") })
    .click();
  await expect(
    dialog.getByText(en("interface.RecordDialog.microphoneTestPlaying")),
  ).toBeVisible({ timeout: 10_000 });
  expect(await fakeCalls(page, "audio_play_clip")).toHaveLength(0);
  expect(await fakeCalls(page, "audio_outputs")).toHaveLength(0);
});
