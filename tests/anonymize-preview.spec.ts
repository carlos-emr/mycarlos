import { expect, test, type Page } from "@playwright/test";

// #72 part B: the AI helper's preview, walked with the keyboard at 200%
// text. Everything native is a stub: the text comes from the stub, and the
// save hands the stub the preview's text, which must hold none of the
// identifying details. FAKE data only.

interface SaveCall {
  command: string;
  args: unknown;
}

async function fakeVault(page: Page) {
  await page.addInitScript(() => {
    const captureEpoch = crypto.randomUUID();
    let captureSequence = 0;
    const snapshot = {
      profiles: [
        {
          id: "p1",
          displayName: "FAKE Avery",
          createdAtMs: 1,
          fullName: "Avery Example",
          birthDate: "1961-04-17",
        },
      ],
      folders: [],
      records: [
        {
          id: "r1",
          profileId: "p1",
          folderIds: [],
          displayName: "FAKE Clinic letter.pdf",
          sourceLabel: "Manual import — unverified",
          mediaType: "application/pdf",
          plaintextSize: 96256,
          importedAtMs: 1760000000000,
          available: true,
        },
      ],
      recovery: null,
      recoveryKeySetAtMs: 1,
      sharedProfileId: "shared",
      portalLinkingEnabled: false,
      portalLinks: [],
    };
    const pages = [
      {
        index: 0,
        text: "Patient: Avery Example\nDOB: 1961-04-17\nSeen 2026-10-08 by Dr. Ward for chest pain.\nRamipril 5 mg daily.\nSeen with Blake at room 214.",
      },
    ];
    const calls: SaveCall[] = [];
    Reflect.set(window, "__FAKE_CALLS__", calls);
    Reflect.set(window, "__TAURI_INTERNALS__", {
      invoke: async (command: string, args?: unknown) => {
        calls.push({ command, args });
        if (command === "vault_status") return "unlocked";
        if (command === "vault_snapshot")
          return {
            ...structuredClone(snapshot),
            capture: { epoch: captureEpoch, sequence: ++captureSequence },
          };
        if (command === "runtime_info") return { platform: "linux" };
        if (command === "received_list")
          return { files: [], notice: { dropped: 0, refusedShares: 0 } };
        if (command === "vault_document_text")
          return {
            pageCount: 1,
            pages,
            joined: pages[0].text,
            pageStarts: [0],
            emptyPages: [],
            cutPages: [],
            failedPages: [],
            truncated: false,
            ticket: "FAKE-ticket",
          };
        if (command === "vault_record_known_details")
          return {
            names: [],
            birthDates: [],
            doctorNames: [],
            clinicNames: [],
          };
        if (command === "vault_export_text_pick") return "FAKE-pick";
        if (command === "vault_export_text_copy")
          return {
            approved: `FAKE export header\n\n${String((args as { request: { text: string } }).request.text)}\n`,
            hits: [],
          };
        if (command === "vault_export_text_picked")
          return { saved: true, hits: [] };
        return undefined;
      },
    });
  });
}

