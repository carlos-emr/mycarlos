import { expect, test, type Page } from "@playwright/test";
import { translate } from "./support/fluent";
import { fakeVaultWith, openDetails } from "./support/vaultFake";

// Every button and every key of the video player (#359, #628), with the REAL media element playing a
// FAKE 30-second clip with an audio tone (a WAV made in the page: both Chromium and WebKit decode
// it, it has a finite length and it can be sought), so that what each press does is read back from
// the element itself: where it is (`currentTime`), whether it plays (`paused`), its `volume` and
// `muted`, and whether the frame is full screen. Nothing is stood in for: the fake vault hands out an
// address that plays nothing, and the test swaps the element's source for the clip after the viewer
// opened.
//
// Each key is tried with the focus in each place a person's focus can be: just after the viewer
// opened, on the picture, on each of the nine buttons, on the scrubber, after a press on the picture
// and after a press on a button; in lower and upper case (Caps Lock). A key that a focused control
// owns (Space on a button, the arrows on the scrubber) is checked as that control's own action, once.
// A text field gets none of them.
//
// The spec reads the player by what a person sees (names, roles), not by its class names, so the
// same file runs against an older player (the page's own controls) to say what it did not do.

const VIDEO = "FAKE Video, Oct 6, 2026.mp4";
const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const NAME = {
  playPause: () => en("interface.VideoViewer.playPause"),
  // Named "Mute (m)", or "Unmute (m)" while it is muted in a player that names its action: either.
  mute: () => /^(Mute|Unmute) \(m\)$/,
  fullscreen: () => en("interface.VideoViewer.fullscreen"),
  back: () => en("interface.VideoViewer.backBig", { seconds: 10 }),
  forward: () => en("interface.VideoViewer.forwardBig", { seconds: 10 }),
  start: () => en("interface.VideoViewer.start"),
  end: () => en("interface.VideoViewer.end"),
  volumeDown: () => en("interface.VideoViewer.volumeDown"),
  volumeUp: () => en("interface.VideoViewer.volumeUp"),
};
const BUTTONS = Object.keys(NAME) as (keyof typeof NAME)[];

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    // The fake vault's address plays nothing: its failed load must not close the controls.
    document.addEventListener(
      "error",
      (event) => {
        if (event.target instanceof HTMLVideoElement)
          event.stopImmediatePropagation();
      },
      true,
    );
  });
});

// The default run is on a computer only (a CI job with a time limit); VIDEO_KEYS_FULL=1 adds the phone
// profile and every focus place.
test.beforeEach(async ({}, testInfo) => {
  test.skip(
    !process.env.VIDEO_KEYS_FULL && testInfo.project.name !== "desktop",
    "the default run is on a computer; VIDEO_KEYS_FULL=1 adds the phone profile",
  );
});

const viewer = (page: Page) => page.locator("section.video-viewer");
const button = (page: Page, name: string | RegExp) =>
  viewer(page).getByRole("button", { name, exact: true });

async function openWithClip(page: Page) {
  await fakeVaultWith(page, { start: "unlocked", videos: [VIDEO] });
  await page.goto("/");
  const details = await openDetails(page, VIDEO);
  await details
    .getByRole("button", {
      name: en("interface.VideoViewer.playVideo"),
      exact: true,
    })
    .click();
  await expect(viewer(page)).toBeVisible();
  await openClipInto(page);
}

/** Gives the open viewer's element a FAKE 30 s tone as a 16-bit mono WAV, played by the real element. */
async function openClipInto(page: Page) {
  await page.evaluate(async () => {
    const rate = 8000;
    const seconds = 30;
    const samples = rate * seconds;
    const bytes = new ArrayBuffer(44 + samples * 2);
    const view = new DataView(bytes);
    const text = (at: number, value: string) =>
      [...value].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
    text(0, "RIFF");
    view.setUint32(4, 36 + samples * 2, true);
    text(8, "WAVEfmt ");
    view.setUint32(16, 16, true);
    view.setUint16(20, 1, true);
    view.setUint16(22, 1, true);
    view.setUint32(24, rate, true);
    view.setUint32(28, rate * 2, true);
    view.setUint16(32, 2, true);
    view.setUint16(34, 16, true);
    text(36, "data");
    view.setUint32(40, samples * 2, true);
    for (let i = 0; i < samples; i++)
      view.setInt16(
        44 + i * 2,
        Math.round(Math.sin((2 * Math.PI * 440 * i) / rate) * 8000),
        true,
      );
    const video = document.querySelector("video")!;
    video.src = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
    await new Promise<void>((resolve, reject) => {
      video.addEventListener("loadedmetadata", () => resolve(), { once: true });
      setTimeout(() => reject(new Error("the clip did not load")), 10000);
    });
  });
  // The viewer has seen the length (its scrubber, where it has one, is on).
  await expect
    .poll(() => page.evaluate(() => document.querySelector("video")!.duration))
    .toBeGreaterThan(9);
}

