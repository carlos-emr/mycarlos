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
    // The key in brackets is drawn beside it (hidden on a phone), and is not read out twice.
    await expect(one.locator(".video-key")).toHaveAttribute(
      "aria-hidden",
      "true",
    );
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

test("the volume slider and volume buttons update the same video level", async ({
  page,
}) => {
  await openViewer(page);
  for (const width of [1024, 390]) {
    await page.setViewportSize({ width, height: 768 });
    const volume = viewer(page).getByRole("slider", {
      name: en("interface.VideoViewer.volume"),
    });
    await expect(volume).toBeInViewport();
    await volume.fill("0.45");
    await expect(page.locator("video")).toHaveJSProperty("volume", 0.45);
    await button(page, en("interface.VideoViewer.volumeUp")).click();
    await expect(volume).toHaveAttribute("aria-valuetext", "55%");
    await button(page, en("interface.VideoViewer.volumeDown")).click();
    await expect(volume).toHaveAttribute("aria-valuetext", "45%");
    await volume.press("ArrowLeft");
    await expect(volume).toHaveAttribute("aria-valuetext", "44%");
    expect(await clockOf(page)).toBe(30);
  }
});

test("playback, transport and volume each stay on one row within the screen", async ({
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
    const rows = [".video-bar", ".video-transport", ".video-audio"].map(
      (selector) => {
        const row = document.querySelector<HTMLElement>(selector)!;
        return {
          selector,
          overflow: row.scrollWidth - row.clientWidth,
          kids: Array.from(row.children)
            .filter((child) => child.getClientRects().length > 0)
            .map(boxOf),
        };
      },
    );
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
  // Playback, transport and volume controls all keep their touch targets.
  for (const box of layout.buttons) {
    expect(box.bottom - box.top).toBeGreaterThanOrEqual(43.5);
    expect(box.width).toBeGreaterThanOrEqual(43.5);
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

test("the playhead reaches the end of a fractional clip and moves back on seek and replay", async ({
  page,
}) => {
  await openViewer(page);
  const video = viewer(page).locator("video");
  const scrub = viewer(page).getByRole("slider", {
    name: en("interface.VideoViewer.position"),
  });
  await video.evaluate((element: HTMLVideoElement) => {
    Object.defineProperty(element, "duration", { value: 2.375 });
    element.currentTime = 2.3125;
    element.dispatchEvent(new Event("loadedmetadata"));
  });
  await expect(scrub).toHaveValue("2.3125");
  await video.dispatchEvent("ended");
  await expect(scrub).toHaveValue("2.375");

  await scrub.press("ArrowLeft");
  await expect(scrub).toHaveValue("1.375");
  expect(await clockOf(page)).toBe(1.375);

  await video.dispatchEvent("ended");
  await video.evaluate((element: HTMLVideoElement) => {
    element.currentTime = 0;
    element.dispatchEvent(new Event("play"));
  });
  await expect(scrub).toHaveValue("0");
});

test("on a laptop-sized window the picture, both control rows, the hint and Close all fit, with no scrolling", async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "a computer's window");
  await page.setViewportSize({ width: 1280, height: 720 });
  await openViewer(page);
  const fit = await page.evaluate(() => {
    const dialog = document.querySelector<HTMLElement>(".video-viewer")!;
    const parts = [
      ".video-player",
      ".video-bar",
      ".video-slim",
      ".video-key-hint",
      ".dialog-actions .button",
    ].map((selector) => {
      const element = document.querySelector<HTMLElement>(selector);
      const box = element?.getBoundingClientRect();
      return {
        selector,
        shown: Boolean(element && box && box.height > 0),
        top: box?.top ?? 0,
        bottom: box?.bottom ?? 0,
      };
    });
    const picture = document
      .querySelector<HTMLElement>(".video-player")!
      .getBoundingClientRect();
    return {
      dialogWidth: dialog.getBoundingClientRect().width,
      scrolls: dialog.scrollHeight > dialog.clientHeight + 1,
      shape: picture.width / picture.height,
      parts,
    };
  });
  // A wider pop-up than before (960 px), the picture 16:9, no scrolling, all of it in the window.
  expect(fit.dialogWidth).toBeGreaterThan(960);
  expect(fit.dialogWidth).toBeLessThanOrEqual(1201);
  expect(fit.shape).toBeCloseTo(16 / 9, 1);
  expect(fit.scrolls).toBe(false);
  for (const part of fit.parts) {
    if (!part.shown) continue;
    expect(part.top, part.selector).toBeGreaterThanOrEqual(0);
    expect(part.bottom, part.selector).toBeLessThanOrEqual(720);
  }
});

const KEY_HINTS = [
  "(K)",
  "(J)",
  "(L)",
  "(Home)",
  "(End)",
  "(↓)",
  "(↑)",
  "(M)",
  "(F)",
];

test("a press on the title gives the dialog the focus without a ring, and a focus made from the keyboard keeps one", async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "a computer with a mouse");
  await openViewer(page);
  const dialog = viewer(page);
  await dialog.locator("h2").click();
  await expect(dialog).toBeFocused();
  // A mouse press: no ring (it is not a control, and the keys work from it).
  await expect(dialog).toHaveCSS("outline-style", "none");
  // Moved away and back by the keyboard (the viewer's own Escape handling aside): a script focus
  // after a key press is a keyboard focus, and the browser's ring shows.
  await page.keyboard.press("Tab");
  await dialog.evaluate((element) => (element as HTMLElement).focus());
  await expect(dialog).toBeFocused();
  await expect(dialog).not.toHaveCSS("outline-style", "none");
});

