import { type Page } from "@playwright/test";

/** A reader's larger default text (the browser's, or the phone's text size): 32px instead of 16px,
 * so 200%. Call before the page is loaded. */
export async function atLargeText(page: Page) {
  const session = await page.context().newCDPSession(page);
  await session.send("Page.setFontSizes", { fontSizes: { standard: 32 } });
}
