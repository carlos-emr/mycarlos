import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import { fakeCalls, fakeVaultWith, openDetails } from "./support/vaultFake";

// The buttons under a video (#359): one icon each, in four groups (playback, skip, volume, jump),
// no button for the arrows' 5 s skip (the keys still do it, and a line says so), the 10 s buttons
// and the J and L keys, play/pause and mute drawn from the video's own state. The journey a
// patient takes: open the document's details, press Play video, use the buttons and the keys,
// close.
//
// The native side is faked (support/vaultFake.ts), and so is what a browser cannot do here: the
// fake vault holds no video file, and a headless Chromium cannot decode the vault's MP4 anyway.
// So this spec gives the media element a clock of its own (a hundred seconds, now at 30) and keeps
// the address's failed load from reaching the page. It checks the real component, its icons, its
// layout and its keys; whether real frames play on a real device is the installed app's journey.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const VIDEO = "FAKE Video, Oct 6, 2026.mp4";
const PLAY = "M8 5v14l11-7Z";
const PAUSE = "M9 6v12M15 6v12";

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const clocks = new WeakMap<
      HTMLMediaElement,
      { time: number; paused: boolean }
    >();
    const clock = (element: HTMLMediaElement) => {
      let state = clocks.get(element);
      if (!state) {
        state = { time: 30, paused: true };
        clocks.set(element, state);
      }
      return state;
    };
    const media = HTMLMediaElement.prototype;
    Object.defineProperty(media, "duration", {
      configurable: true,
      get: () => 100,
    });
    Object.defineProperty(media, "currentTime", {
      configurable: true,
      get() {
        return clock(this as HTMLMediaElement).time;
      },
      set(value: number) {
        clock(this as HTMLMediaElement).time = value;
      },
    });
    Object.defineProperty(media, "paused", {
      configurable: true,
      get() {
        return clock(this as HTMLMediaElement).paused;
      },
    });
    media.play = function (this: HTMLMediaElement) {
      clock(this).paused = false;
      this.dispatchEvent(new Event("play"));
      this.dispatchEvent(new Event("playing"));
      return Promise.resolve();
    };
    media.pause = function (this: HTMLMediaElement) {
      if (clock(this).paused) return;
      clock(this).paused = true;
      this.dispatchEvent(new Event("pause"));
    };
    // The address plays nothing here: its failed load must not close the controls.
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

const viewer = (page: Page) => page.locator("section.video-viewer");
const controls = (page: Page) =>
  viewer(page).getByRole("group", {
    name: en("interface.VideoViewer.controls"),
  });
// The bar (play or pause, mute, full screen) and the slim row under it (skip, jump, volume).
const slim = (page: Page) =>
  viewer(page).getByRole("group", {
    name: en("interface.VideoViewer.moreControls"),
  });
const button = (page: Page, name: string) =>
  viewer(page).getByRole("button", { name, exact: true });
const clockOf = (page: Page) =>
  page.evaluate(() => document.querySelector("video")!.currentTime);
const iconOf = (page: Page, name: string) =>
  button(page, name).locator("svg.icon path").first().getAttribute("d");

async function openViewer(page: Page) {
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
  await expect(controls(page)).toBeVisible();
  // The fake has no file, so the media element never says its length is known: say so, as a real
  // one does when its metadata has loaded (the scrubber is off until then).
  await page.evaluate(() =>
    document.querySelector("video")!.dispatchEvent(new Event("loadedmetadata")),
  );
}