test("a computer with a mouse shows all nine keys in brackets, and the line about the arrows", async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "a computer with a mouse");
  await openViewer(page);
  const hints = viewer(page).locator(".video-key");
  await expect(hints).toHaveCount(9);
  for (const text of KEY_HINTS)
    await expect(hints.filter({ hasText: text })).toBeVisible();
  await expect(
    viewer(page).getByText(
      en("interface.VideoViewer.arrowKeys", { seconds: 5 }),
    ),
  ).toBeVisible();
  // The accessible names are as before: the key is in the name, and the drawn hint is not read twice.
  await expect(
    button(page, en("interface.VideoViewer.playPause")),
  ).toHaveAccessibleName(en("interface.VideoViewer.playPause"));
  for (const hint of await hints.all())
    await expect(hint).toHaveAttribute("aria-hidden", "true");
});

for (const width of [320, 412, 800]) {
  test(`a touch phone shows no key hints and no line about the arrows, at ${width} px`, async ({
    page,
  }, testInfo) => {
    test.skip(testInfo.project.name !== "phone", "a touch phone");
    // The emulation is a touch device with no hover (it is what the page's media query asks).
    expect(
      await page.evaluate(
        () => matchMedia("(hover: none) and (pointer: coarse)").matches,
      ),
    ).toBe(true);
    await page.setViewportSize({ width, height: 800 });
    await openViewer(page);
    await expect(viewer(page).locator(".video-key").first()).toBeHidden();
    for (const hint of await viewer(page).locator(".video-key").all())
      await expect(hint).toBeHidden();
    await expect(
      viewer(page).getByText(
        en("interface.VideoViewer.arrowKeys", { seconds: 5 }),
      ),
    ).toBeHidden();
    // The buttons keep their names (and so their keys) for a screen reader.
    await expect(
      button(page, en("interface.VideoViewer.mute")),
    ).toHaveAccessibleName(en("interface.VideoViewer.mute"));
    // On touch screens each bank of buttons stays together even when
    // transport and volume occupy different lines.
    for (const selector of [".video-transport", ".video-audio"]) {
      const boxes = await viewer(page)
        .locator(selector + " button")
        .evaluateAll((buttons) =>
          buttons.map((button) => button.getBoundingClientRect().toJSON()),
        );
      expect(new Set(boxes.map((box) => Math.round(box.top))).size).toBe(1);
      for (const box of boxes) {
        expect(box.width).toBeGreaterThanOrEqual(43.5);
        expect(box.height).toBeGreaterThanOrEqual(43.5);
      }
    }
  });
}

