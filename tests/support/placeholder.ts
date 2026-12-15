import { expect, type Locator } from "@playwright/test";

/** The search box's hint is shown whole. As a placeholder, its words in the hint's own font are no
 * wider than the room the box has for them. Where the app shows them above the box instead, they
 * are visible there and nothing of them is cut off. */
export async function expectSearchHintShownWhole(field: Locator) {
  await expect(field).toBeVisible();
  const found = await field.evaluate((input: HTMLInputElement) => {
    if (!input.placeholder) {
      const words = input.previousElementSibling as HTMLElement;
      return {
        above: true,
        text: words.textContent!.trim(),
        // A screen-reader-only label is 1px wide, so it does not count as shown.
        room: words.clientWidth > 1 ? words.clientWidth : 0,
        words: words.scrollWidth - 1,
      };
    }
    const hint = getComputedStyle(input, "::placeholder");
    const box = getComputedStyle(input);
    const context = document.createElement("canvas").getContext("2d")!;
    context.font = `${hint.fontStyle} ${hint.fontWeight} ${hint.fontSize} ${hint.fontFamily}`;
    return {
      above: false,
      text: input.placeholder,
      room:
        input.clientWidth -
        parseFloat(box.paddingLeft) -
        parseFloat(box.paddingRight),
      words: context.measureText(input.placeholder).width,
    };
  });
  expect(found.text).not.toBe("");
  await expect(field).toHaveAccessibleName(found.text);
  expect(
    found.words,
    `the hint "${found.text}" ${found.above ? "above the box" : "in the box"} needs ${Math.ceil(found.words)}px and has ${Math.floor(found.room)}px`,
  ).toBeLessThanOrEqual(found.room);
}