test("the buttons are icons only, in a bar and a slim row, with a scrubber, and no button for the 5 s skip", async ({
  page,
}) => {
  await openViewer(page);
  // The bar: play or pause, mute and (where this browser can) full screen, with the scrubber.
  const barLabels = [
    en("interface.VideoViewer.playPause"),
    en("interface.VideoViewer.mute"),
  ];
  const slimLabels = [
    en("interface.VideoViewer.backBig", { seconds: 10 }),
    en("interface.VideoViewer.forwardBig", { seconds: 10 }),
    en("interface.VideoViewer.start"),
    en("interface.VideoViewer.end"),
    en("interface.VideoViewer.volumeDown"),
    en("interface.VideoViewer.volumeUp"),
  ];
  await expect(slim(page).getByRole("button")).toHaveCount(slimLabels.length);
  for (const label of [...barLabels, ...slimLabels]) {
    const one = button(page, label);
    await expect(one).toBeVisible();
    // One drawing, hidden from screen readers, and nothing else drawn: the label is the name and
    // the tooltip.
    await expect(one.locator("svg.icon")).toHaveCount(1);
    await expect(one.locator("svg.icon")).toHaveAttribute(
      "aria-hidden",
      "true",
    );
    await expect(one).toHaveText("");
    await expect(one).toHaveAttribute("title", label);
  }
  // The scrubber says where the video is (30 of 100 s) and the two times are drawn.
  const scrub = viewer(page).getByRole("slider", {
    name: en("interface.VideoViewer.position"),
  });
  await expect(scrub).toBeVisible();
  await expect(scrub).toHaveAttribute("aria-valuetext", /0:30.*1:40/);
  await expect(controls(page).locator(".video-time")).toHaveText([
    "0:30",
    "1:40",
  ]);
  // No 5 s button, and the line that says the arrows skip 5 s.
  await expect(
    viewer(page).getByRole("button", { name: /\b5 s\b/ }),
  ).toHaveCount(0);
  // The line is for a keyboard: a screen that is only touch (a phone or tablet) hides it, because
  // the 5 s step is a key and a touch user has the 10 s buttons and the scrubber.
  const touchOnly = await page.evaluate(
    () => matchMedia("(pointer: coarse) and (hover: none)").matches,
  );
  const hint = viewer(page).getByText(
    en("interface.VideoViewer.arrowKeys", { seconds: 5 }),
  );
  if (touchOnly) await expect(hint).toBeHidden();
  else await expect(hint).toBeVisible();
  await expectNoAxeViolations(page, "the video viewer's buttons");
});

test("play and pause, the 10 s buttons, the keys and mute do what they say, with the icons following the state", async ({
  page,
}) => {
  await openViewer(page);
  const playPause = en("interface.VideoViewer.playPause");
  // Not playing: the button draws Play; pressed, the video plays and it draws Pause.
  expect(await iconOf(page, playPause)).toBe(PLAY);
  await button(page, playPause).click();
  await expect.poll(() => iconOf(page, playPause)).toBe(PAUSE);
  await button(page, playPause).click();
  await expect.poll(() => iconOf(page, playPause)).toBe(PLAY);

  // The 10 s buttons move the clock by ten seconds, and J and L do the same.
  expect(await clockOf(page)).toBe(30);
  await button(
    page,
    en("interface.VideoViewer.forwardBig", { seconds: 10 }),
  ).click();
  expect(await clockOf(page)).toBe(40);
  await button(
    page,
    en("interface.VideoViewer.backBig", { seconds: 10 }),
  ).click();
  expect(await clockOf(page)).toBe(30);
  await page.locator("video").focus();
  await page.keyboard.press("l");
  expect(await clockOf(page)).toBe(40);
  await page.keyboard.press("j");
  expect(await clockOf(page)).toBe(30);
  // The arrows still skip 5 s, though they have no button.
  await page.keyboard.press("ArrowRight");
  expect(await clockOf(page)).toBe(35);
  await page.keyboard.press("ArrowLeft");
  expect(await clockOf(page)).toBe(30);
  // Start and end.
  await button(page, en("interface.VideoViewer.end")).click();
  expect(await clockOf(page)).toBe(100);
  await button(page, en("interface.VideoViewer.start")).click();
  expect(await clockOf(page)).toBe(0);

  // Mute: the button says what it will do next, and its icon changes with it.
  // (Both speaker drawings begin with the same body path: compare the whole drawing.)
  const drawing = (label: string) =>
    button(page, label).locator("svg.icon").innerHTML();
  const muteIcon = await drawing(en("interface.VideoViewer.mute"));
  await button(page, en("interface.VideoViewer.mute")).click();
  const unmute = button(page, en("interface.VideoViewer.unmute"));
  await expect(unmute).toBeVisible();
  expect(await drawing(en("interface.VideoViewer.unmute"))).not.toBe(muteIcon);
  await unmute.click();
  await expect(button(page, en("interface.VideoViewer.mute"))).toBeVisible();
  await expectNoAxeViolations(page, "the video viewer after using its buttons");

  // Closing lets the video go.
  await viewer(page)
    .getByRole("button", { name: en("photo.close"), exact: true })
    .click();
  await expect(viewer(page)).toHaveCount(0);
  expect(await fakeCalls(page, "vault_video_close")).toHaveLength(1);
  await expectOnlyFakedCommands(page);
});