type Seen = {
  t: number;
  paused: boolean;
  volume: number;
  muted: boolean;
  full: boolean;
  length: number;
};
const seen = (page: Page): Promise<Seen> =>
  page.evaluate(() => {
    const video = document.querySelector("video")!;
    return {
      t: video.currentTime,
      paused: video.paused,
      volume: video.volume,
      muted: video.muted,
      full: document.fullscreenElement !== null,
      length: video.duration,
    };
  });

/** The element put back where every case starts: paused at 30 % in, half volume, not muted, and out
 * of full screen. It does not touch the focus. */
async function reset(page: Page) {
  await page.evaluate(async () => {
    const video = document.querySelector("video")!;
    video.pause();
    video.muted = false;
    video.volume = 0.5;
    if (document.fullscreenElement) await document.exitFullscreen();
    video.currentTime = 15;
    // A seek is finished at "seeked", not when the property is set; and a key that played (K, Space) may leave a
    // play still starting in WebKit, so the element is paused once more after the seek and then left alone.
    await new Promise<void>((resolve) => {
      if (!video.seeking) return resolve();
      video.addEventListener("seeked", () => resolve(), { once: true });
      setTimeout(resolve, 2000);
    });
    video.pause();
  });
  // Settled: paused, and the same time twice a moment apart, near 15 (the cases compare with where it started,
  // so a frame of difference in where WebKit lands the seek does not matter, but a clock still running does).
  await expect
    .poll(
      async () => {
        const first = await seen(page);
        await page.waitForTimeout(80);
        const second = await seen(page);
        return {
          paused: first.paused && second.paused,
          still: second.t === first.t,
          near: Math.abs(second.t - 15) < 0.25,
        };
      },
      { timeout: 5000, message: "the player did not settle paused at 15 s" },
    )
    .toEqual({ paused: true, still: true, near: true });
}

/** Where the focus is when the key is pressed. */
const PLACES = [
  "just after opening",
  "on the picture",
  ...BUTTONS.map((name) => `on the ${name} button`),
  "on the scrubber",
  "after a press on the picture",
  "after a press on a button",
  // Where nothing in the viewer takes the focus by itself: the click puts it on the page behind or
  // on the dialog, and the keys must still reach the player.
  "after a press on the title",
  "after a press on the dialog's edge",
] as const;
type Place = (typeof PLACES)[number];

async function focusAt(page: Page, place: Place) {
  const video = viewer(page).locator("video");
  if (place === "just after opening") return;
  if (place === "on the picture") return void (await video.focus());
  if (place === "on the scrubber") {
    const scrub = viewer(page).getByRole("slider", {
      name: en("interface.VideoViewer.position"),
    });
    if ((await scrub.count()) === 0) return "no scrubber";
    return void (await scrub.focus());
  }
  if (place === "after a press on the picture") {
    await video.click();
    await reset(page);
    return;
  }
  if (place === "after a press on a button") {
    // A button that changes nothing the cases read: the focus stays on it.
    await button(page, NAME.volumeUp()).click();
    await reset(page);
    return;
  }
  if (place === "after a press on the title") {
    await viewer(page).locator("h2").click();
    await reset(page);
    return;
  }
  if (place === "after a press on the dialog's edge") {
    await viewer(page).click({ position: { x: 3, y: 3 } });
    await reset(page);
    return;
  }
  const name = place.replace(/^on the (.*) button$/, "$1") as keyof typeof NAME;
  await button(page, NAME[name]()).focus();
}

const onAButton = (place: Place) =>
  (place.endsWith(" button") && place.startsWith("on the ")) ||
  place === "after a press on a button";

