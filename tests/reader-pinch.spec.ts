import { expect, test, type Page, type TestInfo } from "@playwright/test";
import { translate } from "./support/fluent";

// Issue #48: on a phone the reader zooms by pinching the page (two fingers) and moves a zoomed
// page with one finger; the size buttons are out of the way on a touch screen but stay for the
// keyboard and a screen reader. The page keeps the point between the fingers under the fingers.
// Phone project only: the touches are real touch input sent through the browser's input pipeline.

/** A vault with one FAKE five-page document; every page is a picture drawn here. */
async function fakeVault(page: Page) {
  await page.addInitScript(() => {
    const record = {
      id: "r5",
      profileId: "p1",
      folderIds: [],
      displayName: "FAKE Clinic letter.pdf",
      sourceLabel: "Manual import — unverified",
      mediaType: "application/pdf",
      plaintextSize: 96256,
      importedAtMs: 1760000000000,
      available: true,
    };
    const snapshot = {
      profiles: [
        { id: "p1", displayName: "FAKE Avery Example", createdAtMs: 1 },
      ],
      folders: [],
      records: [record],
      recovery: null,
      recoveryKeySetAtMs: 1,
    };
    const draw = (number: number, asked: number) => {
      const width = Math.max(1, Math.min(asked, 1600));
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = Math.round((width * 11) / 8.5);
      const pen = canvas.getContext("2d")!;
      pen.fillStyle = "#ffffff";
      pen.fillRect(0, 0, canvas.width, canvas.height);
      pen.fillStyle = "#1f2933";
      pen.font = `700 ${Math.round(width / 18)}px sans-serif`;
      pen.fillText(`FAKE page ${number}`, width * 0.1, width * 0.16);
      pen.fillStyle = "#9aa5b1";
      for (let line = 0; line < 14; line++)
        pen.fillRect(
          width * 0.1,
          width * (0.26 + line * 0.06),
          width * (line % 3 === 2 ? 0.5 : 0.8),
          Math.max(1, width / 120),
        );
      return { image: canvas.toDataURL("image/png"), height: canvas.height };
    };
    Reflect.set(window, "__TAURI_INTERNALS__", {
      invoke: async (command: string, args?: Record<string, unknown>) => {
        if (command === "vault_status") return "unlocked";
        if (command === "vault_snapshot") return structuredClone(snapshot);
        if (command === "runtime_info") return { platform: "windows" };
        if (command === "vault_view_page") {
          const request = (args?.request ?? {}) as {
            page: number;
            width: number;
          };
          const drawn = draw(request.page + 1, request.width);
          return {
            pageCount: 5,
            width: request.width,
            height: drawn.height,
            image: drawn.image,
            text: `FAKE text on page ${request.page + 1}`,
          };
        }
        return undefined;
      },
    });
  });
}

async function openReader(page: Page) {
  await page.goto("/");
  await page
    .getByRole("button", { name: "FAKE Clinic letter.pdf", exact: true })
    .click();
  await page
    .getByRole("dialog", { name: "FAKE Clinic letter.pdf" })
    .getByRole("button", {
      name: translate("en", "interface.RecordDetails.read"),
      exact: true,
    })
    .click();
  await expect(page.locator(".native-reader-page img")).toBeVisible();
  // The first picture is drawn at the fitted width before a pinch is tried.
  await expect
    .poll(() =>
      page
        .locator(".native-reader-page img")
        .evaluate((i) => (i as HTMLImageElement).complete),
    )
    .toBe(true);
}

const picture = (page: Page) =>
  page.locator(".native-reader-page img").evaluate((image) => ({
    width: image.getBoundingClientRect().width,
  }));

/** The zoom the reader says, in percent (read out by a screen reader too). */
const zoomPercent = async (page: Page) =>
  Number(
    (
      (await page.locator(".native-reader-zoom [aria-live]").textContent()) ??
      ""
    ).replace(/\D+/g, ""),
  );

const scrolled = (page: Page) =>
  page.locator(".native-reader-page").evaluate((box) => ({
    left: box.scrollLeft,
    top: box.scrollTop,
    width: box.scrollWidth,
    height: box.scrollHeight,
    clientWidth: box.clientWidth,
  }));

/** Two fingers on the page: the browser's own touch pipeline, through the DevTools protocol. */
async function pinch(
  page: Page,
  at: { x: number; y: number },
  scaleFactor: number,
) {
  // Two fingers, side by side on a line through `at`, sent as real touch events in small steps:
  // the spread between them ends `scaleFactor` times what it began as. (The protocol's own
  // pinch gesture is not used: its end spread is not the factor asked for.)
  const width = page.viewportSize()!.width;
  const room = 2 * Math.min(at.x, width - at.x) - 8;
  const begin = scaleFactor >= 1 ? 40 : Math.min(300, room);
  const end = begin * scaleFactor;
  await touchSteps(page, 14, (step) => {
    const apart = begin + ((end - begin) * step) / 14;
    return [
      { x: at.x - apart / 2, y: at.y },
      { x: at.x + apart / 2, y: at.y },
    ];
  });
}

/** Touch events from the protocol: down at step 0, moves, then up. Real input, as a finger. */
async function touchSteps(
  page: Page,
  steps: number,
  where: (step: number) => { x: number; y: number }[],
) {
  const session = await page.context().newCDPSession(page);
  const send = (type: string, touchPoints: { x: number; y: number }[]) =>
    session.send("Input.dispatchTouchEvent", { type, touchPoints });
  await send("touchStart", where(0));
  for (let step = 1; step <= steps; step++)
    await send("touchMove", where(step));
  await send("touchEnd", []);
  await session.detach();
}