test("prepares a document's text for an AI with the keyboard, at 200% text", async ({
  browser,
}, info) => {
  test.skip(info.project.name !== "desktop", "computers only, like the reader");
  const context = await browser.newContext({
    baseURL: info.project.use.baseURL,
    viewport: { width: 1000, height: 800 },
  });
  try {
    const page = await context.newPage();
    await fakeVault(page);
    const cdp = await context.newCDPSession(page);
    await cdp.send("Page.setFontSizes", { fontSizes: { standard: 32 } });
    await page.goto("/");
    const record = page.getByRole("button", {
      name: "FAKE Clinic letter.pdf",
      exact: true,
    });
    await expect(record).toBeVisible();
    await record.focus();
    await page.keyboard.press("Enter");
    const action = page.getByRole("button", {
      name: "Prepare text for an AI…",
    });
    await expect(action).toBeVisible();
    await action.focus();
    await page.keyboard.press("Enter");

    // The notice comes first, once per session: its button has the focus.
    const notice = page.getByRole("dialog", { name: "About the AI helper" });
    await expect(notice).toBeVisible();
    await expect(notice).toContainText("Removing details is never perfect");
    await expect(notice.getByText(/The file is unencrypted/)).toBeVisible();
    await expect(notice.getByRole("checkbox")).toHaveCount(0);
    await expect(
      notice.getByRole("button", { name: "Continue" }),
    ).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(notice).toBeHidden();

    const preview = page.getByRole("dialog", {
      name: "Text with identifying details removed",
    });
    await expect(preview).toBeVisible();
    const region = preview.getByRole("region", {
      name: "The text that will be saved",
    });
    await expect(region).toContainText("Patient: [NAME 1]");
    await expect(region).not.toContainText("Avery");
    await expect(region).not.toContainText("1961");
    // The marks name themselves for a screen reader.
    // Fluent isolates the kind with invisible marks, so the match is loose.
    await expect(region.locator("mark").first()).toContainText(
      /\(removed: .?name.?\)/,
    );
    // Nothing reaches the window's edge at 200% text.
    const overflow = await preview.evaluate((dialog) => {
      const box = dialog.getBoundingClientRect();
      return box.right > window.innerWidth + 1 || box.left < -1;
    });
    expect(overflow).toBe(false);

    // Close takes the first focus (at 200% text this window counts as narrow, so Close is in the
    // header; the wide layout has its own test below); Tab reaches every control, ending at Save.
    await expect(preview.getByRole("button", { name: "Close" })).toBeFocused();
    const save = preview.getByRole("button", { name: "Save the text…" });
    for (let presses = 0; presses < 12; presses += 1) {
      if (await save.evaluate((button) => button === document.activeElement))
        break;
      await page.keyboard.press("Tab");
    }
    await expect(save).toBeFocused();
    await page.keyboard.press("Enter");
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toContainText("Anyone who opens it can read it.");
    await expect(confirm.getByRole("button", { name: "Cancel" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(
      confirm.getByRole("button", { name: "Save the text…" }),
    ).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(preview.getByRole("status")).toContainText(
      "The text was saved.",
    );

    const saved = await page.evaluate(() => {
      const calls = Reflect.get(window, "__FAKE_CALLS__") as SaveCall[];
      const picked = calls.find(
        (call) => call.command === "vault_export_text_picked",
      );
      const pick = calls.find(
        (call) => call.command === "vault_export_text_pick",
      );
      return {
        picked: picked?.args,
        pick: pick?.args,
        order: calls.map((c) => c.command),
      };
    });
    const request = (
      saved.picked as {
        request: { text: string; ticket: string; pickId: string };
      }
    ).request;
    expect(request.ticket).toBe("FAKE-ticket");
    expect(request.pickId).toBe("FAKE-pick");
    expect(request.text).not.toMatch(/Avery|Example|1961|2026-10-08/);
    expect(request.text).toContain("Seen [DATE 1] by");
    expect(request.text).toContain("Ramipril 5 mg daily.");

    // The AI's answer is pasted back: the details return exactly, and a mark
    // that is not this export's is highlighted, never guessed.
    await preview
      .getByLabel("The AI's answer")
      .fill("Seen [DATE 1] by [DOCTOR 1]; [NAME 1]; also [DATE 9].");
    await preview.getByRole("button", { name: "Put details back" }).click();
    const back = preview.getByRole("region", {
      name: "The answer with the details put back",
    });
    await expect(back).toContainText(
      "Seen 2026-10-08 by Ward; Avery Example; also [DATE 9]",
    );
    await expect(back.locator("mark")).toHaveCount(1);
    // The read came before the pick, and the pick before the write.
    const order = saved.order;
    expect(order.indexOf("vault_document_text")).toBeLessThan(
      order.indexOf("vault_export_text_pick"),
    );
    expect(order.indexOf("vault_export_text_pick")).toBeLessThan(
      order.indexOf("vault_export_text_picked"),
    );
    // Escape closes the preview and stops any read.
    await page.keyboard.press("Escape");
    await expect(preview).toBeHidden();
    const cancelled = await page.evaluate(() =>
      (Reflect.get(window, "__FAKE_CALLS__") as SaveCall[]).some(
        (call) => call.command === "vault_document_text_cancel",
      ),
    );
    expect(cancelled).toBe(true);
  } finally {
    await context.close();
  }
});

test("on a wide window Close is the last button in the action row, at the bottom right", async ({
  browser,
}, info) => {
  test.skip(info.project.name !== "desktop", "computers only, like the reader");
  const context = await browser.newContext({
    baseURL: info.project.use.baseURL,
    viewport: { width: 1280, height: 900 },
  });
  try {
    const page = await context.newPage();
    await fakeVault(page);
    await page.goto("/");
    const record = page.getByRole("button", {
      name: "FAKE Clinic letter.pdf",
      exact: true,
    });
    await expect(record).toBeVisible();
    await record.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("button", { name: "Prepare text for an AI…" }).click();
    await page
      .getByRole("dialog", { name: "About the AI helper" })
      .getByRole("button", { name: "Continue" })
      .click();
    const preview = page.getByRole("dialog", {
      name: "Text with identifying details removed",
    });
    await expect(
      preview.getByRole("region", { name: "The text that will be saved" }),
    ).toBeVisible();
    const close = preview.getByRole("button", { name: "Close" });
    const save = preview.getByRole("button", { name: "Save the text…" });
    const closeBox = (await close.boundingBox())!;
    const saveBox = (await save.boundingBox())!;
    const dialogBox = (await preview.boundingBox())!;
    // In Save's row, after it, at the dialog's end edge, and 44px tall; the header has no Close.
    await expect(preview.locator("header").getByRole("button")).toHaveCount(0);
    expect(closeBox.x).toBeGreaterThanOrEqual(saveBox.x + saveBox.width);
    expect(Math.abs(closeBox.y - saveBox.y)).toBeLessThan(4);
    expect(
      dialogBox.x + dialogBox.width - (closeBox.x + closeBox.width),
    ).toBeLessThan(32);
    expect(closeBox.height).toBeGreaterThanOrEqual(44);
    // What was removed, by kind, is said at the top; what is still in the text and may identify
    // someone is highlighted and counted once; the two plain notes are beside Save.
    await expect(preview.locator(".native-anonymize-summary")).toContainText(
      /^Removed: .*1.*name/, // Fluent isolates each value with invisible marks
    );
    await expect(preview.locator("[data-check]")).toHaveText(["Blake", "214"]);
    await expect(preview.getByText(/2.*words to check/)).toBeVisible();
    await expect(
      preview.getByText("The saved file is not protected by myCarlos."),
    ).toBeVisible();
    await expect(
      preview.getByText("Where you paste this decides what is kept"),
    ).toBeVisible();
    await page.screenshot({ path: info.outputPath("anonymize-wide.png") });
    // Copy text is beside Save, before Close; the clipboard warning is plain on the page.
    const copy = preview.getByRole("button", { name: "Copy text" });
    const copyBox = (await copy.boundingBox())!;
    expect(copyBox.x).toBeGreaterThanOrEqual(saveBox.x + saveBox.width);
    expect(closeBox.x).toBeGreaterThanOrEqual(copyBox.x + copyBox.width);
    expect(copyBox.height).toBeGreaterThanOrEqual(44);
    await expect(
      preview.getByText("Copied text can stay on this device"),
    ).toBeVisible();
    // The two tools each have their own row: Remove the selected text above the phrase field's
    // label, which is above the field.
    const selected = (await preview
      .getByRole("button", { name: "Remove the selected text" })
      .boundingBox())!;
    const phraseLabel = (await preview
      .getByText("Word or phrase to remove everywhere")
      .boundingBox())!;
    const phraseField = (await preview
      .getByLabel("Word or phrase to remove everywhere")
      .boundingBox())!;
    expect(phraseLabel.y).toBeGreaterThanOrEqual(selected.y + selected.height);
    expect(phraseField.y).toBeGreaterThanOrEqual(
      phraseLabel.y + phraseLabel.height,
    );
    await page.screenshot({ path: info.outputPath("anonymize-wide-2.png") });
    // Escape still closes it.
    await page.keyboard.press("Escape");
    await expect(preview).toBeHidden();
  } finally {
    await context.close();
  }
});