type Case = {
  key: string;
  what: string;
  // The state the press leaves, as a check on what was read.
  holds: (after: Seen, before: Seen) => void;
  /** Places where a focused control owns this key: its own effect instead (checked below). */
  ownedBy?: (place: Place) => boolean;
};
const near = (actual: number, expected: number, digits = 1) =>
  expect(actual).toBeCloseTo(expected, digits);

const KEYS: Case[] = [
  ...["k", "K"].map((key) => ({
    key,
    what: "plays",
    holds: (after: Seen) => expect(after.paused).toBe(false),
  })),
  {
    key: "Space",
    what: "plays",
    holds: (after: Seen) => expect(after.paused).toBe(false),
    // Space on a focused button is that button's own press (once): checked on its own.
    ownedBy: onAButton,
  },
  ...["j", "J"].map((key) => ({
    key,
    what: "goes back 10 s",
    holds: (after: Seen, before: Seen) =>
      near(after.t, Math.max(0, before.t - 10)),
  })),
  ...["l", "L"].map((key) => ({
    key,
    what: "goes forward 10 s",
    holds: (after: Seen, before: Seen) => near(after.t, before.t + 10),
  })),
  {
    key: "ArrowLeft",
    what: "goes back 5 s",
    holds: (after: Seen, before: Seen) =>
      near(after.t, Math.max(0, before.t - 5)),
    // On the scrubber the arrows are the slider's own (one second a press): checked on its own.
    ownedBy: (place) => place === "on the scrubber",
  },
  {
    key: "ArrowRight",
    what: "goes forward 5 s",
    holds: (after: Seen, before: Seen) => near(after.t, before.t + 5),
    ownedBy: (place) => place === "on the scrubber",
  },
  {
    key: "ArrowUp",
    what: "raises the volume by a tenth",
    holds: (after: Seen) => near(after.volume, 0.6),
    ownedBy: (place) => place === "on the scrubber",
  },
  {
    key: "ArrowDown",
    what: "lowers the volume by a tenth",
    holds: (after: Seen) => near(after.volume, 0.4),
    ownedBy: (place) => place === "on the scrubber",
  },
  ...["m", "M"].map((key) => ({
    key,
    what: "mutes",
    holds: (after: Seen) => expect(after.muted).toBe(true),
  })),
  ...["f", "F"].map((key) => ({
    key,
    what: "goes full screen",
    holds: (after: Seen) => expect(after.full).toBe(true),
  })),
  {
    key: "Home",
    what: "goes to the start",
    holds: (after: Seen) => near(after.t, 0),
  },
  {
    key: "End",
    what: "goes to the end",
    holds: (after: Seen) => near(after.t, after.length, 0),
  },
];

// The whole matrix is long: every key at every place, on two device profiles. The default run (a CI
// job with a time limit) keeps the places a person is likeliest to be in and the ones that were
// broken, on a computer; VIDEO_KEYS_FULL=1 runs every place on both profiles (the WebKit config sets
// it). One test per place, with a page opened once: each key is tried in turn from the same start, and
// the test says every key that did not do what it should, not only the first.
const FULL = Boolean(process.env.VIDEO_KEYS_FULL);
const CORE_PLACES: readonly Place[] = [
  "just after opening",
  "on the picture",
  "on the scrubber",
  "on the mute button",
  "after a press on the title",
  "after a press on the dialog's edge",
];

for (const place of PLACES) {
  test(`with the focus ${place}, every key does what it says`, async ({
    page,
  }, testInfo) => {
    test.skip(
      !FULL && !CORE_PLACES.includes(place),
      "the default run keeps the core places; VIDEO_KEYS_FULL=1 runs them all",
    );
    test.skip(
      !FULL && testInfo.project.name !== "desktop",
      "the default run is on a computer; VIDEO_KEYS_FULL=1 adds the phone profile",
    );
    test.setTimeout(240_000);
    await openWithClip(page);
    const failed: string[] = [];
    for (const keyCase of KEYS) {
      if (keyCase.ownedBy?.(place)) continue;
      await reset(page);
      const skipped = await focusAt(page, place);
      test.skip(skipped === "no scrubber", "this player has no scrubber");
      await reset(page);
      const before = await seen(page);
      await page.keyboard.press(keyCase.key);
      try {
        // A key is handled at once; a seek and a play take a moment to show.
        await expect
          .poll(
            async () => {
              try {
                keyCase.holds(await seen(page), before);
                return true;
              } catch {
                return false;
              }
            },
            { timeout: 3000 },
          )
          .toBe(true);
      } catch {
        // What the page looked like when the key did not work (WebKit-only failures cannot be reproduced on
        // every machine, so the failure says where the focus was and where the video ended up a moment later).
        const where = await page.evaluate(() => {
          const el = document.activeElement as HTMLElement | null;
          const dialog = document.querySelector("[role=dialog]");
          return `${el?.tagName ?? "none"}${el?.id ? "#" + el.id : ""}${
            el?.getAttribute?.("aria-label")
              ? ` "${el.getAttribute("aria-label")}"`
              : ""
          }, inside the dialog: ${Boolean(dialog && el && dialog.contains(el))}`;
        });
        await page.waitForTimeout(800);
        failed.push(
          `${keyCase.key} (${keyCase.what}): before ${JSON.stringify(before)}, later ${JSON.stringify(
            await seen(page),
          )}, focus ${where}`,
        );
      }
    }
    expect(failed, `keys that did not work ${place}`).toEqual([]);
  });
}