async function drag(
  page: Page,
  from: { x: number; y: number },
  by: { dx: number; dy: number },
) {
  await touchSteps(page, 10, (step) => [
    { x: from.x + (by.dx * step) / 10, y: from.y + (by.dy * step) / 10 },
  ]);
}

async function shot(page: Page, info: TestInfo, name: string) {
  const path = info.outputPath(`${name}.png`);
  await page.screenshot({ path });
  await info.attach(name, { path, contentType: "image/png" });
}

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name !== "phone", "a touch journey");
  await fakeVault(page);
});

test("pinching the page zooms it and keeps the point between the fingers there", async ({
  page,
}, info) => {
  await openReader(page);
  expect(
    await page.evaluate(() => matchMedia("(pointer: coarse)").matches),
  ).toBe(true);
  await shot(page, info, "1-fitted");
  const before = await picture(page);
  const area = (await page.locator(".native-reader-page").boundingBox())!;
  // Fingers on the lower right part of the page, off the centre.
  const at = { x: area.x + area.width * 0.7, y: area.y + area.height * 0.7 };

  await pinch(page, at, 2);
  await expect
    .poll(async () => (await picture(page)).width)
    .toBeGreaterThan(before.width * 1.5);
  // The picture is as wide as the zoom the reader says: the fingers and the readout agree.
  const percent = await zoomPercent(page);
  // Fingers that spread to twice what they began as: a zoom of twice.
  expect(percent).toBeGreaterThanOrEqual(195);
  expect(percent).toBeLessThanOrEqual(205);
  const after = await picture(page);
  expect(after.width / before.width).toBeCloseTo(percent / 100, 1);
  await shot(page, info, "2-pinched-in");
  // The browser's own page zoom did not take part.
  expect(await page.evaluate(() => visualViewport?.scale ?? 1)).toBe(1);
  // The page is wider than its area now, and it was moved so that the part under the fingers
  // stayed under them: not left at the top left.
  const moved = await scrolled(page);
  expect(moved.width).toBeGreaterThan(moved.clientWidth);
  expect(moved.left).toBeGreaterThan(area.width * 0.2);
});

test("one finger moves a zoomed page and does not zoom it", async ({
  page,
}, info) => {
  await openReader(page);
  const area = (await page.locator(".native-reader-page").boundingBox())!;
  const fitted = await picture(page);
  // Fingers near the top left of the page: the zoomed page then has room to move on both axes.
  const corner = { x: area.x + 40, y: area.y + 40 };
  await pinch(page, corner, 2);
  await expect
    .poll(async () => (await picture(page)).width)
    .toBeGreaterThan(fitted.width * 1.5);
  // The page is sharpened at the new size after a pinch; let that finish before moving it.
  await expect(page.locator(".native-reader-page")).toHaveAttribute(
    "aria-busy",
    "false",
  );
  await page.waitForTimeout(500);
  const zoomed = await picture(page);
  const start = await scrolled(page);

  // The middle of the part of the page that is on the screen.
  const viewport = page.viewportSize()!;
  const middle = {
    x: area.x + area.width / 2,
    y: area.y + Math.min(area.height, viewport.height - area.y) / 2,
  };
  // A diagonal drag (the browser locks a mostly vertical one to the vertical axis).
  await drag(page, middle, { dx: -100, dy: -100 });
  await expect
    .poll(async () => (await scrolled(page)).left)
    .toBeGreaterThan(start.left + 40);
  expect((await scrolled(page)).top).toBeGreaterThan(start.top + 40);
  // One finger moved the page; it did not change the zoom.
  expect((await picture(page)).width).toBeCloseTo(zoomed.width, 0);
  await shot(page, info, "3-panned");
});

test("a pinch never takes the zoom outside the reader's range", async ({
  page,
}) => {
  await openReader(page);
  const area = (await page.locator(".native-reader-page").boundingBox())!;
  const centre = { x: area.x + area.width / 2, y: area.y + area.height / 2 };
  await pinch(page, centre, 8);
  await expect.poll(() => zoomPercent(page)).toBe(400);
  // Fingers that close up a long way in one go may not reach the floor in one gesture.
  for (let again = 0; again < 4 && (await zoomPercent(page)) > 50; again++)
    await pinch(page, centre, 0.3);
  expect(await zoomPercent(page)).toBe(50);
});

test("the size buttons are out of the way on a touch screen and come back with the keyboard", async ({
  page,
}, info) => {
  await openReader(page);
  const zoomIn = page.getByRole("button", {
    name: translate("en", "interface.DocumentReader.larger"),
    exact: true,
  });
  // In the page for a screen reader and the keyboard, but not taking room on the screen.
  await expect(zoomIn).toHaveCount(1);
  const group = page.locator(".native-reader-zoom");
  const hidden = (await group.boundingBox())!;
  expect(hidden.width).toBeLessThanOrEqual(2);
  expect(hidden.height).toBeLessThanOrEqual(2);
  // The keyboard reaches them and they show while one has the focus.
  await zoomIn.focus();
  await expect
    .poll(async () => (await group.boundingBox())!.width)
    .toBeGreaterThan(100);
  expect((await zoomIn.boundingBox())!.height).toBeGreaterThanOrEqual(40);
  await shot(page, info, "4-buttons-with-focus");
  const fitted = await picture(page);
  await zoomIn.press("Enter");
  await expect
    .poll(async () => (await picture(page)).width)
    .toBeGreaterThan(fitted.width * 1.2);
});
