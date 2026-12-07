import { LOCALES, setLocaleOverride, translate } from "../i18n";
import { humanValue } from "../test/humanText";
import { describe, expect, it, vi } from "vitest";
import {
  CAMERA_PLATFORMS,
  MAX_CAMERA_JPEG_BYTES,
  MAX_PHOTO_SIDE_PX,
  PHOTO_QUALITY,
  cameraExplained,
  cameraFailure,
  cameraFailureMessage,
  isPhone,
  rememberCameraExplained,
  namedAsPdf,
  photoName,
  encodePhoto,
  photoExtension,
  photoSize,
} from "./photo";

describe("a picture's suffix, kept through a rename", () => {
  it("is the JPEG or PNG suffix, in the case it was stored in", () => {
    expect(photoExtension("Photo, 17 Oct 2026.jpg")).toBe(".jpg");
    expect(photoExtension("FAKE scan.JPEG")).toBe(".JPEG");
    expect(photoExtension("FAKE chart.Png")).toBe(".Png");
    // The name before it may hold anything, a line break included.
    expect(photoExtension("FAKE\nwound.jpeg")).toBe(".jpeg");
  });

  it("is nothing without a name before it, or for any other ending", () => {
    for (const name of [
      ".jpg",
      "",
      "FAKE scan.gif",
      "FAKE scan.pdf",
      "FAKE scan.jpg.pdf",
      "FAKE scan.jpgx",
      "FAKE scan.jpg ",
      "FAKE scanjpg",
    ]) {
      expect(photoExtension(name)).toBe("");
    }
  });
});

describe("photo names", () => {
  it.each([
    new Date(2026, 9, 17, 15, 5),
    new Date(2026, 0, 1, 0, 0),
    new Date(2026, 11, 31, 12, 30),
    new Date(2027, 4, 9, 9, 7),
    new Date(2027, 4, 9, 23, 59),
  ])("names a photo using computer date/time at %s", (taken) => {
    const date = new Intl.DateTimeFormat(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
    }).format(taken);
    const time = new Intl.DateTimeFormat(undefined, {
      hour: "numeric",
      minute: "2-digit",
    })
      .format(taken)
      .replace(/:/g, ".");
    expect(photoName(taken)).toBe(`Photo, ${date}, ${time}.jpg`);
  });
  it("keeps generated filename bytes free of formatter controls in every UI language", () => {
    const taken = new Date(2026, 9, 17, 15, 5);
    const date = new Intl.DateTimeFormat(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
    }).format(taken);
    const time = new Intl.DateTimeFormat(undefined, {
      hour: "numeric",
      minute: "2-digit",
    })
      .format(taken)
      .replace(/:/g, ".");
    try {
      for (const locale of LOCALES) {
        setLocaleOverride(locale);
        const name = photoName(taken);
        expect(name).not.toMatch(/[\u200e\u200f\u202a-\u202e\u2066-\u2069]/u);
        const prefix = {
          en: "Photo, ",
          fr: "Photo, ",
          es: "Foto, ",
          pl: "Zdjęcie, ",
          "pt-BR": "Foto, ",
          "zh-CN": "相片，",
          "zh-TW": "相片，",
        }[locale];
        const separator = locale.startsWith("zh-") ? "，" : ", ";
        // Only the prefix/punctuation follows the UI language. The generated
        // date/time parts and the complete raw filename remain exact.
        expect(name).toBe(`${prefix}${date}${separator}${time}.jpg`);
        expect(new TextDecoder().decode(new TextEncoder().encode(name))).toBe(
          name,
        );
        expect(name.endsWith(".jpg")).toBe(true);
        expect(
          translate(locale, "interface.photo.name", { date, time }),
        ).toContain("\u2068");
      }
    } finally {
      setLocaleOverride(null);
    }
  });

  it("uses no character the vault refuses in a document name", () => {
    for (let hour = 0; hour < 24; hour++) {
      const name = photoName(new Date(2026, 9, 17, hour, 5));
      expect(name).not.toMatch(/[<>:"|?*/\\]/);
      expect(name).toMatch(/^Photo, .+\.jpg$/);
    }
  });
});

describe("photo size", () => {
  it("keeps a camera frame's size up to the cap", () => {
    expect(photoSize(1920, 1080)).toEqual({ width: 1920, height: 1080 });
    expect(photoSize(MAX_PHOTO_SIDE_PX, 10)).toEqual({
      width: MAX_PHOTO_SIDE_PX,
      height: 10,
    });
  });

  it("scales a larger frame down so its long side is the cap", () => {
    expect(photoSize(8000, 6000)).toEqual({ width: 4096, height: 3072 });
    expect(photoSize(3000, 9000)).toEqual({ width: 1365, height: 4096 });
    expect(photoSize(20000, 1)).toEqual({ width: 4096, height: 1 });
  });
});