test.describe("a key that a focused control owns is that control's own press, once", () => {
  test("Space and Enter on a focused button press it once", async ({
    page,
  }) => {
    await openWithClip(page);
    for (const key of ["Space", "Enter"]) {
      await reset(page);
      await button(page, NAME.mute()).focus();
      await page.keyboard.press(key);
      // Once: muted, not muted and un-muted again.
      await expect.poll(async () => (await seen(page)).muted).toBe(true);
      await page.waitForTimeout(150);
      expect((await seen(page)).muted, `${key} pressed Mute twice`).toBe(true);
      await reset(page);
      await button(page, NAME.playPause()).focus();
      await page.keyboard.press(key);
      await expect.poll(async () => (await seen(page)).paused).toBe(false);
      await page.waitForTimeout(150);
      expect((await seen(page)).paused, `${key} pressed Play twice`).toBe(
        false,
      );
    }
  });

  test("the arrows on the scrubber move it by a second, once, and leave the volume alone", async ({
    page,
  }) => {
    await openWithClip(page);
    const scrub = viewer(page).getByRole("slider", {
      name: en("interface.VideoViewer.position"),
    });
    test.skip((await scrub.count()) === 0, "this player has no scrubber");
    for (const [key, change] of [
      ["ArrowRight", 1],
      ["ArrowLeft", -1],
      ["ArrowUp", 1],
      ["ArrowDown", -1],
    ] as const) {
      await reset(page);
      await scrub.focus();
      await page.evaluate(
        () => (document.querySelector("video")!.currentTime = 5),
      );
      await expect.poll(async () => (await seen(page)).t).toBeCloseTo(5, 1);
      await page.keyboard.press(key);
      await expect
        .poll(async () => (await seen(page)).t, { message: key })
        .toBeCloseTo(5 + change, 1);
      expect((await seen(page)).volume, key).toBeCloseTo(0.5, 5);
    }
  });
});

