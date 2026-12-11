import { expect, test, type Locator } from "@playwright/test";
import { chooseAdd } from "./support/menus";
import { fakeVaultWith } from "./support/vaultFake";

test.use({
  channel: "chromium",
  launchOptions: {
    args: [
      "--use-fake-device-for-media-stream",
      "--use-fake-ui-for-media-stream",
    ],
  },
});

const sizes = [
  { name: "desktop", width: 1440, height: 900 },
  { name: "short desktop", width: 1024, height: 500 },
  { name: "phone portrait", width: 390, height: 844 },
  { name: "phone landscape", width: 844, height: 390 },
];

async function fullyInViewport(
  element: Locator,
  width: number,
  height: number,
) {
  await expect(element).toBeVisible();
  const box = await element.boundingBox();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(0);
  expect(box!.y).toBeGreaterThanOrEqual(0);
  expect(box!.x + box!.width).toBeLessThanOrEqual(width + 1);
  expect(box!.y + box!.height).toBeLessThanOrEqual(height + 1);
}

for (const size of sizes) {
  for (const kind of ["photo", "video"] as const) {
    test(`${kind} capture fits ${size.name}`, async ({
      page,
      context,
    }, testInfo) => {
      const phone = size.name.startsWith("phone");
      test.skip(
        phone !== (testInfo.project.name === "phone"),
        "match the viewport to its input device",
      );
      await page.setViewportSize({ width: size.width, height: size.height });
      await context.grantPermissions(["camera", "microphone"]);
      await page.addInitScript(() => {
        const supported = MediaRecorder.isTypeSupported.bind(MediaRecorder);
        MediaRecorder.isTypeSupported = (type: string) =>
          type.startsWith("video/mp4") ? true : supported(type);
      });
      await fakeVaultWith(page, {
        start: "unlocked",
        platform: phone ? "android" : "windows",
      });
      await page.goto("/");
      await chooseAdd(page, kind === "photo" ? "Take photo" : "Record video");
      const dialog = page.getByRole("dialog", {
        name: kind === "photo" ? "Take a photo" : "Record a video",
      });
      await dialog
        .getByRole("button", {
          name:
            kind === "photo"
              ? "Use the camera"
              : "Use the camera and microphone",
        })
        .click();
      const preview = dialog.getByLabel("Camera view");
      const action = dialog.getByRole("button", {
        name: kind === "photo" ? "Take photo" : "Start recording",
      });
      await expect(action).toBeEnabled();
      await fullyInViewport(preview, size.width, size.height);
      await fullyInViewport(action, size.width, size.height);
      const dialogBox = await dialog.boundingBox();
      expect(dialogBox!.width).toBeGreaterThan(size.width * 0.8);
      expect(
        await preview.evaluate(
          (element) => getComputedStyle(element).objectFit,
        ),
      ).toBe("contain");
      await expect
        .poll(() =>
          preview.evaluate(
            (element) => (element as HTMLVideoElement).videoWidth,
          ),
        )
        .toBeGreaterThan(0);
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth,
        ),
      ).toBe(true);
      await page.screenshot({
        path: testInfo.outputPath(
          `720-${kind}-${size.name.replaceAll(" ", "-")}.png`,
        ),
        animations: "disabled",
        caret: "hide",
      });
    });
  }
}