describe("a camera photo's weight", () => {
  /** A photo-sized canvas: one colour, or a fixed noise that JPEG cannot
   * squeeze, so that its weight is the same on every run. */
  const canvasOf = (width: number, height: number, noisy: boolean) => {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d")!;
    if (noisy) {
      const image = context.createImageData(width, height);
      let seed = 1;
      for (let index = 0; index < image.data.length; index += 1) {
        seed = (seed * 1103515245 + 12345) & 0x7fffffff;
        image.data[index] = index % 4 === 3 ? 255 : seed >> 16;
      }
      context.putImageData(image, 0, 0);
    } else {
      context.fillStyle = "#3a7";
      context.fillRect(0, 0, width, height);
    }
    return canvas;
  };
  const jpeg = (canvas: HTMLCanvasElement, quality: number) =>
    new Promise<Blob>((resolve) =>
      canvas.toBlob((blob) => resolve(blob!), "image/jpeg", quality),
    );
  const pixelsOf = (canvas: HTMLCanvasElement) =>
    canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height)
      .data;
  /** A copy of `canvas` drawn at `width` by `height`. */
  const scaled = (canvas: HTMLCanvasElement, width: number, height: number) => {
    const copy = document.createElement("canvas");
    copy.width = width;
    copy.height = height;
    copy.getContext("2d")!.drawImage(canvas, 0, 0, width, height);
    return copy;
  };
  const sizeOf = async (blob: Blob) => {
    const bitmap = await createImageBitmap(blob);
    const size = [bitmap.width, bitmap.height];
    bitmap.close();
    return size;
  };

  it("keeps a camera photo under 4 MB", () => {
    expect(MAX_CAMERA_JPEG_BYTES).toBe(4 * 1024 * 1024);
  });

  it("leaves a photo that fits as it was taken", async () => {
    const canvas = canvasOf(640, 480, false);
    const photo = (await encodePhoto(canvas))!;
    expect(photo.size).toBe((await jpeg(canvas, PHOTO_QUALITY)).size);
    expect(await sizeOf(photo)).toEqual([640, 480]);
  });

  it("lowers the quality first, then the size, until a photo fits", async () => {
    const canvas = canvasOf(2048, 1536, true);
    const before = pixelsOf(canvas);
    const best = await jpeg(canvas, PHOTO_QUALITY);
    const lowest = await jpeg(canvas, 0.6);
    expect(lowest.size).toBeLessThan(best.size);
    // Between the two: a lower quality is enough, at the full size.
    const between = Math.floor((best.size + lowest.size) / 2);
    const lower = (await encodePhoto(canvas, between))!;
    expect(lower.size).toBeLessThanOrEqual(between);
    expect(await sizeOf(lower)).toEqual([2048, 1536]);
    // Under even the lowest quality: it is made smaller, in proportion.
    const half = Math.floor(lowest.size / 2);
    const smaller = (await encodePhoto(canvas, half))!;
    expect(smaller.size).toBeLessThanOrEqual(half);
    const [width, height] = await sizeOf(smaller);
    expect(width).toBeLessThan(2048);
    expect(width / height).toBeCloseTo(4 / 3, 2);
    // The photo taken is not changed, pixel for pixel.
    expect([canvas.width, canvas.height]).toEqual([2048, 1536]);
    const after = pixelsOf(canvas);
    expect(after.length).toBe(before.length);
    expect(after.every((value, index) => value === before[index])).toBe(true);
  }, 60_000);

  it("keeps a detailed photo usable under the byte cap and releases every resized copy", async () => {
    const canvas = canvasOf(4096, 3072, true);
    // Broad coloured regions give the noisy fixture recognizable content
    // that should survive reduction; noise alone averages towards grey.
    const source = canvas.getContext("2d")!;
    source.fillStyle = "rgba(220,30,30,0.6)";
    source.fillRect(0, 0, canvas.width / 2, canvas.height);
    source.fillStyle = "rgba(30,60,220,0.6)";
    source.fillRect(canvas.width / 2, 0, canvas.width / 2, canvas.height);
    const original = pixelsOf(canvas).slice();
    // A normal-quality JPEG at the minimum saved long side sets a demanding
    // budget for this 4k capture, without relying on an exact lowest-quality
    // byte boundary. The result may use any resize count or final size.
    const reference = scaled(canvas, 1024, 768);
    const limit = (await jpeg(reference, PHOTO_QUALITY)).size;
    reference.width = 0;
    reference.height = 0;
    const copies: HTMLCanvasElement[] = [];
    const create = document.createElement.bind(document);
    const allocation = vi
      .spyOn(document, "createElement")
      .mockImplementation((tag, options) => {
        const element = create(tag, options);
        if (element instanceof HTMLCanvasElement) copies.push(element);
        return element;
      });
    let photo: Blob | null;
    try {
      photo = await encodePhoto(canvas, limit);
    } finally {
      allocation.mockRestore();
    }
    expect(photo).not.toBeNull();
    expect(photo!.size).toBeLessThanOrEqual(limit);
    expect(copies.length).toBeGreaterThan(0);
    // Temporary stores carry the same private photo as the original and
    // must all release their pixels, including copies superseded en route.
    for (const copy of copies)
      expect([copy.width, copy.height]).toEqual([0, 0]);
    expect([canvas.width, canvas.height]).toEqual([4096, 3072]);
    const retained = pixelsOf(canvas);
    expect(retained.length).toBe(original.length);
    expect(retained.every((value, index) => value === original[index])).toBe(
      true,
    );

    const bitmap = await createImageBitmap(photo!);
    try {
      expect(bitmap.width).toBeGreaterThanOrEqual(1024);
      expect(bitmap.width).toBeLessThan(canvas.width);
      expect(bitmap.width / bitmap.height).toBeCloseTo(4 / 3, 2);
      // Real decoded pixels preserve the two coloured regions and opacity,
      // rather than a blank canvas that could trivially fit the cap.
      const decoded = document.createElement("canvas");
      decoded.width = bitmap.width;
      decoded.height = bitmap.height;
      const context = decoded.getContext("2d")!;
      context.drawImage(bitmap, 0, 0);
      const left = context.getImageData(
        Math.floor(bitmap.width / 4),
        Math.floor(bitmap.height / 2),
        1,
        1,
      ).data;
      const right = context.getImageData(
        Math.floor((bitmap.width * 3) / 4),
        Math.floor(bitmap.height / 2),
        1,
        1,
      ).data;
      expect(left[0] - left[2]).toBeGreaterThan(50);
      expect(right[2] - right[0]).toBeGreaterThan(50);
      expect([left[3], right[3]]).toEqual([255, 255]);
      decoded.width = 0;
      decoded.height = 0;
    } finally {
      bitmap.close();
    }
  }, 60_000);

  it("prepares nothing rather than a blank photo when a smaller copy cannot be drawn", async () => {
    const canvas = canvasOf(2048, 1536, true);
    const draw = HTMLCanvasElement.prototype.getContext;
    // Out of canvas memory for any new canvas, as a phone can be.
    const spy = vi
      .spyOn(HTMLCanvasElement.prototype, "getContext")
      .mockImplementation(function (this: HTMLCanvasElement, ...args) {
        return this === canvas
          ? (draw as (...a: unknown[]) => RenderingContext | null).apply(
              this,
              args,
            )
          : null;
      } as typeof draw);
    try {
      const lowest = await jpeg(canvas, 0.6);
      expect(await encodePhoto(canvas, Math.floor(lowest.size / 2))).toBeNull();
    } finally {
      spy.mockRestore();
    }
  }, 60_000);

  it("gives up rather than shrink a photo below 1024 pixels", async () => {
    const canvas = canvasOf(1200, 900, true);
    // A limit that a photo 768 pixels wide meets, and one 1024 wide does not.
    const limit = (await jpeg(scaled(canvas, 768, 576), 0.6)).size;
    expect((await jpeg(scaled(canvas, 1024, 768), 0.6)).size).toBeGreaterThan(
      limit,
    );
    expect(await encodePhoto(canvas, limit)).toBeNull();
  }, 60_000);

  it("prepares nothing when drawing a smaller copy fails", async () => {
    const canvas = canvasOf(2048, 1536, true);
    const lowest = await jpeg(canvas, 0.6);
    // Out of memory while drawing, for one.
    const spy = vi
      .spyOn(CanvasRenderingContext2D.prototype, "drawImage")
      .mockImplementation(() => {
        throw new DOMException("FAKE out of memory");
      });
    try {
      await expect(
        encodePhoto(canvas, Math.floor(lowest.size / 2)),
      ).resolves.toBeNull();
    } finally {
      spy.mockRestore();
    }
  }, 60_000);
});