test("the bar and the slim row are one row each and stay inside the screen, on this device's width", async ({
  page,
}) => {
  await openViewer(page);
  const width = await page.evaluate(() => window.innerWidth);
  const layout = await page.evaluate(() => {
    const boxOf = (element: Element) => {
      const box = element.getBoundingClientRect();
      return {
        left: box.left,
        right: box.right,
        top: box.top,
        bottom: box.bottom,
        width: box.width,
      };
    };
    const rows = [".video-bar", ".video-slim"].map((selector) => {
      const row = document.querySelector<HTMLElement>(selector)!;
      return {
        selector,
        overflow: row.scrollWidth - row.clientWidth,
        kids: Array.from(row.children).map(boxOf),
      };
    });
    return {
      pageOverflow:
        document.documentElement.scrollWidth -
        document.documentElement.clientWidth,
      rows,
      buttons: Array.from(document.querySelectorAll(".video-icon")).map(boxOf),
      scrub: boxOf(document.querySelector(".video-scrub")!),
    };
  });
  // Nothing sideways on the page or in a row.
  expect(layout.pageOverflow).toBeLessThanOrEqual(1);
  for (const row of layout.rows) {
    expect(row.overflow, row.selector).toBeLessThanOrEqual(1);
    // One row: the middles of the children are on one line (no wrapping into blocks).
    const middles = row.kids.map((kid) => (kid.top + kid.bottom) / 2);
    expect(
      Math.max(...middles) - Math.min(...middles),
      row.selector,
    ).toBeLessThanOrEqual(2);
    for (const kid of row.kids) {
      expect(kid.left, row.selector).toBeGreaterThanOrEqual(-1);
      expect(kid.right, row.selector).toBeLessThanOrEqual(width + 1);
    }
  }
  // Every button is 44 px tall, and 44 px wide on any device wider than 360 px (the slim row narrows
  // to 40 px only on the narrowest phones), and the scrubber keeps room to be used.
  for (const box of layout.buttons) {
    expect(box.bottom - box.top).toBeGreaterThanOrEqual(43.5);
    expect(box.width).toBeGreaterThanOrEqual(width <= 360 ? 39.5 : 43.5);
  }
  expect(layout.scrub.width).toBeGreaterThanOrEqual(60);
});

test("the scrubber moves the video, and the picture plays or pauses with a press", async ({
  page,
}) => {
  await openViewer(page);
  const scrub = viewer(page).getByRole("slider", {
    name: en("interface.VideoViewer.position"),
  });
  await scrub.focus();
  // A slider's own arrow keys move it by one second (the player's key handler leaves it alone).
  await page.keyboard.press("ArrowRight");
  expect(await clockOf(page)).toBe(31);
  await page.keyboard.press("End");
  expect(await clockOf(page)).toBe(100);
  await expect(scrub).toHaveAttribute("aria-valuetext", /1:40.*1:40/);
  // A press on the picture plays, and another pauses.
  const playPause = en("interface.VideoViewer.playPause");
  await viewer(page).locator("video").click();
  await expect.poll(() => iconOf(page, playPause)).toBe(PAUSE);
  await viewer(page).locator("video").click();
  await expect.poll(() => iconOf(page, playPause)).toBe(PLAY);
});