test.describe("every button does what it says", () => {
  // One test per button, so that a button an older player does not have does not hide the others.
  const BUTTON_CASES: [string, (page: Page) => Promise<void>][] = [
    [
      "play or pause",
      async (page) => {
        await button(page, NAME.playPause()).click();
        await expect
          .poll(async () => (await seen(page)).paused, { message: "play" })
          .toBe(false);
        await button(page, NAME.playPause()).click();
        await expect
          .poll(async () => (await seen(page)).paused, { message: "pause" })
          .toBe(true);
      },
    ],
    [
      "forward and back 10 s",
      async (page) => {
        await button(page, NAME.forward()).click();
        await expect
          .poll(async () => (await seen(page)).t, { message: "forward" })
          .toBeCloseTo(25, 1);
        await button(page, NAME.back()).click();
        await expect
          .poll(async () => (await seen(page)).t, { message: "back" })
          .toBeCloseTo(15, 1);
      },
    ],
    [
      "to the end and to the start",
      async (page) => {
        await button(page, NAME.end()).click();
        await expect
          .poll(async () => (await seen(page)).t, { message: "end" })
          .toBeGreaterThan(29.5);
        await button(page, NAME.start()).click();
        await expect
          .poll(async () => (await seen(page)).t, { message: "start" })
          .toBeCloseTo(0, 1);
      },
    ],
    [
      "volume up and down",
      async (page) => {
        await button(page, NAME.volumeUp()).click();
        await expect
          .poll(async () => (await seen(page)).volume, { message: "volume up" })
          .toBeCloseTo(0.6, 1);
        await button(page, NAME.volumeDown()).click();
        await button(page, NAME.volumeDown()).click();
        await expect
          .poll(async () => (await seen(page)).volume, {
            message: "volume down",
          })
          .toBeCloseTo(0.4, 1);
      },
    ],
    [
      "mute and unmute",
      async (page) => {
        await button(page, NAME.mute()).click();
        await expect
          .poll(async () => (await seen(page)).muted, { message: "mute" })
          .toBe(true);
        await button(page, NAME.mute()).click();
        await expect
          .poll(async () => (await seen(page)).muted, { message: "unmute" })
          .toBe(false);
      },
    ],
    [
      "full screen, in and out",
      async (page) => {
        await button(page, NAME.fullscreen()).click();
        await expect
          .poll(async () => (await seen(page)).full, { message: "full screen" })
          .toBe(true);
        await button(page, NAME.fullscreen()).click();
        await expect
          .poll(async () => (await seen(page)).full, {
            message: "leave full screen",
          })
          .toBe(false);
      },
    ],
  ];
  for (const [label, run] of BUTTON_CASES)
    test(`the button for ${label}, pressed with the mouse`, async ({
      page,
    }) => {
      await openWithClip(page);
      await reset(page);
      await run(page);
    });

  test("every key still works after the viewer was closed and opened again", async ({
    page,
  }) => {
    await openWithClip(page);
    await viewer(page)
      .getByRole("button", { name: en("photo.close"), exact: true })
      .click();
    await expect(viewer(page)).toHaveCount(0);
    // The library offers the video again: its details are open behind, so the same button.
    await page
      .getByRole("button", {
        name: en("interface.VideoViewer.playVideo"),
        exact: true,
      })
      .click();
    await expect(viewer(page)).toBeVisible();
    // The element is a new one: it gets the clip again.
    await openClipInto(page);
    await reset(page);
    await viewer(page).locator("video").focus();
    for (const [key, holds] of [
      ["k", (s: Seen) => s.paused === false],
      ["m", (s: Seen) => s.muted === true],
    ] as const) {
      await page.keyboard.press(key);
      await expect
        .poll(async () => holds(await seen(page)), { message: key })
        .toBe(true);
    }
    await reset(page);
    await page.keyboard.press("l");
    await expect
      .poll(async () => (await seen(page)).t, { message: "l" })
      .toBeCloseTo(25, 1);
  });

  test("F enters full screen and F leaves it again", async ({ page }) => {
    await openWithClip(page);
    await reset(page);
    await viewer(page).locator("video").focus();
    await page.keyboard.press("f");
    await expect.poll(async () => (await seen(page)).full).toBe(true);
    await page.keyboard.press("f");
    await expect.poll(async () => (await seen(page)).full).toBe(false);
  });
});

test("the keys do nothing while the focus is in a text field", async ({
  page,
}) => {
  await openWithClip(page);
  await reset(page);
  await page.evaluate(() => {
    const field = document.createElement("input");
    field.type = "text";
    field.id = "fake-text-field";
    document.querySelector("section.video-viewer")!.appendChild(field);
    field.focus();
  });
  const before = await seen(page);
  for (const key of [
    "k",
    "K",
    " ",
    "j",
    "l",
    "m",
    "f",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "Home",
    "End",
  ])
    await page.keyboard.press(key);
  await page.waitForTimeout(200);
  const after = await seen(page);
  expect(after).toEqual(before);
});