describe("which documents the photo view tries", () => {
  it.each([
    ["Results.pdf", true],
    ["Results.PDF", true],
    ["Results.pdf ", true],
    ["Photo, 17 Oct 2026, 3.05 PM.jpg", false],
    ["FAKE insurance card", false],
    ["Scan.pdf.jpg", false],
  ])("%j named as a PDF: %s", (name, pdf) => {
    expect(namedAsPdf(name)).toBe(pdf);
  });
});

describe("camera failures", () => {
  it.each([
    ["NotAllowedError", "denied"],
    ["SecurityError", "denied"],
    ["NotFoundError", "missing"],
    ["OverconstrainedError", "missing"],
    ["NotReadableError", "busy"],
    ["AbortError", "busy"],
    ["TypeError", "other"],
  ])("%s is %s", (name, failure) => {
    expect(cameraFailure(new DOMException("FAKE", name))).toBe(failure);
  });

  it("treats anything without a name as another failure", () => {
    expect(cameraFailure("FAKE")).toBe("other");
    expect(cameraFailure(null)).toBe("other");
  });

  it("says where to allow the camera on each computer", () => {
    expect(humanValue(cameraFailureMessage("denied", "windows"))).toBe(
      humanValue(
        "myCarlos can't use the camera. In Windows Settings, open Privacy & security, then Camera, and turn on camera access for desktop apps. Then choose Try again.",
      ),
    );
    expect(humanValue(cameraFailureMessage("denied", "macos"))).toBe(
      humanValue(
        "myCarlos can't use the camera. In System Settings, open Privacy & Security, then Camera, and turn on myCarlos. Then choose Try again.",
      ),
    );
    expect(humanValue(cameraFailureMessage("denied", "linux"))).toBe(
      humanValue(
        "myCarlos can't use the camera. Check your device's camera privacy settings and let myCarlos use the camera. Then choose Try again.",
      ),
    );
    expect(humanValue(cameraFailureMessage("missing", "windows"))).toBe(
      humanValue(
        "No camera was found. Connect a camera, then choose Try again.",
      ),
    );
    expect(humanValue(cameraFailureMessage("busy", "windows"))).toBe(
      humanValue(
        "The camera is in use by another app. Close it, then choose Try again.",
      ),
    );
  });

  it("says where to allow the camera on each phone, and asks no one to connect one (D97)", () => {
    expect(humanValue(cameraFailureMessage("denied", "android"))).toBe(
      humanValue(
        "myCarlos can't use the camera. Open your phone's Settings, then Apps, then myCarlos, then Permissions, and allow Camera. Then choose Try again.",
      ),
    );
    expect(humanValue(cameraFailureMessage("denied", "ios"))).toBe(
      humanValue(
        "myCarlos can't use the camera. Open your phone's Settings, then myCarlos, and turn on Camera. Then choose Try again.",
      ),
    );
    for (const phone of ["android", "ios"]) {
      expect(humanValue(cameraFailureMessage("missing", phone))).toBe(
        humanValue("This phone's camera could not be found. Choose Try again."),
      );
      expect(humanValue(cameraFailureMessage("stopped", phone))).toBe(
        humanValue("The camera stopped. Choose Try again."),
      );
      expect(humanValue(cameraFailureMessage("busy", phone))).toBe(
        humanValue(
          "The camera is in use by another app. Close it, then choose Try again.",
        ),
      );
    }
    // A computer's stays as it was.
    expect(humanValue(cameraFailureMessage("stopped", "linux"))).toBe(
      humanValue(
        "The camera stopped. Check that it is connected, then choose Try again.",
      ),
    );
  });
});