test("volume and speaker choices remain usable with touch, long device names and enlarged text", async ({
  page,
}, info) => {
  const name = "FAKE Studio headphones — Conference room USB audio interface";
  const phone = info.project.name === "phone";
  await page.emulateMedia({ colorScheme: phone ? "dark" : "light" });
  await page.addInitScript((name) => {
    let sink = "";
    Object.defineProperties(HTMLMediaElement.prototype, {
      sinkId: { configurable: true, get: () => sink },
      setSinkId: {
        configurable: true,
        value: async (id: string) => {
          if (id === "disconnected")
            throw new DOMException("Disconnected", "NotFoundError");
          sink = id;
        },
      },
    });
    Object.defineProperty(navigator.mediaDevices, "selectAudioOutput", {
      configurable: true,
      value: undefined,
    });
    Object.defineProperty(navigator.mediaDevices, "enumerateDevices", {
      configurable: true,
      value: async () => [
        { kind: "audiooutput", deviceId: "studio", label: name },
        {
          kind: "audiooutput",
          deviceId: "disconnected",
          label: "FAKE Disconnected",
        },
        { kind: "audioinput", deviceId: "input", label: "FAKE Microphone" },
      ],
    });
  }, name);
  await openViewer(page);
  const dialog = viewer(page);
  const trigger = dialog.getByRole("button", { name: /^Speaker / });
  const volume = dialog.getByRole("slider", { name: "Volume", exact: true });
  await expect(trigger).toContainText("System default");
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
  const box = await volume.boundingBox();
  expect(box!.width).toBeGreaterThan(110);
  expect(box!.height).toBeGreaterThanOrEqual(44);
  if (phone)
    await volume.tap({ position: { x: Math.round(box!.width / 2), y: 22 } });
  else
    await volume.click({ position: { x: Math.round(box!.width / 2), y: 22 } });
  const level = Number(await volume.inputValue());
  expect(level).toBeGreaterThan(0.4);
  expect(level).toBeLessThan(0.6);
  await expect(dialog.locator("video")).toHaveJSProperty("volume", level);
  const shot = (state: string) =>
    page.screenshot({
      path: info.outputPath("audio-" + state + ".png"),
      animations: "disabled",
    });
  await shot("closed");

  await trigger.click();
  await expect(
    dialog.getByRole("radio", { name: "System default" }),
  ).toBeChecked();
  await expect(
    dialog.getByRole("radio", { name: "FAKE Microphone" }),
  ).toHaveCount(0);
  const choice = dialog.getByRole("radio", { name, exact: true });
  await choice.check();
  await expect(dialog.locator("video")).toHaveJSProperty("sinkId", "studio");
  await expect(trigger).toContainText(name);
  await shot("open");
  await expectNoAxeViolations(page, "video speaker choices");

  await page.locator("html").evaluate((html) => {
    html.style.fontSize = "200%";
  });
  await choice.scrollIntoViewIfNeeded();
  await expect(choice).toBeInViewport();
  expect(
    await dialog.evaluate(
      (element) => element.scrollWidth - element.clientWidth,
    ),
  ).toBeLessThanOrEqual(1);
  await shot("long-name-zoom");
  await dialog.getByRole("radio", { name: "FAKE Disconnected" }).click();
  await expect(dialog.getByRole("status")).toContainText(
    en("interface.VideoViewer.speakerUnavailable"),
  );
  await expect(choice).toBeChecked();
  await expect(dialog.locator("video")).toHaveJSProperty("sinkId", "studio");
  await page.keyboard.press("Escape");
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
  await expect(trigger).toBeFocused();
  await expectOnlyFakedCommands(page);
});

test("volume remains usable when the webview cannot route audio", async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(HTMLMediaElement.prototype, "setSinkId", {
      configurable: true,
      value: undefined,
    });
  });
  await openViewer(page);
  await expect(
    viewer(page).getByRole("button", { name: /^Speaker / }),
  ).toHaveCount(0);
  const volume = viewer(page).getByRole("slider", { name: "Volume" });
  await volume.fill("0.3");
  await expect(viewer(page).locator("video")).toHaveJSProperty("volume", 0.3);
});