// A real picture, to exercise the sizing with real metadata: a FAKE test pattern drawn on a canvas and
// recorded to a VP8 WebM in the page (Playwright's Chromium has no H.264, and no ffmpeg with test
// sources is on the machine). Chromium only: another engine may not record VP8.
for (const [label, width, height] of [
  ["16:9", 1280, 720],
  ["portrait (a phone's video)", 720, 1280],
] as const) {
  test(`a real ${label} picture fits a 1280 by 720 window, whole, with its controls and Close`, async ({
    page,
  }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop", "a computer's window");
    await page.setViewportSize({ width: 1280, height: 720 });
    await fakeVaultWith(page, { start: "unlocked", videos: [VIDEO] });
    await page.goto("/");
    const supported = await page.evaluate(
      () =>
        typeof MediaRecorder !== "undefined" &&
        MediaRecorder.isTypeSupported("video/webm;codecs=vp8"),
    );
    test.skip(!supported, "this engine does not record VP8");
    const details = await openDetails(page, VIDEO);
    await details
      .getByRole("button", {
        name: en("interface.VideoViewer.playVideo"),
        exact: true,
      })
      .click();
    await expect(viewer(page)).toBeVisible();
    await page.evaluate(
      async ([w, h]) => {
        const canvas = document.createElement("canvas");
        canvas.width = w;
        canvas.height = h;
        const context = canvas.getContext("2d")!;
        const recorder = new MediaRecorder(canvas.captureStream(30), {
          mimeType: "video/webm;codecs=vp8",
        });
        const pieces: Blob[] = [];
        recorder.ondataavailable = (event) => pieces.push(event.data);
        const started = performance.now();
        const draw = () => {
          const seconds = (performance.now() - started) / 1000;
          context.fillStyle = "#1d6fb8";
          context.fillRect(0, 0, w, h);
          context.fillStyle = "#ffffff";
          context.font = `bold ${Math.round(h / 9)}px sans-serif`;
          context.fillText(`FAKE ${seconds.toFixed(1)} s`, w / 10, h / 2);
          context.fillRect((seconds * 200) % (w - 80), h * 0.7, 80, 80);
          if (seconds < 1.5) requestAnimationFrame(draw);
        };
        draw();
        recorder.start(200);
        await new Promise((resolve) => setTimeout(resolve, 1700));
        const stopped = new Promise((resolve) => (recorder.onstop = resolve));
        recorder.stop();
        await stopped;
        const video = document.querySelector("video")!;
        video.src = URL.createObjectURL(
          new Blob(pieces, { type: "video/webm" }),
        );
        await new Promise<void>((resolve, reject) => {
          video.addEventListener("loadedmetadata", () => resolve(), {
            once: true,
          });
          setTimeout(() => reject(new Error("the clip did not load")), 10000);
        });
      },
      [width, height],
    );
    await expect
      .poll(() =>
        page.evaluate(() =>
          document
            .querySelector<HTMLElement>(".video-frame")
            ?.style.getPropertyValue("--video-ratio"),
        ),
      )
      .not.toBe("");
    const fit = await page.evaluate(() => {
      const dialog = document.querySelector<HTMLElement>(".video-viewer")!;
      const picture = document
        .querySelector<HTMLElement>("video")!
        .getBoundingClientRect();
      const parts = [
        "video",
        ".video-bar",
        ".video-slim",
        ".video-key-hint",
        ".dialog-actions .button",
      ].map((selector) => {
        const element = document.querySelector<HTMLElement>(selector);
        const box = element?.getBoundingClientRect();
        return {
          selector,
          shown: Boolean(box && box.height > 0),
          top: box?.top ?? 0,
          bottom: box?.bottom ?? 0,
        };
      });
      // Neither control row runs out of its box sideways.
      const sideways = [".video-bar", ".video-slim"].map((selector) => {
        const row = document.querySelector<HTMLElement>(selector)!;
        return { selector, over: row.scrollWidth - row.clientWidth };
      });
      return {
        scrolls: dialog.scrollHeight > dialog.clientHeight + 1,
        pictureWidth: picture.width,
        pictureHeight: picture.height,
        sideways,
        parts,
      };
    });
    // As drawn, the picture has its own shape: the whole element for a landscape one, and the part of
    // it the shape takes (bars at its sides) for a tall one in a frame no narrower than the bar needs.
    const shape = width / height;
    expect(
      Math.min(fit.pictureWidth, fit.pictureHeight * shape) / fit.pictureHeight,
    ).toBeCloseTo(shape, 1);
    expect(fit.pictureWidth).toBeGreaterThanOrEqual(24 * 16 - 40 - 1);
    for (const row of fit.sideways)
      expect(row.over, `${row.selector} runs out sideways`).toBeLessThanOrEqual(
        1,
      );
    expect(fit.scrolls).toBe(false);
    for (const part of fit.parts) {
      if (!part.shown) continue;
      expect(part.top, part.selector).toBeGreaterThanOrEqual(0);
      expect(part.bottom, part.selector).toBeLessThanOrEqual(720);
    }
  });
}