describe("where the camera is offered (D97)", () => {
  it("is offered on the computers and the phones", () => {
    for (const platform of ["windows", "macos", "linux", "android", "ios"])
      expect(CAMERA_PLATFORMS.has(platform), platform).toBe(true);
    expect(CAMERA_PLATFORMS.has("freebsd")).toBe(false);
    expect(CAMERA_PLATFORMS.has("")).toBe(false);
  });

  it("knows a phone from a computer", () => {
    expect(isPhone("android")).toBe(true);
    expect(isPhone("ios")).toBe(true);
    for (const computer of ["windows", "macos", "linux", ""])
      expect(isPhone(computer), computer).toBe(false);
  });
});

describe("what the camera dialog remembers and says about other failures", () => {
  it("tells a failure with no better name that the camera could not be started", () => {
    const message = cameraFailureMessage("other", "windows");
    expect(message).toBe(
      translate("en", "interface.photo.theCameraCouldNotBeStartedChoose"),
    );
    expect(message.length).toBeGreaterThan(0);
  });

  it("answers 'not explained' when the browser refuses its storage, and remembers nothing", () => {
    const storage = vi
      .spyOn(Storage.prototype, "getItem")
      .mockImplementation(() => {
        throw new DOMException("FAKE blocked", "SecurityError");
      });
    const write = vi
      .spyOn(Storage.prototype, "setItem")
      .mockImplementation(() => {
        throw new DOMException("FAKE blocked", "SecurityError");
      });
    try {
      expect(cameraExplained()).toBe(false);
      expect(() => rememberCameraExplained()).not.toThrow();
    } finally {
      storage.mockRestore();
      write.mockRestore();
    }
  });

  it("remembers that the camera worked once", () => {
    window.localStorage.removeItem("mycarlos.cameraExplained.v1");
    try {
      expect(cameraExplained()).toBe(false);
      rememberCameraExplained();
      expect(cameraExplained()).toBe(true);
    } finally {
      window.localStorage.removeItem("mycarlos.cameraExplained.v1");
    }
  });
});
